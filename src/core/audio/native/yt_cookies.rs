//! Automatic extraction of the signed-in YouTube/Google session from the
//! user's existing browser profiles. No UI and no manual cookie files:
//! running browsers lock their cookie stores and keep recent cookies in
//! WAL sidecars, so each database (plus `-wal`/`-shm`) is copied to a temp
//! snapshot and read there. Firefox stores values in plaintext; Chrome
//! family stores AES-256-GCM blobs keyed from `Local State` under DPAPI
//! (Windows only — other platforms' keychains are out of scope).

use super::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) struct CookieRow {
    pub(super) host: String,
    pub(super) name: String,
    pub(super) value: String,
}

/// Build a session from raw cookie rows: SAPISID wins, all google/youtube
/// pairs go into the Cookie header. Google issues *different* SID-family
/// values per host scope, and YouTube-scoped values are the ones the
/// player API accepts (verified live: first-seen .google.com values get
/// LOGIN_REQUIRED, .youtube.com values flip it to OK), so on duplicate
/// names a youtube.com row replaces an earlier google.com row.
pub(super) fn session_from_rows(rows: Vec<CookieRow>) -> YtSessionAuth {
    let mut sapisid: Option<String> = None;
    let mut pairs: Vec<String> = Vec::new();
    let mut seen: HashMap<String, (bool, usize)> = HashMap::new();
    for row in rows {
        let host = row.host.to_lowercase();
        if !(host.contains("google.") || host.contains("youtube.")) {
            continue;
        }
        let is_youtube = host.contains("youtube.");
        // __Secure-3PAPISID is the same credential under its third-party
        // scoped name; Google sets it in place of SAPISID on some profiles.
        if (row.name == "SAPISID" || row.name == "__Secure-3PAPISID")
            && (sapisid.is_none() || is_youtube)
        {
            sapisid = Some(row.value.clone());
        }
        match seen.get(&row.name) {
            None => {
                seen.insert(row.name.clone(), (is_youtube, pairs.len()));
                pairs.push(format!("{}={}", row.name, row.value));
            }
            Some(&(was_youtube, idx)) if is_youtube && !was_youtube => {
                pairs[idx] = format!("{}={}", row.name, row.value);
                seen.insert(row.name.clone(), (true, idx));
            }
            _ => {}
        }
    }
    YtSessionAuth {
        sapisid,
        cookie: if pairs.is_empty() {
            None
        } else {
            Some(pairs.join("; "))
        },
    }
}

fn sibling_snapshot(src: &Path) -> Option<PathBuf> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    let file_name = src.file_name()?.to_string_lossy();
    let dst = std::env::temp_dir().join(format!(
        "vey-cookies-{}-{serial}-{file_name}",
        std::process::id()
    ));
    // A just-used browser may hold the store briefly; retry a few times
    // before giving up on this profile.
    let mut copied = false;
    for _ in 0..5 {
        if std::fs::copy(src, &dst).is_ok() {
            copied = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    if !copied {
        return None;
    }
    for suffix in ["-wal", "-shm"] {
        let wal = src.with_file_name(format!("{file_name}{suffix}"));
        if wal.exists() {
            let _ = std::fs::copy(
                &wal,
                dst.with_file_name(format!("{}-{suffix}", dst.file_name()?.to_string_lossy())),
            );
        }
    }
    Some(dst)
}

fn cleanup_snapshot(path: &Path) {
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(path.with_file_name(format!(
        "{}-wal",
        path.file_name().unwrap_or_default().to_string_lossy()
    )));
    let _ = std::fs::remove_file(path.with_file_name(format!(
        "{}-shm",
        path.file_name().unwrap_or_default().to_string_lossy()
    )));
}

fn read_cookie_rows(db: &Path, query: &str) -> Result<Vec<CookieRow>, String> {
    let snapshot = sibling_snapshot(db).ok_or_else(|| "cookie store copy failed".to_string())?;
    let result = (|| {
        let conn = rusqlite::Connection::open(&snapshot)
            .map_err(|e| format!("cookie store open failed: {e}"))?;
        let mut stmt = conn
            .prepare(query)
            .map_err(|e| format!("cookie store query failed: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            })
            .map_err(|e| format!("cookie store read failed: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            let (host, name, value) = row.map_err(|e| e.to_string())?;
            if let Some(value) = value {
                if !value.is_empty() {
                    out.push(CookieRow { host, name, value });
                }
            }
        }
        Ok(out)
    })();
    cleanup_snapshot(&snapshot);
    result
}

/// Firefox profile cookie stores, default profile first (per profiles.ini),
/// then every other profile. Order matters: stale secondary profiles carry
/// expired SAPISIDs that must not shadow the live session.
fn firefox_cookie_paths() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    if let Ok(appdata) = std::env::var("APPDATA") {
        roots.push(
            PathBuf::from(appdata)
                .join("Mozilla")
                .join("Firefox")
                .join("Profiles"),
        );
    }
    #[cfg(target_os = "linux")]
    if let Ok(home) = std::env::var("HOME") {
        roots.push(PathBuf::from(home).join(".mozilla/firefox"));
    }
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        roots.push(PathBuf::from(home).join("Library/Application Support/Firefox/Profiles"));
    }
    let mut paths = Vec::new();
    for root in &roots {
        // profiles.ini sits next to the Profiles dir and names the default.
        let ini = root.parent().map(|p| p.join("profiles.ini"));
        let mut preferred: Vec<PathBuf> = Vec::new();
        if let Some(ini) = ini {
            if let Ok(text) = std::fs::read_to_string(&ini) {
                for line in text.lines() {
                    let Some((key, value)) = line.split_once('=') else {
                        continue;
                    };
                    let key = key.trim();
                    let value = value.trim();
                    if (key == "Default" || key == "Path") && !value.is_empty() {
                        let candidate = if Path::new(value).is_absolute() {
                            PathBuf::from(value)
                        } else {
                            root.join(value)
                        };
                        let db = candidate.join("cookies.sqlite");
                        if db.is_file() && !preferred.contains(&db) {
                            preferred.push(db);
                        }
                    }
                }
            }
        }
        paths.extend(preferred.iter().cloned());
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let db = entry.path().join("cookies.sqlite");
            if db.is_file() && !paths.contains(&db) {
                paths.push(db);
            }
        }
    }
    paths
}

pub(super) fn read_firefox_cookies_at(db: &Path) -> Result<Vec<CookieRow>, String> {
    read_cookie_rows(
        db,
        "SELECT host, name, value FROM moz_cookies \
         WHERE host LIKE '%google%' OR host LIKE '%youtube%'",
    )
}

#[cfg(windows)]
fn chrome_user_data_roots() -> Vec<PathBuf> {
    let Ok(local) = std::env::var("LOCALAPPDATA") else {
        return Vec::new();
    };
    let base = PathBuf::from(local);
    [
        base.join("Google/Chrome/User Data"),
        base.join("Microsoft/Edge/User Data"),
        base.join("BraveSoftware/Brave-Browser/User Data"),
        base.join("Chromium/User Data"),
    ]
    .into_iter()
    .filter(|path| path.is_dir())
    .collect()
}

#[cfg(windows)]
fn chrome_profiles(user_data: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(user_data) else {
        return Vec::new();
    };
    let mut profiles = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "Default" || name.starts_with("Profile ") {
            profiles.push(entry.path());
        }
    }
    // Default first: a stale secondary profile must not shadow the live one
    // when scores tie (extraction keeps the first-best candidate).
    profiles.sort_by_key(|path| {
        path.file_name()
            .is_some_and(|name| name == "Default")
            .then_some(0)
            .unwrap_or(1)
    });
    profiles
}

#[cfg(windows)]
pub(super) fn dpapi_decrypt(data: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let ok = unsafe { CryptUnprotectData(&input, None, None, None, None, 0, &mut output) };
    if ok.is_err() || output.pbData.is_null() {
        return None;
    }
    let plain =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    unsafe {
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut _)));
    }
    Some(plain)
}

#[cfg(windows)]
fn chrome_master_key(local_state: &Path) -> Option<Vec<u8>> {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
    let text = std::fs::read_to_string(local_state).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let encoded = json.pointer("/os_crypt/encrypted_key")?.as_str()?;
    let raw = B64.decode(encoded).ok()?;
    let blob = raw.strip_prefix(b"DPAPI")?;
    let key = dpapi_decrypt(blob)?;
    (key.len() == 32).then_some(key)
}

#[cfg(windows)]
pub(super) fn decrypt_chrome_value(key: &[u8], encrypted: &[u8]) -> Option<String> {
    if encrypted.starts_with(b"v10") {
        use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
        if encrypted.len() <= 15 {
            return None;
        }
        let unbound = UnboundKey::new(&AES_256_GCM, key).ok()?;
        let less = LessSafeKey::new(unbound);
        let mut ct = encrypted[15..].to_vec();
        let nonce_arr: [u8; 12] = encrypted[3..15].try_into().ok()?;
        let nonce = Nonce::assume_unique_for_key(nonce_arr);
        let plain = less.open_in_place(nonce, Aad::empty(), &mut ct).ok()?;
        String::from_utf8(plain.to_vec()).ok()
    } else if encrypted.starts_with(b"v20") {
        // App-bound encryption needs the browser's privileged COM path.
        None
    } else {
        dpapi_decrypt(encrypted).and_then(|bytes| String::from_utf8(bytes).ok())
    }
}

#[cfg(windows)]
fn read_chrome_cookies_at(db: &Path, key: &[u8]) -> Result<Vec<CookieRow>, String> {
    let snapshot = sibling_snapshot(db).ok_or_else(|| "cookie store copy failed".to_string())?;
    let result = (|| {
        let conn = rusqlite::Connection::open(&snapshot)
            .map_err(|e| format!("cookie store open failed: {e}"))?;
        let mut stmt = conn
            .prepare(
                "SELECT host_key, name, encrypted_value, value FROM cookies \
                 WHERE host_key LIKE '%google%' OR host_key LIKE '%youtube%'",
            )
            .map_err(|e| format!("cookie store query failed: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<Vec<u8>>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            })
            .map_err(|e| format!("cookie store read failed: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            let (host, name, encrypted, plain) = row.map_err(|e| e.to_string())?;
            let value = match plain {
                Some(value) if !value.is_empty() => Some(value),
                _ => encrypted.and_then(|blob| decrypt_chrome_value(key, &blob)),
            };
            if let Some(value) = value {
                if !value.is_empty() {
                    out.push(CookieRow { host, name, value });
                }
            }
        }
        Ok(out)
    })();
    cleanup_snapshot(&snapshot);
    result
}

/// A probed session is only coherent within one browser store: mixing
/// cookies from two stores (different accounts, or one stale) breaks the
/// SAPISIDHASH check. Score each store's session on its own — SAPISID plus
/// a live YouTube session cookie (YSC) beats a bare SAPISID — and adopt
/// the best, first-best on ties.
fn session_score(session: &YtSessionAuth) -> u8 {
    let has_sapisid = session.sapisid.is_some();
    let has_ysc = session
        .cookie
        .as_deref()
        .is_some_and(|cookie| cookie.split("; ").any(|pair| pair.starts_with("YSC=")));
    match (has_sapisid, has_ysc) {
        (true, true) => 2,
        (true, false) => 1,
        _ => 0,
    }
}

/// Extract a session from one explicit Chrome-family user-data root (the CDP
/// Vey-owned profile uses this so a CDP login also yields a playback session).
/// Returns the best-scoring candidate inside that root only.
#[cfg(windows)]
pub(crate) fn extract_chrome_session_at(user_data: &Path) -> Result<YtSessionAuth, String> {
    let local_state = user_data.join("Local State");
    let Some(key) = chrome_master_key(&local_state) else {
        return Err("no Chrome master key for profile root".to_string());
    };
    let mut best: Option<(u8, YtSessionAuth)> = None;
    for profile in chrome_profiles(user_data) {
        for db in [profile.join("Network/Cookies"), profile.join("Cookies")] {
            if !db.is_file() {
                continue;
            }
            if let Ok(found) = read_chrome_cookies_at(&db, &key) {
                let session = session_from_rows(found);
                let score = session_score(&session);
                if score > 0 && best.as_ref().is_none_or(|(s, _)| score > *s) {
                    best = Some((score, session));
                }
            }
        }
    }
    best.map(|(_, session)| session)
        .ok_or_else(|| "no SAPISID in Chrome profile root".to_string())
}

#[cfg(not(windows))]
pub(crate) fn extract_chrome_session_at(_user_data: &Path) -> Result<YtSessionAuth, String> {
    Err("Chrome cookie extraction is Windows-only".to_string())
}

/// Probe every known browser profile and return the best YouTube session
/// found. Any store that is missing, locked away, or undecryptable is
/// skipped silently — probing is best-effort by design.
pub(super) fn extract_browser_cookies() -> Result<YtSessionAuth, String> {
    let mut candidates: Vec<YtSessionAuth> = Vec::new();
    for db in firefox_cookie_paths() {
        match read_firefox_cookies_at(&db) {
            Ok(found) => candidates.push(session_from_rows(found)),
            Err(error) => eprintln!("[yt-cookies] firefox {}: {error}", db.display()),
        }
    }
    #[cfg(windows)]
    for user_data in chrome_user_data_roots() {
        let local_state = user_data.join("Local State");
        let Some(key) = chrome_master_key(&local_state) else {
            continue;
        };
        for profile in chrome_profiles(&user_data) {
            for db in [profile.join("Network/Cookies"), profile.join("Cookies")] {
                if !db.is_file() {
                    continue;
                }
                match read_chrome_cookies_at(&db, &key) {
                    Ok(found) => candidates.push(session_from_rows(found)),
                    Err(error) => eprintln!("[yt-cookies] chrome {}: {error}", db.display()),
                }
            }
        }
    }
    // First-best wins ties (stores are ordered by likelihood above:
    // Firefox default profile first). `max_by_key` would take the *last*
    // maximal element — a stale Chrome session must not shadow Firefox.
    let mut best: Option<(u8, YtSessionAuth)> = None;
    for session in candidates {
        let score = session_score(&session);
        if score == 0 {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|(best_score, _)| score > *best_score)
        {
            best = Some((score, session));
        }
    }
    best.map(|(_, session)| session)
        .ok_or_else(|| "no SAPISID in existing browser profiles".to_string())
}

#[cfg(test)]
mod cookie_tests {
    use super::*;

    fn row(host: &str, name: &str, value: &str) -> CookieRow {
        CookieRow {
            host: host.to_string(),
            name: name.to_string(),
            value: value.to_string(),
        }
    }

    #[test]
    fn session_picks_sapisid_and_pairs() {
        let session = session_from_rows(vec![
            row(".youtube.com", "VISITOR_INFO1_LIVE", "vis"),
            row(".google.com", "SAPISID", "sap-value"),
            row(".google.com", "SAPISID", "duplicate"),
            row(".example.com", "SAPISID", "wrong-host"),
            row(".google.com", "SID", "sid-value"),
        ]);
        assert_eq!(session.sapisid.as_deref(), Some("sap-value"));
        let cookie = session.cookie.expect("cookie header");
        assert!(cookie.contains("VISITOR_INFO1_LIVE=vis"));
        assert!(cookie.contains("SID=sid-value"));
        assert!(!cookie.contains("wrong-host"));
        assert_eq!(cookie.matches("SAPISID=").count(), 1);
    }

    #[test]
    fn firefox_store_rows_roundtrip_through_snapshot() {
        let dir = std::env::temp_dir().join(format!(
            "vey-cookie-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("cookies.sqlite");
        {
            let conn = rusqlite::Connection::open(&db).unwrap();
            conn.execute(
                "CREATE TABLE moz_cookies (host TEXT, name TEXT, value TEXT)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO moz_cookies VALUES \
                 ('.google.com', 'SAPISID', 'snap-value'), \
                 ('.youtube.com', 'SID', 'snap-sid'), \
                 ('.example.com', 'SAPISID', 'other')",
                [],
            )
            .unwrap();
        }
        let rows = read_firefox_cookies_at(&db).expect("snapshot read");
        let session = session_from_rows(rows);
        assert_eq!(session.sapisid.as_deref(), Some("snap-value"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
