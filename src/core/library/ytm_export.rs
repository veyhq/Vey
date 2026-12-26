//! Parse the YouTube Music bookmarklet export into Vey playlists.
//!
//! Only data the page itself can read is accepted: visible (non-HttpOnly)
//! cookies, a small allowlist of storage keys and InnerTube pages fetched with
//! the page's own session. Auth cookies that the browser keeps HttpOnly are
//! reported as unsupported instead of being guessed at.

use crate::{library_import::ImportedPlaylist, services::Track};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

const MAX_LIBRARY_ENTRIES: usize = 2000;
const MAX_PAGES: usize = 5000;
const MAX_COOKIES: usize = 512;
const MAX_STORAGE: usize = 256;

#[derive(Debug, Clone)]
pub enum Credentials {
    /// No session cookie was visible: the browser keeps them HttpOnly.
    None,
    /// Auth-family cookies were visible, but not enough to make a session.
    Unsupported(Vec<String>),
    /// A SAPISID-style cookie is visible; the header can be stored securely.
    Supported(String),
}

pub struct Export {
    pub owner: String,
    pub label: String,
    pub playlists: Vec<ImportedPlaylist>,
    pub errors: Vec<String>,
    pub credentials: Credentials,
    pub storage_keys: usize,
    pub pages: usize,
    /// Structural, text-free summary of what the browser returned. Written to
    /// the local debug log so a failed import can be diagnosed without storing
    /// cookies, tokens or library titles.
    pub diagnostics: Vec<String>,
}

fn text(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.to_string();
    }
    if let Some(runs) = value.get("runs").and_then(Value::as_array) {
        return runs
            .iter()
            .filter_map(|run| run.get("text").and_then(Value::as_str))
            .collect();
    }
    value
        .get("simpleText")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn find_key<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => {
            if let Some(found) = map.get(key) {
                return Some(found);
            }
            map.values().find_map(|child| find_key(child, key))
        }
        Value::Array(items) => items.iter().find_map(|child| find_key(child, key)),
        _ => None,
    }
}

fn walk_renderers(value: &Value, visit: &mut impl FnMut(&Value)) {
    match value {
        Value::Object(map) => {
            if let Some(renderer) = map.get("musicResponsiveListItemRenderer") {
                visit(renderer);
            }
            for child in map.values() {
                walk_renderers(child, visit);
            }
        }
        Value::Array(items) => {
            for child in items {
                walk_renderers(child, visit);
            }
        }
        _ => {}
    }
}

fn walk_objects(value: &Value, visit: &mut impl FnMut(&Value)) {
    match value {
        Value::Object(map) => {
            visit(value);
            for child in map.values() {
                walk_objects(child, visit);
            }
        }
        Value::Array(items) => {
            for child in items {
                walk_objects(child, visit);
            }
        }
        _ => {}
    }
}

fn first_text(value: &Value, keys: &[&str]) -> String {
    let mut found = String::new();
    walk_objects(value, &mut |object| {
        if !found.is_empty() {
            return;
        }
        for key in keys {
            if let Some(candidate) = object.get(*key).map(text) {
                let candidate = candidate.trim();
                if !candidate.is_empty() {
                    found = candidate.to_string();
                    return;
                }
            }
        }
    });
    found
}

fn identity(account: &Value) -> (String, String) {
    let header = find_key(account, "activeAccountHeaderRenderer");
    let mut name = header
        .map(|header| text(&header["accountName"]))
        .unwrap_or_default()
        .trim()
        .to_string();
    let mut handle = header
        .map(|header| text(&header["channelHandle"]))
        .unwrap_or_default()
        .trim()
        .trim_start_matches('@')
        .to_string();
    if name.is_empty() {
        name = first_text(
            account,
            &["accountName", "displayName", "profileName", "email"],
        );
    }
    if handle.is_empty() {
        handle = first_text(account, &["channelHandle", "handle"]);
    }
    let label = if !name.is_empty() {
        name.clone()
    } else {
        "YouTube Music".to_string()
    };
    let owner = if !handle.is_empty() {
        handle
    } else if !name.is_empty() {
        name
    } else {
        "ytm-account".to_string()
    };
    (owner, label)
}

fn account_hash(owner: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(owner.as_bytes())
        .iter()
        .take(4)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn track(song: crate::native::YtmSong) -> Track {
    Track {
        path: format!("yt://{}", song.video_id),
        title: song.title,
        artist: song.artist,
        album: song.album,
        duration_secs: song.duration_secs as f64,
        video_id: Some(song.video_id),
        thumbnail_url: song.thumbnail_url,
        ..Default::default()
    }
}

fn songs(pages: &[Value]) -> Vec<Track> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for page in pages {
        walk_renderers(page, &mut |renderer| {
            if let Some(song) = crate::native::ytm_row_song(renderer, "song") {
                if seen.insert(song.video_id.clone()) {
                    out.push(track(song));
                }
            }
        });
    }
    out
}

fn playlist_titles(library: &[Value]) -> HashMap<String, String> {
    let mut titles = HashMap::new();
    for entry in library {
        if entry["kind"].as_str() != Some("playlists") && entry["kind"].as_str() != Some("library")
        {
            continue;
        }
        for page in pages(entry) {
            walk_objects(&page, &mut |object| {
                let title = object
                    .get("musicTwoRowItemRenderer")
                    .or_else(|| object.get("musicResponsiveListItemRenderer"))
                    .map(|renderer| text(&renderer["title"]))
                    .unwrap_or_default();
                if title.trim().is_empty() {
                    return;
                }
                let mut browse = None;
                walk_objects(object, &mut |child| {
                    if browse.is_none() {
                        if let Some(id) = child
                            .pointer("/browseEndpoint/browseId")
                            .and_then(Value::as_str)
                        {
                            if id.starts_with("VL") {
                                browse = Some(id.to_string());
                            }
                        }
                    }
                });
                if let Some(browse) = browse {
                    titles
                        .entry(browse)
                        .or_insert_with(|| title.trim().to_string());
                }
            });
        }
    }
    titles
}

fn pages(entry: &Value) -> Vec<Value> {
    entry
        .get("pages")
        .and_then(Value::as_array)
        .map(|items| items.iter().take(MAX_PAGES).cloned().collect())
        .unwrap_or_default()
}

/// Text-free structural summary of one library response set: renderer names,
/// row counts and which row fields carry the playable id. Enough to tell a
/// sign-in/empty response from a parser gap without storing the library.
fn page_summary(pages: &[Value]) -> String {
    let mut renderers: BTreeMap<String, usize> = BTreeMap::new();
    let mut rows = 0usize;
    let mut playable = 0usize;
    let mut shapes: BTreeMap<String, usize> = BTreeMap::new();
    for page in pages {
        walk_objects(page, &mut |object| {
            for key in object
                .as_object()
                .map(|map| map.keys())
                .into_iter()
                .flatten()
            {
                if key.ends_with("Renderer") || key.ends_with("Continuation") {
                    *renderers.entry(key.clone()).or_default() += 1;
                }
            }
            if let Some(row) = object.get("musicResponsiveListItemRenderer") {
                rows += 1;
                if crate::native::ytm_row_song(row, "song").is_some() {
                    playable += 1;
                }
                let shape = format!(
                    "flex{},overlay{},playlist{},nav{}",
                    row.get("flexColumns")
                        .and_then(Value::as_array)
                        .map_or(0, Vec::len),
                    u8::from(row.get("overlay").is_some()),
                    u8::from(row.get("playlistItemData").is_some()),
                    u8::from(row.get("navigationEndpoint").is_some()),
                );
                *shapes.entry(shape).or_default() += 1;
            }
        });
    }
    let mut top: Vec<String> = renderers
        .iter()
        .map(|(name, count)| format!("{name}={count}"))
        .collect();
    top.truncate(14);
    format!(
        "pages={} rows={rows} playable={playable} renderers[{}] rowShapes[{}]",
        pages.len(),
        top.join(" "),
        shapes
            .iter()
            .map(|(shape, count)| format!("{shape}={count}"))
            .collect::<Vec<_>>()
            .join(" ")
    )
}

fn playlist_header(page: &Value) -> String {
    for key in [
        "musicEditablePlaylistDetailHeaderRenderer",
        "musicDetailHeaderRenderer",
        "musicResponsiveHeaderRenderer",
    ] {
        if let Some(header) = find_key(page, key) {
            let title = text(&header["title"]).trim().to_string();
            if !title.is_empty() {
                return title;
            }
        }
    }
    String::new()
}

fn parse_cookies(value: Option<&Value>) -> Result<Vec<(String, String)>, String> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    if items.len() > MAX_COOKIES {
        return Err("Забагато cookie у даних YouTube Music".into());
    }
    let mut out = Vec::new();
    for item in items {
        let Some(name) = item.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some(value) = item.get("value").and_then(Value::as_str) else {
            continue;
        };
        if name.is_empty() || name.len() > 128 || value.len() > 8192 {
            continue;
        }
        out.push((name.to_string(), value.to_string()));
    }
    Ok(out)
}

fn classify(cookies: &[(String, String)]) -> Credentials {
    const AUTH: &[&str] = &[
        "SAPISID",
        "__Secure-3PAPISID",
        "__Secure-1PAPISID",
        "APISID",
        "SID",
        "HSID",
        "SSID",
        "__Secure-1PSID",
        "__Secure-3PSID",
        "__Secure-1PSIDTS",
        "__Secure-3PSIDTS",
        "LOGIN_INFO",
    ];
    let visible: Vec<String> = cookies
        .iter()
        .filter(|(name, _)| AUTH.contains(&name.as_str()))
        .map(|(name, _)| name.clone())
        .collect();
    let has_sapisid = cookies
        .iter()
        .any(|(name, _)| name == "SAPISID" || name == "__Secure-3PAPISID");
    if has_sapisid {
        let header = cookies
            .iter()
            .filter(|(name, _)| {
                AUTH.contains(&name.as_str())
                    || name.starts_with("__Secure-")
                    || name == "VISITOR_INFO1_LIVE"
            })
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ");
        Credentials::Supported(header)
    } else if visible.is_empty() {
        Credentials::None
    } else {
        Credentials::Unsupported(visible)
    }
}

fn parse_storage(value: Option<&Value>) -> Result<BTreeMap<String, String>, String> {
    let Some(map) = value.and_then(Value::as_object) else {
        return Ok(BTreeMap::new());
    };
    if map.len() > MAX_STORAGE {
        return Err("Забагато записів сховища YouTube Music".into());
    }
    let mut out = BTreeMap::new();
    for (key, value) in map {
        let Some(value) = value.as_str() else {
            continue;
        };
        if key.len() <= 200 && value.len() <= 65536 {
            out.insert(key.clone(), value.to_string());
        }
    }
    Ok(out)
}

fn renderer_names(value: &Value) -> String {
    let mut names: BTreeMap<String, usize> = BTreeMap::new();
    walk_objects(value, &mut |object| {
        for key in object
            .as_object()
            .map(|map| map.keys())
            .into_iter()
            .flatten()
        {
            if key.ends_with("Renderer") {
                *names.entry(key.clone()).or_default() += 1;
            }
        }
    });
    names
        .into_iter()
        .take(12)
        .map(|(name, count)| format!("{name}={count}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn sign_in_prompt(pages: &[Value]) -> bool {
    let mut found = false;
    for page in pages {
        walk_objects(page, &mut |object| {
            if found {
                return;
            }
            let Some(message) = object.get("messageRenderer") else {
                return;
            };
            let body = text(&message["text"]).to_ascii_lowercase();
            let button = message
                .get("button")
                .and_then(|button| find_key(button, "buttonRenderer"))
                .map(|button| text(&button["text"]).to_ascii_lowercase())
                .unwrap_or_default();
            if button.contains("sign in") || body.contains("sign in") || body.contains("увійд")
            {
                found = true;
            }
        });
    }
    found
}

/// Validate and convert one bookmarklet payload.
pub fn parse(value: &Value) -> Result<Export, String> {
    if value["origin"].as_str() != Some("https://music.youtube.com") {
        return Err("Дані надіслано не зі сторінки YouTube Music".into());
    }
    let cookies = parse_cookies(value.get("cookies"))?;
    let credentials = classify(&cookies);
    let storage = parse_storage(value.get("storage"))?;
    let account = value.get("account").cloned().unwrap_or(Value::Null);
    let (owner, label) = identity(&account);
    let hash = account_hash(&owner);
    let mut diagnostics = vec![format!(
        "identity header={} owner=\"{owner}\" label=\"{label}\"",
        find_key(&account, "activeAccountHeaderRenderer").is_some()
    )];
    // Structural summary of the bookmarklet's own InnerTube requests. Header
    // names and sizes only: never cookie/token values or library text.
    if let Some(captured) = value.get("capturedRequests").and_then(Value::as_array) {
        diagnostics.push(format!("capturedRequests={}", captured.len()));
        for (index, request) in captured.iter().take(12).enumerate() {
            let method = request["method"].as_str().unwrap_or("-");
            let url = request["url"].as_str().unwrap_or("-");
            let path = url.split('?').next().unwrap_or(url);
            let status = request["status"].as_u64().unwrap_or(0);
            let header_names = request["headerNames"]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .unwrap_or_default();
            let has_auth = header_names
                .split(',')
                .any(|name| name.eq_ignore_ascii_case("authorization"));
            let response_len = request["response"].as_str().map_or(0, str::len);
            let body_len = request["requestBody"].as_str().map_or(0, str::len);
            diagnostics.push(format!(
                "  cap[{index}] {method} {path} status={status} auth={has_auth} body={body_len} response={response_len} headers[{header_names}]"
            ));
        }
    }
    if let Some(error) = value["accountError"].as_str() {
        diagnostics.push(format!("accountError: {error}"));
    }
    diagnostics.push(format!("account renderers: {}", renderer_names(&account)));
    if let Some(ytcfg) = value.get("ytcfg") {
        diagnostics.push(format!(
            "ytcfg loggedIn={} visitor={} pageId={} sessionIndex={}",
            ytcfg["loggedIn"].as_bool().unwrap_or(false),
            ytcfg["visitorData"].is_string(),
            ytcfg["pageId"].is_string(),
            ytcfg["sessionIndex"].as_u64().unwrap_or(0)
        ));
    }
    if sign_in_prompt(std::slice::from_ref(&account)) {
        diagnostics.push("account menu returned a sign-in prompt".into());
    }
    let library: Vec<Value> = value
        .get("library")
        .and_then(Value::as_array)
        .map(|items| items.iter().take(MAX_LIBRARY_ENTRIES).cloned().collect())
        .unwrap_or_default();
    if library.is_empty() {
        return Err(
            "YouTube Music не передав бібліотеку. Увійдіть у браузері та повторіть.".into(),
        );
    }
    let titles = playlist_titles(&library);
    let mut playlists = Vec::new();
    let mut errors = Vec::new();
    let mut page_count = 0usize;
    let mut sign_in_reported = false;
    for entry in &library {
        let kind = entry["kind"].as_str().unwrap_or_default();
        if let Some(error) = entry["error"].as_str() {
            errors.push(format!("YouTube Music · {kind}: {error}"));
            diagnostics.push(format!(
                "{kind} {}: error {error}",
                entry["browseId"].as_str().unwrap_or("-")
            ));
            continue;
        }
        let entry_pages = pages(entry);
        page_count += entry_pages.len();
        diagnostics.push(format!(
            "{kind} {}: {}",
            entry["browseId"].as_str().unwrap_or("-"),
            page_summary(&entry_pages)
        ));
        if sign_in_prompt(&entry_pages) {
            if !sign_in_reported {
                errors.push(
                    "YouTube Music не бачить входу: увійдіть у music.youtube.com у цьому браузері та натисніть букмарклет ще раз."
                        .into(),
                );
                sign_in_reported = true;
            }
            continue;
        }
        match kind {
            "liked" => {
                let tracks = songs(&entry_pages);
                if !tracks.is_empty() {
                    playlists.push(ImportedPlaylist {
                        id: format!("ytm-liked-{hash}"),
                        name: "YouTube Music · Liked".into(),
                        tracks,
                    });
                }
            }
            "songs" | "library" => {
                let tracks = songs(&entry_pages);
                if !tracks.is_empty() {
                    playlists.push(ImportedPlaylist {
                        id: format!("ytm-library-{hash}"),
                        name: "YouTube Music · Library".into(),
                        tracks,
                    });
                }
            }
            "playlist" => {
                let browse = entry["browseId"].as_str().unwrap_or_default();
                let source = browse.strip_prefix("VL").unwrap_or(browse);
                if source.is_empty() {
                    continue;
                }
                let tracks = songs(&entry_pages);
                if tracks.is_empty() {
                    continue;
                }
                let name = titles
                    .get(browse)
                    .cloned()
                    .or_else(|| entry_pages.first().map(playlist_header))
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| format!("YouTube Music · {source}"));
                let id = format!("ytm-{hash}-{source}");
                playlists.push(ImportedPlaylist {
                    id: id.chars().take(80).collect(),
                    name,
                    tracks,
                });
            }
            "albums" | "artists" => {
                errors.push(
                    "Альбоми та виконавці не зберігаються у Vey як окремі об’єкти; їхні треки є в бібліотеці."
                        .into(),
                );
            }
            _ => {}
        }
    }
    if playlists.is_empty() {
        errors.push("Не знайдено жодної композиції для імпорту.".into());
    }
    let mut unique = HashSet::new();
    errors.retain(|error| unique.insert(error.clone()));
    diagnostics.push(format!(
        "result playlists={} errors={} credentials={} storageKeys={}",
        playlists.len(),
        errors.len(),
        match &credentials {
            Credentials::None => "none",
            Credentials::Unsupported(_) => "unsupported",
            Credentials::Supported(_) => "sapisid",
        },
        storage.len()
    ));
    Ok(Export {
        owner,
        label,
        playlists,
        errors,
        credentials,
        storage_keys: storage.len(),
        pages: page_count,
        diagnostics,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(video_id: &str, title: &str, artist: &str) -> Value {
        json!({
            "musicResponsiveListItemRenderer": {
                "flexColumns": [
                    {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": title}]}}},
                    {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": artist}]}}}
                ],
                "overlay": {"musicItemThumbnailOverlayRenderer": {"content": {"musicPlayButtonRenderer": {
                    "playNavigationEndpoint": {"watchEndpoint": {"videoId": video_id}}
                }}}}
            }
        })
    }

    #[test]
    fn imports_identity_playlists_liked_and_library() {
        let payload = json!({
            "code": "c",
            "origin": "https://music.youtube.com",
            "cookies": [{"name": "PREF", "value": "x"}],
            "storage": {"yt.token": "secret"},
            "account": {"header": {"activeAccountHeaderRenderer": {
                "accountName": {"runs": [{"text": "Test User"}]},
                "channelHandle": {"runs": [{"text": "@testuser"}]}
            }}},
            "library": [
                {"kind": "playlists", "browseId": "FEmusic_liked_playlists", "pages": [{
                    "contents": [{"musicTwoRowItemRenderer": {
                        "title": {"runs": [{"text": "My Playlist"}]},
                        "navigationEndpoint": {"browseEndpoint": {"browseId": "VLPL123"}}
                    }}]
                }]},
                {"kind": "playlist", "browseId": "VLPL123", "pages": [{
                    "header": {"musicEditablePlaylistDetailHeaderRenderer": {"title": {"runs": [{"text": "My Playlist"}]}}},
                    "contents": [row("abcdefghijk", "Song", "Artist"), row("lmnopqrstuv", "Other", "Artist")]
                }]},
                {"kind": "liked", "browseId": "FEmusic_liked_videos", "pages": [{
                    "contents": [row("abcdefghijk", "Song", "Artist")]
                }]},
                {"kind": "songs", "browseId": "FEmusic_library_privately_owned_tracks", "pages": [{
                    "contents": [row("zyxwvutsrqp", "Library", "Artist")]
                }]},
                {"kind": "albums", "browseId": "FEmusic_library_privately_owned_releases", "pages": [{}]}
            ]
        });
        let export = parse(&payload).unwrap();
        assert_eq!(export.owner, "testuser");
        assert_eq!(export.label, "Test User");
        assert_eq!(export.pages, 5);
        assert_eq!(export.storage_keys, 1);
        let playlist = export
            .playlists
            .iter()
            .find(|p| p.name == "My Playlist")
            .unwrap();
        assert_eq!(playlist.tracks.len(), 2);
        assert_eq!(playlist.tracks[0].path, "yt://abcdefghijk");
        assert!(playlist.id.starts_with("ytm-"));
        assert!(export
            .playlists
            .iter()
            .any(|p| p.id.starts_with("ytm-liked-") && p.tracks.len() == 1));
        assert!(export
            .playlists
            .iter()
            .any(|p| p.id.starts_with("ytm-library-")));
        assert!(matches!(export.credentials, Credentials::None));
        assert!(export.errors.iter().any(|error| error.contains("Альбоми")));
    }

    #[test]
    fn reports_visible_auth_cookies_and_rejects_foreign_origin() {
        let payload = json!({
            "origin": "https://music.youtube.com",
            "cookies": [{"name": "SAPISID", "value": "visible"}, {"name": "LOGIN_INFO", "value": "x"}],
            "library": [{"kind": "liked", "pages": []}]
        });
        let export = parse(&payload).unwrap();
        match export.credentials {
            Credentials::Supported(header) => {
                assert!(header.contains("SAPISID=visible"));
                assert!(header.contains("LOGIN_INFO=x"));
            }
            _ => panic!("supported header expected"),
        }
        let foreign = json!({"origin": "https://evil.example", "library": []});
        assert!(parse(&foreign).is_err());
    }

    #[test]
    fn no_sapisid_means_the_session_cannot_be_reused() {
        let payload = json!({
            "origin": "https://music.youtube.com",
            "cookies": [{"name": "LOGIN_INFO", "value": "x"}],
            "library": [{"kind": "liked", "pages": []}]
        });
        let export = parse(&payload).unwrap();
        match export.credentials {
            Credentials::Unsupported(names) => assert_eq!(names, vec!["LOGIN_INFO"]),
            _ => panic!("unsupported credentials expected"),
        }
    }

    #[tokio::test]
    #[ignore = "uses the locally stored YouTube Music session; run manually"]
    async fn live_stored_session_imports_library() {
        let Some(cookie) = crate::ytm_session::stored_cookie("ytm-account").unwrap() else {
            eprintln!("[live] no stored YouTube Music session");
            return;
        };
        let payload = crate::ytm_session::library_payload(&cookie).await.unwrap();
        let export = parse(&payload).unwrap();
        eprintln!("[live] identity: {} / {}", export.owner, export.label);
        eprintln!("[live] playlists: {}", export.playlists.len());
        for playlist in &export.playlists {
            eprintln!(
                "[live] playlist {} tracks={}",
                playlist.id,
                playlist.tracks.len()
            );
        }
        for line in &export.diagnostics {
            eprintln!("[live] {line}");
        }
    }

    #[tokio::test]
    #[ignore = "uses the locally stored YouTube Music session; run manually"]
    async fn live_stored_session_message() {
        let Some(cookie) = crate::ytm_session::stored_cookie("ytm-account").unwrap() else {
            eprintln!("[live] no stored YouTube Music session");
            return;
        };
        let payload = crate::ytm_session::library_payload(&cookie).await.unwrap();
        for entry in payload["library"].as_array().cloned().unwrap_or_default() {
            let kind = entry["kind"].as_str().unwrap_or("-");
            for page in entry["pages"].as_array().cloned().unwrap_or_default() {
                if let Some(message) = find_key(&page, "messageRenderer") {
                    let body = message.get("text").map(text).unwrap_or_default();
                    let button = message
                        .get("button")
                        .and_then(|button| find_key(button, "buttonRenderer"))
                        .and_then(|button| button.get("text"))
                        .map(text)
                        .unwrap_or_default();
                    eprintln!("[live] {kind}: message=\"{body}\" button=\"{button}\"");
                }
            }
        }
    }
}
