//! Authenticated YouTube Music library fetch using a session handed over by
//! the Vey bookmarklet. The cookie header lives only in the OS credential
//! store; nothing is written to Vey's JSON state.

use serde_json::{json, Value};

const ORIGIN: &str = "https://music.youtube.com";
const API_KEY: &str = "AIzaSyC9XL3ZjWddXya6X74dJoCTL-WEYFDNX30";
const UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";
const MAX_PAGES: usize = 100;

/// ytmusicapi builds the web client version from the current UTC date
/// (`1.YYYYMMDD.01.00`). A stale version makes YouTube treat the call as an
/// old/unknown client and answer with signed-out ("Sign in") pages.
fn remix_version() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = seconds.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    format!("1.{year:04}{month:02}{day:02}.01.00")
}

fn visitor_id_from_html(html: &str) -> Option<String> {
    let marker = "\"VISITOR_DATA\":\"";
    let start = html.find(marker)? + marker.len();
    let rest = &html[start..];
    let end = rest.find('"')?;
    let value = &rest[..end];
    (!value.is_empty()).then(|| value.to_string())
}

async fn visitor_id(client: &reqwest::Client) -> Option<String> {
    let response = client
        .get(format!("{ORIGIN}/"))
        .header("User-Agent", UA)
        .header("Accept", "*/*")
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Origin", ORIGIN)
        .header("Cookie", "SOCS=CAI")
        .send()
        .await
        .ok()?;
    let html = response.text().await.ok()?;
    visitor_id_from_html(&html)
}

#[cfg(test)]
pub fn stored_cookie(owner: &str) -> Result<Option<String>, String> {
    crate::secure_store::load(owner)
}

/// Accept a raw `name=value; ...` cookie string, a `Cookie: ...` header line, or
/// a DevTools "Copy as cURL" command. Only the cookie pairs are returned, so
/// unrelated headers (Authorization, tokens) are never persisted.
pub fn normalize_cookie_input(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 65_536 {
        return None;
    }
    let cookie = if let Some(index) = raw.to_ascii_lowercase().find("cookie:") {
        let rest = raw[index + "cookie:".len()..].trim_start();
        let rest = rest.trim_start_matches(['\'', '"']);
        let end = rest
            .find(|character| matches!(character, '\r' | '\n' | '\'' | '"'))
            .unwrap_or(rest.len());
        rest[..end].trim().to_string()
    } else {
        raw.trim_matches(['\'', '"']).trim().to_string()
    };
    if cookie.is_empty() || cookie.chars().any(char::is_control) {
        return None;
    }
    let has_sapisid = cookie.split(';').any(|part| {
        matches!(
            part.trim().split_once('=').map(|(name, _)| name.trim()),
            Some("SAPISID" | "__Secure-3PAPISID")
        )
    });
    has_sapisid.then_some(cookie)
}

/// Pick the SAPISID-style value from a pasted cookie header and rebuild the
/// cookie so both `__Secure-3PAPISID` and `SAPISID` carry that same value, the
/// way ytmusicapi's browser-auth parser expects.
pub(crate) fn canonical_cookie(header: &str) -> Option<(String, String)> {
    let mut pairs = Vec::new();
    let mut sapisid: Option<String> = None;
    for part in header.split(';') {
        let part = part.trim();
        let Some((name, value)) = part.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let value = value.trim().trim_matches('"');
        if name.is_empty() || value.is_empty() || value.chars().any(char::is_control) {
            continue;
        }
        if sapisid.is_none() && matches!(name, "SAPISID" | "__Secure-3PAPISID") {
            sapisid = Some(value.to_string());
        }
        if matches!(name, "__Secure-3PAPISID" | "SAPISID") {
            continue;
        }
        pairs.push(format!("{name}={value}"));
    }
    let sapisid = sapisid?;
    let mut rebuilt = vec![
        format!("__Secure-3PAPISID={sapisid}"),
        format!("SAPISID={sapisid}"),
    ];
    rebuilt.extend(pairs);
    Some((rebuilt.join("; "), sapisid))
}

/// Current `SAPISIDHASH` value for `sapisid` scoped to `origin`. Computed per
/// request: YouTube rejects hashes whose timestamp is too old for long runs.
pub(crate) fn sapisid_hash_for(sapisid: &str, origin: &str) -> String {
    use sha1::{Digest as _, Sha1};
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let digest = format!(
        "{:x}",
        Sha1::digest(format!("{timestamp} {sapisid} {origin}").as_bytes())
    );
    format!("{timestamp}_{digest}")
}

fn sapisid_hash(sapisid: &str) -> String {
    sapisid_hash_for(sapisid, ORIGIN)
}

fn context() -> Value {
    json!({
        "client": {
            "clientName": "WEB_REMIX",
            "clientVersion": remix_version(),
            "hl": "en",
            "gl": "US",
        },
        "user": {},
    })
}

async fn post(
    client: &reqwest::Client,
    cookie: &str,
    sapisid: &str,
    visitor: Option<&str>,
    endpoint: &str,
    body: Value,
) -> Result<Value, String> {
    let mut request = client
        .post(format!(
            "{ORIGIN}/youtubei/v1/{endpoint}?alt=json&key={API_KEY}"
        ))
        .header("User-Agent", UA)
        .header("Accept", "*/*")
        .header("Accept-Encoding", "gzip, deflate")
        .header("Content-Type", "application/json")
        .header("Origin", ORIGIN)
        .header("Referer", format!("{ORIGIN}/"))
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("X-Goog-AuthUser", "0")
        .header("Authorization", format!("SAPISIDHASH {}", sapisid_hash(sapisid)))
        .header("Cookie", cookie);
    if let Some(visitor) = visitor {
        request = request.header("X-Goog-Visitor-Id", visitor);
    }
    let response = request
        .json(&body)
        .send()
        .await
        .map_err(|error| error.without_url().to_string())?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("YouTube Music HTTP {status}"));
    }
    response
        .json::<Value>()
        .await
        .map_err(|error| error.without_url().to_string())
}

fn tokens(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if let Some(token) = map
                .get("continuationCommand")
                .and_then(|command| command.get("token"))
                .and_then(Value::as_str)
            {
                if !out.iter().any(|seen| seen == token) {
                    out.push(token.to_string());
                }
            }
            for child in map.values() {
                tokens(child, out);
            }
        }
        Value::Array(items) => {
            for child in items {
                tokens(child, out);
            }
        }
        _ => {}
    }
}

async fn browse_all(
    client: &reqwest::Client,
    cookie: &str,
    sapisid: &str,
    visitor: Option<&str>,
    browse_id: &str,
) -> Result<Vec<Value>, String> {
    let mut pages = vec![
        post(
            client,
            cookie,
            sapisid,
            visitor,
            "browse",
            json!({"context": context(), "browseId": browse_id}),
        )
        .await?,
    ];
    let mut queue = Vec::new();
    tokens(&pages[0], &mut queue);
    for _ in 0..MAX_PAGES {
        let Some(token) = queue.pop() else {
            break;
        };
        let page = post(
            client,
            cookie,
            sapisid,
            visitor,
            "browse",
            json!({"context": context(), "continuation": token}),
        )
        .await?;
        tokens(&page, &mut queue);
        pages.push(page);
        eprintln!("[ytm-session] browse {browse_id}: page {}", pages.len());
    }
    Ok(pages)
}

fn playlist_ids(value: &Value, out: &mut std::collections::HashSet<String>) {
    match value {
        Value::Object(map) => {
            if let Some(id) = map
                .get("browseEndpoint")
                .and_then(|endpoint| endpoint.get("browseId"))
                .and_then(Value::as_str)
            {
                if id.starts_with("VL") {
                    out.insert(id.to_string());
                }
            }
            for child in map.values() {
                playlist_ids(child, out);
            }
        }
        Value::Array(items) => {
            for child in items {
                playlist_ids(child, out);
            }
        }
        _ => {}
    }
}

/// Fetch account identity and every library page the web app exposes,
/// producing the same payload shape the bookmarklet sends.
pub async fn library_payload(cookie: &str) -> Result<Value, String> {
    let (cookie, sapisid) = canonical_cookie(cookie)
        .ok_or("Збережена сесія YouTube Music не містить SAPISID")?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(45))
        .gzip(true)
        .no_deflate()
        .build()
        .map_err(|error| error.to_string())?;
    let visitor = visitor_id(&client).await;
    eprintln!(
        "[ytm-session] clientVersion={} visitor={}",
        remix_version(),
        visitor.is_some()
    );
    let account = post(
        &client,
        &cookie,
        &sapisid,
        visitor.as_deref(),
        "account/account_menu",
        json!({"context": context()}),
    )
    .await
    .unwrap_or(Value::Null);
    let mut library = Vec::new();
    for (kind, browse_id) in [
        ("playlists", "FEmusic_liked_playlists"),
        ("liked", "VLLM"),
        ("songs", "FEmusic_library_privately_owned_tracks"),
        ("albums", "FEmusic_library_privately_owned_releases"),
        ("artists", "FEmusic_library_privately_owned_artists"),
    ] {
        match browse_all(&client, &cookie, &sapisid, visitor.as_deref(), browse_id).await {
            Ok(pages) => library.push(json!({"kind": kind, "browseId": browse_id, "pages": pages})),
            Err(error) => {
                library.push(json!({"kind": kind, "browseId": browse_id, "error": error}))
            }
        }
    }
    let mut ids = std::collections::HashSet::new();
    for entry in &library {
        if entry["kind"] == "playlists" {
            if let Some(pages) = entry["pages"].as_array() {
                for page in pages {
                    playlist_ids(page, &mut ids);
                }
            }
        }
    }
    for id in ids.into_iter().filter(|id| id != "VLLM").take(500) {
        match browse_all(&client, &cookie, &sapisid, visitor.as_deref(), &id).await {
            Ok(pages) => library.push(json!({"kind": "playlist", "browseId": id, "pages": pages})),
            Err(error) => library.push(json!({"kind": "playlist", "browseId": id, "error": error})),
        }
    }
    Ok(json!({
        "code": "native-session",
        "origin": ORIGIN,
        "collectedAt": crate::services::now_ms(),
        "cookies": [],
        "storage": {},
        "account": account,
        "accountError": null,
        "library": library,
    }))
}

#[cfg(test)]
mod tests {
    use super::{canonical_cookie, normalize_cookie_input};

    #[test]
    fn canonical_cookie_forces_both_sapisid_names_to_the_same_value() {
        let (cookie, sapisid) =
            canonical_cookie("PREF=x; SAPISID=first; __Secure-3PAPISID=second; APISID=a").unwrap();
        assert_eq!(sapisid, "first");
        assert!(cookie.starts_with("__Secure-3PAPISID=first; SAPISID=first; PREF=x; APISID=a"));
        assert!(canonical_cookie("PREF=x").is_none());
    }

    #[test]
    fn accepts_cookie_header_curl_and_raw_cookie_strings() {
        let raw = "SAPISID=abc; __Secure-3PAPISID=def; PREF=x";
        assert_eq!(
            normalize_cookie_input(raw).as_deref(),
            Some("SAPISID=abc; __Secure-3PAPISID=def; PREF=x")
        );
        let header = "Cookie: SAPISID=abc; PREF=x\nUser-Agent: Chrome";
        assert_eq!(
            normalize_cookie_input(header).as_deref(),
            Some("SAPISID=abc; PREF=x")
        );
        let curl = "curl 'https://music.youtube.com/youtubei/v1/browse' -H 'cookie: SAPISID=abc; PREF=x' -H 'authorization: secret'";
        assert_eq!(
            normalize_cookie_input(curl).as_deref(),
            Some("SAPISID=abc; PREF=x")
        );
    }

    #[test]
    fn rejects_input_without_sapisid_or_with_control_characters() {
        assert!(normalize_cookie_input("PREF=x; VISITOR_INFO1_LIVE=y").is_none());
        assert!(normalize_cookie_input("").is_none());
        assert!(normalize_cookie_input("SAPISID=abc\n--cookie=def").is_none());
    }
}
