use super::*;
pub(super) fn parse_ytm_suggestions(json: &serde_json::Value, limit: usize) -> Vec<YtmSuggestion> {
    let host = parse_ytm_suggestions_host(json, usize::MAX);
    yt_rust::providers::youtube_music::parse_suggestions(json)
        .into_iter()
        .filter(|suggestion| !suggestion.text.trim().is_empty())
        .take(limit)
        .map(|suggestion| {
            host.iter()
                .find(|item| item.text == suggestion.text)
                .cloned()
                .unwrap_or_else(|| YtmSuggestion {
                    runs: vec![YtmSuggestionRun {
                        text: suggestion.text.clone(),
                        bold: false,
                    }],
                    text: suggestion.text,
                    from_history: false,
                })
        })
        .collect()
}

pub(super) fn parse_ytm_suggestions_host(
    json: &serde_json::Value,
    limit: usize,
) -> Vec<YtmSuggestion> {
    let Some(contents) = json
        .pointer("/contents/0/searchSuggestionsSectionRenderer/contents")
        .and_then(|contents| contents.as_array())
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for entry in contents {
        // History entries use a different renderer but the same inner shape.
        let node = entry
            .get("searchSuggestionRenderer")
            .or_else(|| entry.get("historySuggestionRenderer"));
        let Some(node) = node else { continue };
        let text = node
            .pointer("/navigationEndpoint/searchEndpoint/query")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if text.is_empty() || !seen.insert(text.clone()) {
            continue;
        }
        let runs = node
            .pointer("/suggestion/runs")
            .and_then(|runs| runs.as_array())
            .map(|runs| {
                runs.iter()
                    .map(|run| YtmSuggestionRun {
                        text: run
                            .get("text")
                            .and_then(|value| value.as_str())
                            .unwrap_or("")
                            .to_string(),
                        bold: run
                            .get("bold")
                            .and_then(|value| value.as_bool())
                            .unwrap_or(false),
                    })
                    .collect()
            })
            .unwrap_or_else(|| {
                vec![YtmSuggestionRun {
                    text: text.clone(),
                    bold: false,
                }]
            });
        let from_history = node
            .pointer("/serviceEndpoint/feedbackEndpoint/feedbackToken")
            .is_some();
        out.push(YtmSuggestion {
            text,
            runs,
            from_history,
        });
        if out.len() >= limit {
            break;
        }
    }
    out
}

/// Width/height declared by a YT Music thumbnail entry, when present.
pub(super) fn ytm_thumb_size(entry: &serde_json::Value) -> (u32, u32) {
    let read = |key: &str| {
        entry
            .get(key)
            .and_then(|v| v.as_u64())
            .map(|n| n as u32)
            .unwrap_or(0)
    };
    (read("width"), read("height"))
}

/// Rewrite a YouTube cover URL to the highest quality bytes available.
///
/// `lh3.googleusercontent.com` sizing suffixes (`=w544-h544-l90-rj`) *replace*
/// the stored image with a re-encoded crop, so the API's own URL is already
/// downscaled and blurry on HiDPI displays. `=s0` returns the **original**
/// uploaded bytes, which is the real album art at full resolution — the
/// browser downscales it per `srcset` at paint time, so it stays sharp on
/// every display density. Non-Google hosts pass through untouched.
pub(super) fn upgrade_cover_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() || !trimmed.contains("googleusercontent.com") {
        return trimmed.to_string();
    }
    // Strip whatever sizing suffix is present (`=w544-h544-l90-rj`, `=s0`,
    // `=h720`) so the request is always built from a clean base. Appending
    // unconditionally keeps this idempotent: an existing `=s0` is stripped and
    // re-added rather than doubling up.
    let base = match trimmed.rfind('=') {
        Some(idx) if idx > trimmed.len().saturating_sub(24) => &trimmed[..idx],
        _ => trimmed,
    };
    format!("{base}=s0")
}

/// True when a googleusercontent sizing suffix is present (`=w…`, `=s0`, `=h…`).
pub(super) fn has_size_suffix(url: &str) -> bool {
    match url.rfind('=') {
        Some(idx) => {
            let tail = &url[idx + 1..];
            !tail.is_empty() && tail.len() <= 24 && !tail.contains('/')
        }
        None => false,
    }
}

/// The `thumbnails` array a YT Music renderer carries, across every shape
/// InnerTube uses (music item, tile, carousel card, plain video renderer).
pub(super) fn ytm_thumb_list(value: &serde_json::Value) -> Option<&Vec<serde_json::Value>> {
    value
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .or_else(|| value.pointer("/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails"))
        .or_else(|| value.pointer("/thumbnail/thumbnails"))
        .or_else(|| value.get("thumbnails"))
        .and_then(|t| t.as_array())
}

/// YouTube Music cover art, not a letterboxed video frame.
///
/// YT returns a `thumbnails` array ascending by size, and the LAST entry is
/// usually a wide 16:9 `hq720` video still with black bars. Album art lives
/// in the `lh3.googleusercontent.com/…=w544-h544-l90-rj` square crops, so we
/// prefer the widest square crop and upgrade it to the original bytes. When
/// only `i.ytimg.com` stills exist we take the largest square-ish one
/// (`hqdefault`/`sddefault`) instead of the letterboxed `maxresdefault`.
pub(super) fn ytm_thumbnail(value: &serde_json::Value) -> String {
    let Some(list) = ytm_thumb_list(value) else {
        return String::new();
    };

    let url_of = |entry: &serde_json::Value| -> String {
        entry
            .get("url")
            .and_then(|u| u.as_str())
            .unwrap_or("")
            .trim()
            .to_string()
    };

    // Album art: square-ish, highest declared resolution.
    let mut best_square: Option<(u32, String)> = None;
    // Fallback: any shape, highest declared resolution.
    let mut best_any: Option<(u32, String)> = None;
    // Last resort: an entry with no declared size is still a usable URL, so
    // keep it rather than dropping the artwork entirely.
    let mut sizeless: Option<String> = None;
    for entry in list {
        let url = url_of(entry);
        if url.is_empty() {
            continue;
        }
        let (w, h) = ytm_thumb_size(entry);
        let longest = w.max(h);
        if longest == 0 {
            if sizeless.is_none() {
                sizeless = Some(url);
            }
            continue;
        }
        let is_square = w > 0 && h > 0 && (w as i64 - h as i64).abs() <= 2;
        if is_square && best_square.as_ref().is_none_or(|(size, _)| longest > *size) {
            best_square = Some((longest, url.clone()));
        }
        if best_any.as_ref().is_none_or(|(size, _)| longest > *size) {
            best_any = Some((longest, url.clone()));
        }
    }

    let chosen = match (best_square, best_any, sizeless) {
        (Some((_, url)), _, _) => url,
        (None, Some((_, url)), _) => url,
        (None, None, Some(url)) => url,
        (None, None, None) => return String::new(),
    };
    if has_size_suffix(&chosen) {
        upgrade_cover_url(&chosen)
    } else {
        chosen
    }
}

/// Wide banner thumbnail for artist pages: prefer the widest landscape image
/// and upgrade its Googleusercontent sizing suffix to high resolution.
pub(super) fn ytm_banner_thumbnail(value: &serde_json::Value) -> String {
    let Some(list) = ytm_thumb_list(value) else {
        return String::new();
    };
    let mut best_wide: Option<(u32, String)> = None;
    let mut best_any: Option<(u32, String)> = None;
    let mut sizeless: Option<String> = None;
    for entry in list {
        let url = entry
            .get("url")
            .and_then(|u| u.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if url.is_empty() {
            continue;
        }
        let (w, h) = ytm_thumb_size(entry);
        let longest = w.max(h);
        if longest == 0 {
            if sizeless.is_none() {
                sizeless = Some(url);
            }
            continue;
        }
        if w > h && best_wide.as_ref().is_none_or(|(size, _)| w > *size) {
            best_wide = Some((w, url.clone()));
        }
        if best_any.as_ref().is_none_or(|(size, _)| longest > *size) {
            best_any = Some((longest, url.clone()));
        }
    }
    let chosen = match (best_wide, best_any, sizeless) {
        (Some((_, url)), _, _) => url,
        (None, Some((_, url)), _) => url,
        (None, None, Some(url)) => url,
        (None, None, None) => return String::new(),
    };
    if has_size_suffix(&chosen) {
        upgrade_cover_url(&chosen)
    } else {
        chosen
    }
}

/// The 16:9 video still for the same item — the "clip" half of the pair.
///
/// This is the mirror image of `ytm_thumbnail`: it wants the *widest* entry and
/// skips square crops entirely, so the two functions can never return the same
/// bytes. Returns an empty string when the response carried no landscape still
/// (a pure audio result often has none), which the UI reads as "no clip for
/// this track" and leaves the cover button as the only option.
pub(super) fn ytm_clip_thumbnail(value: &serde_json::Value) -> String {
    let Some(list) = ytm_thumb_list(value) else {
        return String::new();
    };
    let mut best_wide: Option<(u32, String)> = None;
    for entry in list {
        let url = entry
            .get("url")
            .and_then(|u| u.as_str())
            .unwrap_or("")
            .trim();
        if url.is_empty() {
            continue;
        }
        let (w, h) = ytm_thumb_size(entry);
        if w == 0 || h == 0 || w <= h {
            continue; // square or portrait crop — that's cover art, not a clip
        }
        // Wide stills are letterboxed far more than they are cropped, so score
        // on width and require a genuinely landscape aspect ratio.
        if w * 100 < h * 130 {
            continue;
        }
        if best_wide.as_ref().is_none_or(|(width, _)| w > *width) {
            best_wide = Some((w, url.to_string()));
        }
    }
    match best_wide {
        Some((_, url)) if has_size_suffix(&url) => upgrade_cover_url(&url),
        Some((_, url)) => url,
        None => String::new(),
    }
}

pub(super) fn ytm_browse_item_from_row(
    row: &serde_json::Value,
    default_category: &str,
) -> Option<YtmBrowseItem> {
    let columns = row.get("flexColumns").and_then(|c| c.as_array())?;
    let col_text = |idx: usize| {
        columns
            .get(idx)
            .and_then(|col| col.get("musicResponsiveListItemFlexColumnRenderer"))
            .and_then(|col| col.get("text"))
            .map(ytm_text)
            .unwrap_or_default()
    };
    let title = col_text(0);
    if title.trim().is_empty() {
        return None;
    }
    let subtitle_texts = columns
        .get(1)
        .and_then(|col| col.get("musicResponsiveListItemFlexColumnRenderer"))
        .and_then(|col| col.get("text"))
        .map(|text| ytm_subtitle_texts(text))
        .unwrap_or_default();
    let artist = subtitle_texts.first().cloned().unwrap_or_default();
    let album = subtitle_texts.get(1).cloned().unwrap_or_default();
    let video_id = row
        .get("overlay")
        .and_then(|overlay| overlay.get("musicItemThumbnailOverlayRenderer"))
        .and_then(|overlay| overlay.get("content"))
        .and_then(|content| content.get("musicPlayButtonRenderer"))
        .and_then(ytm_watch_id)
        .or_else(|| row.get("navigationEndpoint").and_then(ytm_watch_id))
        .or_else(|| ytm_watch_id(row))?;
    let duration_secs = row
        .get("fixedColumns")
        .and_then(|c| c.as_array())
        .and_then(|c| c.first())
        .and_then(|c| c.get("musicResponsiveListItemFixedColumnRenderer"))
        .and_then(|c| c.get("text"))
        .map(ytm_text)
        .and_then(|t| parse_yt_length(&t))
        .unwrap_or(0.0) as u64;
    let thumbnail_url = ytm_thumbnail(row);
    let clip_url = ytm_clip_thumbnail(row);
    Some(YtmBrowseItem {
        video_id,
        title: title.trim().to_string(),
        artist: artist.trim().to_string(),
        album: album.trim().to_string(),
        thumbnail_url,
        clip_url,
        clip_video_id: String::new(),
        duration_secs,
        category: default_category.to_string(),
    })
}

pub(super) fn ytm_browse_item_from_tile(
    tile: &serde_json::Value,
    default_category: &str,
) -> Option<YtmBrowseItem> {
    let title = ytm_text(tile.get("title").unwrap_or(&serde_json::Value::Null));
    if title.trim().is_empty() {
        return None;
    }
    let subtitle_texts =
        ytm_subtitle_texts(tile.get("subtitle").unwrap_or(&serde_json::Value::Null));
    let artist = subtitle_texts.first().cloned().unwrap_or_default();
    let video_id = tile
        .get("navigationEndpoint")
        .and_then(ytm_watch_id)
        .or_else(|| {
            tile.get("overlay")
                .and_then(|overlay| overlay.get("musicItemThumbnailOverlayRenderer"))
                .and_then(|overlay| overlay.get("content"))
                .and_then(|content| content.get("musicPlayButtonRenderer"))
                .and_then(ytm_watch_id)
        })
        .or_else(|| ytm_watch_id(tile))?;
    let thumbnail_url = ytm_thumbnail(tile);
    let clip_url = ytm_clip_thumbnail(tile);
    Some(YtmBrowseItem {
        video_id,
        title: title.trim().to_string(),
        artist: artist.trim().to_string(),
        album: String::new(),
        thumbnail_url,
        clip_url,
        clip_video_id: String::new(),
        duration_secs: 0,
        category: default_category.to_string(),
    })
}

pub(super) fn ytm_browse_item_from_panel(
    renderer: &serde_json::Value,
    default_category: &str,
) -> Option<YtmBrowseItem> {
    let video_id = renderer.get("videoId").and_then(|v| v.as_str())?;
    if video_id.len() != 11
        || !video_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    let title = renderer.get("title").map(ytm_text).unwrap_or_default();
    if title.trim().is_empty() {
        return None;
    }
    let artist = renderer
        .get("longBylineText")
        .or_else(|| renderer.get("shortBylineText"))
        .map(ytm_text)
        .unwrap_or_default();
    let duration_secs = renderer
        .get("lengthText")
        .map(ytm_text)
        .and_then(|t| parse_yt_length(&t))
        .unwrap_or(0.0) as u64;
    let thumbnail_url = ytm_thumbnail(renderer);
    let clip_url = ytm_clip_thumbnail(renderer);
    Some(YtmBrowseItem {
        video_id: video_id.to_string(),
        title: title.trim().to_string(),
        artist: artist.trim().to_string(),
        album: String::new(),
        thumbnail_url,
        clip_url,
        clip_video_id: String::new(),
        duration_secs,
        category: default_category.to_string(),
    })
}

pub(super) fn parse_ytm_browse_response(
    json: &serde_json::Value,
    limit: usize,
) -> Vec<YtmBrowseItem> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let sections = json
        .pointer("/contents/twoColumnBrowseResultsRenderer/secondaryContents/sectionListRenderer/contents")
        .or_else(||json.pointer("/contents/twoColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents"))
        .or_else(||json.pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents"))
        .or_else(|| json.pointer("/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents"))
        .and_then(|c| c.as_array());

    if let Some(sections) = sections {
        for section in sections {
            let (shelf_items, category) =
                if let Some(carousel) = section.get("musicCarouselShelfRenderer") {
                    let cat = carousel
                        .pointer("/header/musicCarouselShelfBasicHeaderRenderer/title")
                        .map(ytm_text)
                        .unwrap_or_else(|| "Recommendations".to_string());
                    (carousel.get("contents").and_then(|c| c.as_array()), cat)
                } else if let Some(shelf) = section
                    .get("musicShelfRenderer")
                    .or_else(|| section.get("musicPlaylistShelfRenderer"))
                {
                    let cat = shelf
                        .get("title")
                        .map(ytm_text)
                        .unwrap_or_else(|| "Tracks".to_string());
                    (shelf.get("contents").and_then(|c| c.as_array()), cat)
                } else {
                    (None, "Recommendations".to_string())
                };

            if let Some(items) = shelf_items {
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
            }
        }
    }
    out
}

pub(super) fn parse_ytm_next_response(
    json: &serde_json::Value,
    limit: usize,
) -> Vec<YtmBrowseItem> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let items = json
        .pointer("/contents/singleColumnMusicWatchNextResultsRenderer/tabbedRenderer/watchNextTabbedResultsRenderer/tabs/0/tabRenderer/content/musicQueueRenderer/content/playlistPanelRenderer/contents")
        .and_then(|c| c.as_array());

    if let Some(items) = items {
        for item in items {
            if out.len() >= limit {
                break;
            }
            if let Some(panel) = item.get("playlistPanelVideoRenderer") {
                if let Some(song) = ytm_browse_item_from_panel(panel, "Recommended") {
                    if seen.insert(song.video_id.clone()) {
                        out.push(song);
                    }
                }
            }
        }
    }
    out
}
