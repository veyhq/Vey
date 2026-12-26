use super::*;
/// Public playlist import is independent of account OAuth. Fetch every page,
/// retain source order/repeats, and fail rather than publish a truncated list.
pub async fn import_public_playlist(
    link: String,
) -> Result<crate::library_import::ImportedPlaylist, String> {
    use crate::library_import::{playlist_link, Provider};
    let (provider, id) = playlist_link(&link)?;
    match provider {
        Provider::Youtube => ytm_import_playlist(link).await,
        Provider::Spotify => crate::spotify_import::import_playlist(id).await,
    }
}

pub async fn ytm_import_playlist(
    link: String,
) -> Result<crate::library_import::ImportedPlaylist, String> {
    use crate::library_import::{local_id, playlist_link, ImportedPlaylist, Provider};
    let (provider, id) = playlist_link(&link)?;
    if provider != Provider::Youtube {
        return Err("Цей імпортер приймає лише YouTube Music плейлісти.".into());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| "Не вдалося створити підключення")?;
    let auth = youtube_auth(&client).await;
    let mut token: Option<String> = None;
    let mut seen = std::collections::HashSet::new();
    let mut tracks = Vec::new();
    let mut title = String::new();
    for _ in 0..400 {
        let mut body = serde_json::json!({"context":innertube_context("WEB_REMIX",YT_REMIX_VERSION,auth.visitor.as_deref())});
        if let Some(token) = &token {
            body["continuation"] = token.clone().into();
        } else {
            body["browseId"] = format!("VL{id}").into();
        }
        let page = ytm_innertube_post(
            &client,
            "browse",
            &body,
            &auth,
            YT_REMIX_VERSION,
            token.as_deref(),
        )
        .await
        .ok_or("Не вдалося прочитати плейліст. Перевірте доступ і спробуйте знову.")?;
        let (rows, next) = public_playlist_page(&page)?;
        if title.is_empty() {
            title = public_playlist_title(&page).unwrap_or_default();
        }
        tracks.extend(rows);
        if tracks.len() > 20000 {
            return Err("Плейліст перевищує ліміт 20 000 композицій; імпорт скасовано".into());
        }
        match next {
            Some(next) => {
                if !seen.insert(next.clone()) {
                    return Err("Сервіс повторив сторінку плейліста; імпорт скасовано".into());
                }
                token = Some(next);
            }
            None => {
                return Ok(ImportedPlaylist {
                    id: local_id(Provider::Youtube, "public", &id),
                    name: if title.is_empty() {
                        format!("YouTube Music · {id}")
                    } else {
                        title
                    },
                    tracks,
                })
            }
        }
    }
    Err("Забагато сторінок плейліста; імпорт скасовано".into())
}
pub(super) fn find_playlist_node<'a>(
    value: &'a serde_json::Value,
    keys: &[&str],
    depth: usize,
) -> Option<&'a serde_json::Value> {
    if depth > 32 {
        return None;
    }
    match value {
        serde_json::Value::Object(map) => {
            for key in keys {
                if let Some(node) = map.get(*key) {
                    return Some(node);
                }
            }
            map.values()
                .find_map(|v| find_playlist_node(v, keys, depth + 1))
        }
        serde_json::Value::Array(items) => items
            .iter()
            .find_map(|v| find_playlist_node(v, keys, depth + 1)),
        _ => None,
    }
}
pub(super) fn public_playlist_title(value: &serde_json::Value) -> Option<String> {
    find_playlist_node(
        value,
        &["musicResponsiveHeaderRenderer", "musicDetailHeaderRenderer"],
        0,
    )
    .and_then(|v| v.get("title"))
    .map(ytm_text)
    .filter(|s| !s.trim().is_empty())
}
pub(super) fn public_playlist_page(
    value: &serde_json::Value,
) -> Result<(Vec<crate::services::Track>, Option<String>), String> {
    let shelf = find_playlist_node(
        value,
        &[
            "musicPlaylistShelfRenderer",
            "musicPlaylistShelfContinuation",
            "musicShelfContinuation",
        ],
        0,
    );
    let action = if shelf.is_none() {
        find_playlist_node(value, &["appendContinuationItemsAction"], 0)
    } else {
        None
    };
    let node = shelf
        .or(action)
        .ok_or("Плейліст приватний, недоступний або має непідтримуваний формат")?;
    let items = node
        .get("contents")
        .or_else(|| node.get("continuationItems"))
        .and_then(|v| v.as_array())
        .ok_or("Некоректний вміст плейліста")?;
    let mut tracks = Vec::new();
    let mut next = node
        .pointer("/continuations/0/nextContinuationData/continuation")
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    for item in items {
        if let Some(row) = item.get("musicResponsiveListItemRenderer") {
            tracks.push(
                public_playlist_track(row)
                    .ok_or("Композиція не має доступного ID; неповний імпорт не збережено")?,
            );
        } else if let Some(token) = item
            .pointer("/continuationItemRenderer/continuationEndpoint/continuationCommand/token")
            .and_then(|v| v.as_str())
        {
            next = Some(token.into());
        } else {
            return Err("Непідтримувана композиція плейліста; імпорт скасовано".into());
        }
    }
    Ok((tracks, next.filter(|s| !s.is_empty())))
}

pub(super) fn public_playlist_track(row: &serde_json::Value) -> Option<crate::services::Track> {
    if let Some(song) = ytm_row_song(row, "song") {
        return Some(crate::services::Track {
            path: format!("yt://{}", song.video_id),
            video_id: Some(song.video_id),
            title: song.title,
            artist: song.artist,
            album: song.album,
            duration_secs: song.duration_secs as f64,
            thumbnail_url: song.thumbnail_url,
            ..Default::default()
        });
    }
    // Unavailable/deleted entries can still expose their real playlist video ID.
    // Keep that reference and source label instead of dropping its position.
    let id = row.pointer("/playlistItemData/videoId")?.as_str()?;
    if id.len() != 11
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return None;
    }
    let title = row
        .pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text")
        .map(ytm_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unavailable track".into());
    Some(crate::services::Track {
        path: format!("yt://{id}"),
        video_id: Some(id.into()),
        title,
        thumbnail_url: ytm_thumbnail(row),
        ..Default::default()
    })
}

pub async fn ytm_collection_tracks(id: String) -> Result<Vec<crate::services::Track>, String> {
    if id.is_empty()
        || id.len() > 200
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err("Invalid collection".into());
    }
    if let Some(playlist) = id.strip_prefix("VL") {
        return ytm_import_playlist(format!(
            "https://music.youtube.com/playlist?list={playlist}"
        ))
        .await
        .map(|p| p.tracks);
    }
    ytm_browse(Some(id), Some(100)).await.map(|rows| {
        rows.into_iter()
            .filter(|s| !s.video_id.is_empty())
            .map(|s| crate::services::Track {
                path: format!("yt://{}", s.video_id),
                video_id: Some(s.video_id),
                clip_video_id: (!s.clip_video_id.is_empty()).then_some(s.clip_video_id),
                title: s.title,
                artist: s.artist,
                album: s.album,
                duration_secs: s.duration_secs as f64,
                thumbnail_url: s.thumbnail_url,
                catalog_metadata: None,
            })
            .collect()
    })
}

pub(super) fn parse_ytm_artist_page(value: &serde_json::Value) -> crate::discovery::ArtistPage {
    let header = value
        .pointer("/header/musicImmersiveHeaderRenderer")
        .or_else(|| value.pointer("/header/musicVisualHeaderRenderer"))
        .or_else(|| value.pointer("/header/musicDetailHeaderRenderer"));
    let name = header
        .and_then(|h| h.get("title"))
        .map(ytm_text)
        .unwrap_or_default()
        .trim()
        .to_string();
    let description = header
        .and_then(|h| h.get("description"))
        .map(ytm_text)
        .unwrap_or_default()
        .trim()
        .to_string();
    let monthly = header
        .and_then(|h| h.get("monthlyListenerCount").or_else(|| h.get("subtitle")))
        .map(ytm_text)
        .unwrap_or_default()
        .trim()
        .to_string();
    let subs = header
        .and_then(|h| {
            h.pointer("/subscriptionButton/subscribeButtonRenderer/longSubscriberCountText")
                .or_else(|| {
                    h.pointer("/subscriptionButton/subscribeButtonRenderer/subscriberCountText")
                })
                .or_else(|| {
                    h.pointer(
                        "/subscriptionButton/subscribeButtonRenderer/shortSubscriberCountText",
                    )
                })
        })
        .map(ytm_text)
        .unwrap_or_default()
        .trim()
        .to_string();
    let subscribers = match (monthly.is_empty(), subs.is_empty()) {
        (false, false) if monthly != subs => format!("{monthly} · {subs}"),
        (false, _) => monthly,
        (true, false) => subs,
        (true, true) => String::new(),
    };
    let thumbnail_url = header
        .map(|h| {
            let banner = ytm_banner_thumbnail(h);
            if banner.is_empty() {
                ytm_thumbnail(h)
            } else {
                banner
            }
        })
        .unwrap_or_default();

    let mut catalog = crate::discovery::parse(value);
    let mut seen = std::collections::HashSet::new();
    let tracks = catalog
        .sections
        .iter()
        .filter(|section| section.kind == "song")
        .flat_map(|section| {
            section
                .items
                .iter()
                .filter_map(crate::discovery::Item::track)
        })
        .filter(|track| seen.insert(track.path.clone()))
        .collect();
    catalog.sections.retain(|section| {
        matches!(
            section.kind.as_str(),
            "album" | "video" | "artist" | "playlist"
        )
    });
    for (index, section) in catalog.sections.iter_mut().enumerate() {
        section.key = format!("artist-page-{index}-{}", section.kind);
    }
    crate::discovery::ArtistPage {
        name,
        description,
        subscribers,
        thumbnail_url,
        tracks,
        catalog,
    }
}

pub(super) fn parse_ytm_artist_id(json: &serde_json::Value, query: &str) -> Option<String> {
    let target = crate::services::normalize_music_text(query);
    let mut candidates: Vec<(String, String)> = Vec::new();
    fn visit(value: &serde_json::Value, out: &mut Vec<(String, String)>) {
        let Some(object) = value.as_object() else {
            if let Some(items) = value.as_array() {
                for item in items {
                    visit(item, out);
                }
            }
            return;
        };
        for key in [
            "musicCardShelfRenderer",
            "musicResponsiveListItemRenderer",
            "musicTwoRowItemRenderer",
        ] {
            if let Some(node) = object.get(key) {
                let id = node
                    .pointer("/navigationEndpoint/browseEndpoint/browseId")
                    .or_else(|| {
                        node.pointer("/title/runs/0/navigationEndpoint/browseEndpoint/browseId")
                    })
                    .and_then(serde_json::Value::as_str);
                if let Some(id) = id.filter(|id| id.starts_with("UC")) {
                    let title = node
                        .get("title")
                        .or_else(|| {
                            node.pointer(
                                "/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text",
                            )
                        })
                        .map(ytm_text)
                        .unwrap_or_default();
                    out.push((id.to_string(), title));
                }
            }
        }
        for child in object.values() {
            visit(child, out);
        }
    }
    visit(json, &mut candidates);
    if !target.is_empty() {
        if let Some((id, _)) = candidates
            .iter()
            .find(|(_, title)| crate::services::normalize_music_text(title) == target)
        {
            return Some(id.clone());
        }
    }
    candidates.into_iter().next().map(|(id, _)| id)
}

pub async fn ytm_artist_by_name(name: String) -> Result<crate::discovery::ArtistPage, String> {
    let clean = name
        .split([',', '&', '·', ';'])
        .next()
        .unwrap_or(&name)
        .trim()
        .to_string();
    if clean.is_empty() {
        return Err("Вкажіть виконавця".into());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let auth = youtube_auth(&client).await;
    let mut browse_id = None;
    for params in [Some(SEARCH_PARAMS_ARTISTS), None] {
        let mut body = serde_json::json!({
            "context": innertube_context("WEB_REMIX", YT_REMIX_VERSION, auth.visitor.as_deref()),
            "query": clean,
        });
        if let Some(filter) = params {
            body["params"] = serde_json::Value::String(filter.to_string());
        }
        if let Some(json) =
            ytm_innertube_post(&client, "search", &body, &auth, YT_REMIX_VERSION, None).await
        {
            if let Some(id) = parse_ytm_artist_id(&json, &clean) {
                browse_id = Some(id);
                break;
            }
        }
    }
    let id = browse_id.ok_or_else(|| "Виконавця не знайдено у YouTube Music".to_string())?;
    ytm_artist_page(id).await
}

pub async fn ytm_artist_page(id: String) -> Result<crate::discovery::ArtistPage, String> {
    if !id.starts_with("UC")
        || id.len() > 200
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err("Invalid artist".into());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let auth = youtube_auth(&client).await;
    let body = serde_json::json!({"context":innertube_context("WEB_REMIX",YT_REMIX_VERSION,auth.visitor.as_deref()),"browseId":id});
    let response = ytm_innertube_post(&client, "browse", &body, &auth, YT_REMIX_VERSION, None)
        .await
        .ok_or("Сторінка виконавця недоступна")?;
    let page = parse_ytm_artist_page(&response);
    if page.tracks.is_empty() && page.catalog.sections.is_empty() {
        return Err("Сторінка виконавця порожня".into());
    }
    Ok(page)
}

pub async fn ytm_home_catalog(query: Option<String>) -> Result<crate::discovery::Catalog, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let auth = youtube_auth(&client).await;
    let body = serde_json::json!({"context":innertube_context("WEB_REMIX",YT_REMIX_VERSION,auth.visitor.as_deref()),"browseId":"FEmusic_home"});
    let mut catalog = ytm_innertube_post(&client, "browse", &body, &auth, YT_REMIX_VERSION, None)
        .await
        .map(|json| crate::discovery::parse(&json))
        .unwrap_or_default();
    if !catalog.sections.iter().any(|s| s.kind == "video") {
        let query = query
            .filter(|q| !q.trim().is_empty())
            .or_else(|| {
                catalog
                    .sections
                    .iter()
                    .flat_map(|s| s.items.iter())
                    .find(|item| item.kind == "song" && !item.artist.trim().is_empty())
                    .map(|item| item.artist.clone())
            })
            .unwrap_or_else(|| "music videos".into());
        let body = serde_json::json!({"context":innertube_context("WEB_REMIX",YT_REMIX_VERSION,auth.visitor.as_deref()),"query":query,"params":SEARCH_PARAMS_VIDEOS});
        if let Some(json) =
            ytm_innertube_post(&client, "search", &body, &auth, YT_REMIX_VERSION, None).await
        {
            let items: Vec<_> = parse_ytm_songs(&json, 10)
                .into_iter()
                .filter(|s| crate::services::video_id(&s.video_id))
                .map(|s| crate::discovery::Item {
                    key: format!("yt://{}", s.video_id),
                    path: format!("yt://{}", s.video_id),
                    video_id: s.video_id,
                    kind: "video".into(),
                    title: s.title,
                    subtitle: s.artist.clone(),
                    artist: s.artist,
                    album: s.album,
                    duration_secs: s.duration_secs as f64,
                    thumbnail_url: if s.clip_url.is_empty() {
                        s.thumbnail_url
                    } else {
                        s.clip_url
                    },
                    ..Default::default()
                })
                .collect();
            if !items.is_empty() {
                catalog.sections.insert(
                    0,
                    crate::discovery::Section {
                        key: "music-videos".into(),
                        title: "Музичні відео для вас".into(),
                        kind: "video".into(),
                        items,
                        ..Default::default()
                    },
                );
            }
        }
    }
    catalog.sections.truncate(8);
    catalog.updated_at = crate::services::now_ms();
    if catalog.sections.is_empty() {
        Err("Home catalog unavailable".into())
    } else {
        Ok(catalog)
    }
}

pub async fn ytm_browse(
    browse_id: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<YtmBrowseItem>, String> {
    let limit = limit.unwrap_or(30).clamp(1, 100);
    let id = browse_id.unwrap_or_else(|| "FEmusic_home".to_string());
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let auth = youtube_auth(&client).await;
    let version = YT_REMIX_VERSION;
    let body = serde_json::json!({
        "context": innertube_context("WEB_REMIX", &version, auth.visitor.as_deref()),
        "browseId": id,
    });
    let Some(json) = ytm_innertube_post(&client, "browse", &body, &auth, &version, None).await
    else {
        return Err(format!("browse {id} failed"));
    };
    let mut items = parse_ytm_browse_response(&json, limit);

    // `FEmusic_charts` does not return tracks in its first page: it returns
    // artist/category tiles and puts the actual chart entries behind a
    // continuation. Without following it, charts looked empty.
    if items.is_empty() {
        let mut tokens: Vec<String> = Vec::new();
        if let Some(token) = ytm_next_continuation(&json) {
            tokens.push(token);
        }
        // Also collect any continuation embedded in a section list.
        if let Some(sections) = json.pointer(
            "/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents",
        ).and_then(|c| c.as_array()) {
            for section in sections {
                if let Some(token) = section
                    .pointer("/musicShelfRenderer/continuations/0/nextContinuationData/continuation")
                    .and_then(|value| value.as_str())
                {
                    if !token.is_empty() && !tokens.contains(&token.to_string()) {
                        tokens.push(token.to_string());
                    }
                }
            }
        }
        for token in tokens.iter().take(3) {
            let body = serde_json::json!({
                "context": innertube_context("WEB_REMIX", &version, auth.visitor.as_deref()),
                "continuation": token,
            });
            let Some(page) =
                ytm_innertube_post(&client, "browse", &body, &auth, &version, Some(token)).await
            else {
                continue;
            };
            items.extend(parse_ytm_browse_continuation(&page, limit));
            if items.len() >= limit {
                break;
            }
        }
        items.truncate(limit);
    }
    eprintln!("[ytm-browse] id=\"{id}\" items={}", items.len());
    Ok(items)
}

/// Rows from a browse continuation page, which sit outside any tab/section
/// wrapper.
///
/// A continuation response can wrap its rows three different ways, so try each
/// container rather than assuming one: a bare `musicShelfContinuation`, a
/// playlist shelf, or a `sectionListContinuation` that itself holds carousels.
pub(super) fn parse_ytm_browse_continuation(
    json: &serde_json::Value,
    limit: usize,
) -> Vec<YtmBrowseItem> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut category = "Charts".to_string();

    let push_items = |items: &[serde_json::Value],
                      category: &str,
                      out: &mut Vec<YtmBrowseItem>,
                      seen: &mut std::collections::HashSet<String>,
                      limit: usize| {
        for item in items {
            if out.len() >= limit {
                break;
            }
            let candidate = if let Some(row) = item.get("musicResponsiveListItemRenderer") {
                ytm_browse_item_from_row(row, &category)
            } else if let Some(tile) = item.get("musicTwoRowItemRenderer") {
                ytm_browse_item_from_tile(tile, &category)
            } else {
                None
            };
            if let Some(song) = candidate {
                if seen.insert(song.video_id.clone()) {
                    out.push(song);
                }
            }
        }
    };

    let continuation = json.pointer("/continuationContents");
    if let Some(title) = continuation
        .and_then(|c| {
            c.pointer("/musicShelfContinuation/header/musicShelfHeaderBasicRenderer/title")
        })
        .map(ytm_text)
    {
        if !title.trim().is_empty() {
            category = title;
        }
    }
    if let Some(items) = continuation
        .and_then(|c| c.pointer("/musicShelfContinuation/contents"))
        .and_then(|c| c.as_array())
    {
        push_items(items, &category, &mut out, &mut seen, limit);
    }
    if let Some(items) = continuation
        .and_then(|c| c.pointer("/musicPlaylistShelfContinuation/contents"))
        .and_then(|c| c.as_array())
    {
        push_items(items, &category, &mut out, &mut seen, limit);
    }
    // `sectionListContinuation` nests whole carousels, not rows.
    if let Some(sections) = continuation
        .and_then(|c| c.pointer("/sectionListContinuation/contents"))
        .and_then(|c| c.as_array())
    {
        for section in sections {
            let shelf_category = section
                .pointer("/musicCarouselShelfRenderer/header/musicCarouselShelfBasicHeaderRenderer/title")
                .or_else(|| section.pointer("/musicShelfRenderer/title"))
                .map(ytm_text)
                .filter(|t| !t.trim().is_empty());
            if let Some(title) = shelf_category.clone() {
                category = title;
            }
            if let Some(items) = section
                .get("musicCarouselShelfRenderer")
                .and_then(|c| c.get("contents"))
                .or_else(|| {
                    section
                        .get("musicShelfRenderer")
                        .and_then(|c| c.get("contents"))
                })
                .and_then(|c| c.as_array())
            {
                push_items(items, &category, &mut out, &mut seen, limit);
            }
        }
    }
    out
}

pub async fn ytm_recommendations(
    video_id: Option<String>,
    query: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<YtmBrowseItem>, String> {
    let limit = limit.unwrap_or(20).clamp(1, 50);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let auth = youtube_auth(&client).await;
    let visitor = auth.visitor.clone();
    let version = YT_REMIX_VERSION;

    // 1. If video_id provided, call /next for algorithmic radio recommendations
    if let Some(id) = video_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if id.len() == 11
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            let body = serde_json::json!({
                "context": innertube_context("WEB_REMIX", &version, visitor.as_deref()),
                "videoId": id,
            });
            let mut req = client
                .post(format!(
                    "https://music.youtube.com/youtubei/v1/next?key={}&prettyPrint=false",
                    auth.api_key
                ))
                .header("User-Agent", YT_UA)
                .header("Content-Type", "application/json")
                .header("Origin", "https://music.youtube.com")
                .header("Referer", "https://music.youtube.com/")
                .header("x-youtube-client-name", "67")
                .header("x-youtube-client-version", YT_REMIX_VERSION)
                .header("sec-ch-ua-full-version", YT_SEC_CH_UA_FULL);
            if let Some(data) = visitor.as_deref() {
                req = req.header("X-Goog-Visitor-Id", data);
            }
            if let Ok(res) = req.json(&body).send().await {
                if res.status().is_success() {
                    if let Ok(json) = res.json::<serde_json::Value>().await {
                        let items = parse_ytm_next_response(&json, limit);
                        if !items.is_empty() {
                            eprintln!("[ytm-recom] via=next videoId={id} items={}", items.len());
                            return Ok(items);
                        }
                    }
                }
            }
        }
    }

    // 2. If query provided, search YTM and map to browse items
    if let Some(q) = query.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let songs = ytm_search_songs(q.to_string(), Some(limit)).await?;
        if !songs.is_empty() {
            let items: Vec<YtmBrowseItem> = songs
                .into_iter()
                .map(|s| YtmBrowseItem {
                    video_id: s.video_id,
                    title: s.title,
                    artist: s.artist,
                    album: s.album,
                    // Carry the resolved pair through — dropping them here left
                    // every search-based recommendation with a blank cover.
                    thumbnail_url: s.thumbnail_url,
                    clip_url: s.clip_url,
                    clip_video_id: s.clip_video_id,
                    duration_secs: s.duration_secs,
                    category: format!("Based on {}", q),
                })
                .collect();
            eprintln!("[ytm-recom] via=search query=\"{q}\" items={}", items.len());
            return Ok(items);
        }
    }

    // 3. Fallback to home/editorial recommendations
    ytm_browse(Some("FEmusic_home".to_string()), Some(limit)).await
}
