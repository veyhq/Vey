use super::*;
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YtmBrowseItem {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Square album-art crop (preferred still for "cover" view).
    #[serde(default)]
    pub thumbnail_url: String,
    /// Wide 16:9 video still for the same videoId (preferred for "clip" view).
    /// Empty when InnerTube only offered square crops — the UI then falls back
    /// to `i.ytimg.com/vi/<id>/maxresdefault.jpg` for the videoId it already has.
    #[serde(default)]
    pub clip_url: String,
    /// Music video to show for the clip view, when paired during search.
    #[serde(default)]
    pub clip_video_id: String,
    pub duration_secs: u64,
    pub category: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YtmSong {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Square album-art crop (preferred still for "cover" view).
    pub thumbnail_url: String,
    /// Wide 16:9 video still (preferred for "clip" view). See `YtmBrowseItem`.
    pub clip_url: String,
    /// What the YT Music shelf this row came from actually was: `song` |
    /// `video` | `album` | `playlist` | `artist` | `top` | `other`.
    pub kind: String,
    /// Raw InnerTube `videoType` (e.g. `MUSIC_VIDEO_TYPE_ATV` for an audio-only
    /// track, `MUSIC_VIDEO_TYPE_OMV` for an official music video).
    pub video_type: String,
    /// True only when YouTube says there is a real video behind this id, or a
    /// music video was paired to it (see `pair_song_clips`). This is what the
    /// UI uses to decide whether the "clip" control is meaningful.
    pub has_video: bool,
    /// Music video to show for the clip view, when it differs from
    /// `video_id`. A song is played from its own audio id while the clip may
    /// come from the matching official video found in the same search.
    #[serde(default)]
    pub clip_video_id: String,
    pub duration_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YtmStream {
    pub url: String,
    pub mime_type: String,
    pub bitrate: u64,
    pub duration_secs: u64,
    pub title: String,
    pub artist: String,
}

/// One-shot completion channel for streaming upgrades. Cloning drops
/// the receiver (only the original owner can await completion), and it
/// is excluded from serialization (runtime-only state).
pub struct UpgradeRx(pub Option<tokio::sync::oneshot::Receiver<String>>);

impl Clone for UpgradeRx {
    fn clone(&self) -> Self {
        Self(None)
    }
}

impl std::fmt::Debug for UpgradeRx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "UpgradeRx(present={})", self.0.is_some())
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YtmCachedTrack {
    pub path: String,
    pub duration_secs: u64,
    pub format: String,
    pub title: String,
    pub artist: String,
    /// Streaming prefix file currently playable while the full track is
    /// still downloading in the background (native SABR path only).
    pub stream_path: Option<String>,
    /// Resolves with the full cache path once background extraction
    /// completes, so the player can swap to the complete file.
    #[serde(skip)]
    pub upgrade_rx: UpgradeRx,
}

#[derive(Clone)]
pub(super) struct YtmAudio {
    pub(super) url: String,
    pub(super) mime: String,
    pub(super) bitrate: u64,
    pub(super) duration_secs: u64,
    pub(super) title: String,
    pub(super) artist: String,
}

/// Full detail of one musicResponsiveListItemRenderer row (songs).
pub(super) fn ytm_row_song(renderer: &serde_json::Value, kind: &str) -> Option<YtmSong> {
    let columns = renderer
        .get("flexColumns")
        .and_then(|columns| columns.as_array())?;
    let column_text = |index: usize| {
        columns
            .get(index)
            .and_then(|column| column.get("musicResponsiveListItemFlexColumnRenderer"))
            .and_then(|column| column.get("text"))
            .map(ytm_text)
            .unwrap_or_default()
    };
    let title = column_text(0);
    if title.trim().is_empty() {
        return None;
    }
    let texts = columns
        .get(1)
        .and_then(|column| column.get("musicResponsiveListItemFlexColumnRenderer"))
        .and_then(|column| column.get("text"))
        .map(|text| ytm_subtitle_texts(text))
        .unwrap_or_default();
    let artist = texts.first().cloned().unwrap_or_default();
    let album = texts.get(1).cloned().unwrap_or_default();
    if !ytm_row_is_available(renderer) {
        return None;
    }
    let video_type = ytm_row_video_type(renderer);
    // A shelf we couldn't classify by heading may still be identifiable by the
    // shape of its navigation endpoint (album/playlist/artist browse ids).
    let kind = if kind == "other" {
        ytm_row_browse_id(renderer)
            .as_deref()
            .and_then(ytm_kind_from_browse_id)
            .unwrap_or(kind)
    } else {
        kind
    };
    let id = renderer
        .get("overlay")
        .and_then(|overlay| overlay.get("musicItemThumbnailOverlayRenderer"))
        .and_then(|overlay| overlay.get("content"))
        .and_then(|content| content.get("musicPlayButtonRenderer"))
        .and_then(|button| button.get("playNavigationEndpoint"))
        .and_then(ytm_watch_id)
        .or_else(|| {
            columns
                .first()
                .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs/0"))
                .and_then(ytm_watch_id)
        })
        .or_else(|| ytm_watch_id(renderer))
        .or_else(|| renderer.pointer("/doubleTapCommand").and_then(ytm_watch_id))
        .or_else(|| {
            renderer
                .pointer("/playlistItemData/videoId")
                .and_then(|v| v.as_str())
                .filter(|id| crate::services::video_id(id))
                .map(str::to_string)
        })?;
    let duration_secs = renderer
        .get("fixedColumns")
        .and_then(|columns| columns.as_array())
        .and_then(|columns| columns.first())
        .and_then(|column| column.get("musicResponsiveListItemFixedColumnRenderer"))
        .and_then(|column| column.get("text"))
        .map(ytm_text)
        .and_then(|text| parse_yt_length(&text))
        .unwrap_or(0.0) as u64;
    Some(YtmSong {
        video_id: id,
        title: title.trim().to_string(),
        artist: artist.trim().to_string(),
        album: album.trim().to_string(),
        thumbnail_url: ytm_thumbnail(renderer),
        clip_url: ytm_clip_thumbnail(renderer),
        kind: kind.to_string(),
        has_video: ytm_row_is_video(kind, &video_type),
        video_type,
        clip_video_id: String::new(),
        duration_secs,
    })
}

/// Full detail of one musicTwoRowItemRenderer tile (Videos / Albums shelves).
pub(super) fn ytm_tile_song(renderer: &serde_json::Value, kind: &str) -> Option<YtmSong> {
    let title = ytm_text(renderer.get("title").unwrap_or(&serde_json::Value::Null));
    if title.trim().is_empty() {
        return None;
    }
    let texts = ytm_subtitle_texts(renderer.get("subtitle").unwrap_or(&serde_json::Value::Null));
    let artist = texts.first().cloned().unwrap_or_default();
    let video_type = ytm_row_video_type(renderer);
    let id = ytm_watch_id(
        renderer
            .get("navigationEndpoint")
            .unwrap_or(&serde_json::Value::Null),
    )
    .or_else(|| {
        renderer
            .get("overlay")
            .and_then(|overlay| overlay.get("musicItemThumbnailOverlayRenderer"))
            .and_then(|overlay| overlay.get("content"))
            .and_then(|content| content.get("musicPlayButtonRenderer"))
            .and_then(|button| button.get("playNavigationEndpoint"))
            .and_then(ytm_watch_id)
    })
    .or_else(|| {
        renderer
            .pointer("/playlistItemData/videoId")
            .and_then(|v| v.as_str())
            .filter(|id| crate::services::video_id(id))
            .map(str::to_string)
    })?;
    Some(YtmSong {
        video_id: id,
        title: title.trim().to_string(),
        artist: artist.trim().to_string(),
        album: String::new(),
        thumbnail_url: ytm_thumbnail(renderer),
        clip_url: ytm_clip_thumbnail(renderer),
        kind: kind.to_string(),
        has_video: ytm_row_is_video(kind, &video_type),
        video_type,
        clip_video_id: String::new(),
        duration_secs: 0,
    })
}

/// True when InnerTube explicitly says this is an audio-only upload.
///
/// `MUSIC_VIDEO_TYPE_ATV` is "audio track video" — a still image with a song
/// over it, so there is no clip worth showing. `PODCAST_EPISODE` likewise.
///
/// Note the deliberate asymmetry: an *absent* `videoType` is NOT audio-only.
/// Song rows on the Songs shelf simply omit the field, and treating that as
/// "has a video" made every song claim a clip it did not have — which both lit
/// up the clip control unconditionally and stopped pairing from ever running.
pub(super) fn ytm_is_audio_only(video_type: &str) -> bool {
    matches!(
        video_type,
        "MUSIC_VIDEO_TYPE_ATV" | "MUSIC_VIDEO_TYPE_PODCAST_EPISODE"
    )
}

/// Whether a row is a real, playable video rather than an audio-only upload.
/// Only meaningful for rows already known to be videos; for songs use
/// `kind` (see `ytm_row_is_video`).
pub(super) fn ytm_is_real_video(video_type: &str) -> bool {
    !ytm_is_audio_only(video_type) && video_type != "MUSIC_VIDEO_TYPE_UGC"
}

/// Whether a row should be treated as a video for clip purposes.
///
/// A row from the Videos shelf is a video unless InnerTube says otherwise. A
/// song row is not — even when `videoType` is missing, because that field is
/// simply absent there. Songs earn a clip through `pair_song_clips`, never by
/// default.
pub(super) fn ytm_row_is_video(kind: &str, video_type: &str) -> bool {
    match kind {
        "video" => ytm_is_real_video(video_type),
        // The top-result card is a single videoId that may be either; trust an
        // explicit audio-only marker and otherwise let pairing decide.
        "top" => !ytm_is_audio_only(video_type),
        _ => false,
    }
}

/// `videoType` of a row, read from the play button's navigation endpoint.
pub(super) fn ytm_row_video_type(renderer: &serde_json::Value) -> String {
    renderer
        .pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoType")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string()
}

/// InnerTube greys out rows it cannot serve (region-locked, removed, or
/// unplayable in this region) via a display policy. The web UI shows those
/// greyed out; offering them as playable results just produces a dead row, so
/// we drop them.
pub(super) fn ytm_row_is_available(renderer: &serde_json::Value) -> bool {
    renderer
        .get("musicItemRendererDisplayPolicy")
        .and_then(|value| value.as_str())
        != Some("MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT")
}

/// Result type from a `browseId` prefix, which is language-independent.
///
/// This is the robust counterpart to matching a localized shelf title: the
/// prefixes are stable, so a row is still correctly identified when the shelf
/// heading is in a language we don't list.
pub(super) fn ytm_kind_from_browse_id(browse_id: &str) -> Option<&'static str> {
    const PREFIXES: &[(&str, &str)] = &[
        ("MPRE", "album"),
        ("MPLA", "artist"),
        ("MPSP", "podcast"),
        ("MPED", "episode"),
        ("VL", "playlist"),
        ("VM", "playlist"),
        ("RD", "playlist"),
        ("UC", "artist"),
    ];
    PREFIXES
        .iter()
        .find(|(prefix, _)| browse_id.starts_with(prefix))
        .map(|(_, kind)| *kind)
}

/// `browseId` carried by a row's navigation endpoint, if any.
pub(super) fn ytm_row_browse_id(renderer: &serde_json::Value) -> Option<String> {
    let endpoint = renderer
        .get("navigationEndpoint")
        .or_else(|| {
            renderer.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint")
        })?;
    endpoint
        .get("browseId")
        .and_then(|value| value.as_str())
        .map(str::to_string)
        .or_else(|| {
            endpoint
                .pointer("/browseEndpoint/browseId")
                .and_then(|value| value.as_str())
                .map(str::to_string)
        })
}

/// Map a localized YT Music shelf title to a stable result kind.
///
/// Shelf titles arrive translated ("Пісні", "Відео", "Альбоми", "Songs", …), so
/// matching on English alone silently mislabels every non-English search. We
/// recognise a handful of the most common localizations per kind and fall back
/// to `other`, which the UI treats as "cover only, clip unknown".
pub(super) fn ytm_shelf_kind(title: &str) -> &'static str {
    let lowered = title.trim().to_lowercase();
    if lowered.is_empty() {
        return "other";
    }
    const SONGS: &[&str] = &[
        "songs",
        "song",
        "пісні",
        "пісня",
        "песни",
        "песня",
        "lieder",
        "titres",
        "canciones",
        "canzoni",
        "songs",
        "música",
        "musica",
        "números",
        "musiques",
        "musique",
        "songs",
        "numere",
        "ut songs",
        "låtar",
        "sangtek",
        "şarkılar",
        "songs",
        "πλακοτάκια",
    ];
    const VIDEOS: &[&str] = &[
        "videos",
        "video",
        "відео",
        "видео",
        "vidéos",
        "videos",
        "clips",
        "клипи",
        "klipy",
        "videoclips",
        "vídeos",
        "musikvideos",
        "köp",
        "videolar",
        "klip",
        "klipów",
    ];
    const ALBUMS: &[&str] = &[
        "albums",
        "album",
        "альбоми",
        "альбом",
        "albüm",
        "albumy",
        "álbumes",
        "alben",
        "musique et",
        "альбомы",
    ];
    const PLAYLISTS: &[&str] = &[
        "playlists",
        "playlist",
        "плейлисти",
        "плейлист",
        "playlists",
        "співлисти",
        "listeler",
        "listy",
        "antologies",
        "mixes",
        "плейлисты",
    ];
    const ARTISTS: &[&str] = &[
        "artists",
        "artist",
        "виконавці",
        "исполнители",
        "artistas",
        "interpreten",
        "sanatçı",
        "артисты",
        "архісти",
        "künstler",
    ];
    for word in SONGS {
        if lowered.contains(word) {
            return "song";
        }
    }
    for word in VIDEOS {
        if lowered.contains(word) {
            return "video";
        }
    }
    for word in ALBUMS {
        if lowered.contains(word) {
            return "album";
        }
    }
    for word in PLAYLISTS {
        if lowered.contains(word) {
            return "playlist";
        }
    }
    for word in ARTISTS {
        if lowered.contains(word) {
            return "artist";
        }
    }
    "other"
}

/// Every playable entry for the UI: top card, card rows, song shelves,
/// video tiles, album/playlist tiles. No text filtering — the user picks.
///
/// Walks *every* tab of `tabbedSearchResultsRenderer`, not just index 0: the
/// unfiltered "All results" response the web player sends is what puts a top
/// result, a Songs shelf and a Videos shelf side by side, and each section's
/// localized title tells us which of the two artwork halves applies to it.
pub(super) fn parse_ytm_songs(json: &serde_json::Value, limit: usize) -> Vec<YtmSong> {
    // yt-rust owns normalized catalog metadata. The host decoder retains
    // renderer-specific availability, ordering, clip hints and layouts that
    // the library does not yet recognize (carousels and continuation pages).
    let mut songs = parse_ytm_songs_host(json, usize::MAX);
    if let Ok(page) = yt_rust::providers::youtube_music::parse_search(json) {
        for (track, kind) in page
            .songs
            .into_iter()
            .map(|track| (track, "song"))
            .chain(page.videos.into_iter().map(|track| (track, "video")))
        {
            let Some(id) = track.video_id else { continue };
            let artist = track
                .artists
                .into_iter()
                .map(|a| a.name)
                .collect::<Vec<_>>()
                .join(", ");
            let album = track.album.map(|a| a.title).unwrap_or_default();
            let duration = track
                .duration
                .as_deref()
                .and_then(parse_yt_length)
                .unwrap_or(0.) as u64;
            let thumbnail = track
                .thumbnails
                .into_iter()
                .max_by_key(|t| {
                    let width = t.width.unwrap_or(0);
                    let height = t.height.unwrap_or(0);
                    (width == height, u64::from(width) * u64::from(height))
                })
                .map(|t| upgrade_cover_url(&t.url))
                .unwrap_or_default();
            if let Some(song) = songs.iter_mut().find(|song| song.video_id == id) {
                if !track.title.trim().is_empty() {
                    song.title = track.title;
                }
                if !artist.is_empty() {
                    song.artist = artist;
                }
                if !album.is_empty() {
                    song.album = album;
                }
                if duration > 0 {
                    song.duration_secs = duration;
                }
                if song.thumbnail_url.is_empty() {
                    song.thumbnail_url = thumbnail;
                }
            } else if id.len() == 11
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                && !track.title.trim().is_empty()
            {
                songs.push(YtmSong {
                    video_id: id,
                    title: track.title,
                    artist,
                    album,
                    thumbnail_url: thumbnail,
                    clip_url: String::new(),
                    kind: kind.into(),
                    video_type: String::new(),
                    // Unknown video provenance is never enough to invent a clip.
                    has_video: false,
                    clip_video_id: String::new(),
                    duration_secs: duration,
                });
            }
        }
    }
    songs.truncate(limit);
    songs
}

pub(super) fn parse_ytm_songs_host(json: &serde_json::Value, limit: usize) -> Vec<YtmSong> {
    let mut out: Vec<YtmSong> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut push = |song: YtmSong| {
        if out.len() >= limit {
            return;
        }
        if seen.insert(song.video_id.clone()) {
            out.push(song);
        }
    };
    // Continuation pages carry the same rows outside any tab/section wrapper.
    if let Some(continuation) = json
        .pointer("/continuationContents/musicShelfContinuation")
        .or_else(|| json.pointer("/continuationContents/musicPlaylistShelfContinuation"))
    {
        let kind = ytm_shelf_kind(
            &continuation
                .pointer("/header/musicShelfHeaderBasicRenderer/title")
                .map(ytm_text)
                .unwrap_or_default(),
        );
        if let Some(items) = continuation
            .get("contents")
            .and_then(|contents| contents.as_array())
        {
            for item in items {
                if let Some(row) = item.get("musicResponsiveListItemRenderer") {
                    if let Some(song) = ytm_row_song(row, kind) {
                        push(song);
                    }
                } else if let Some(tile) = item.get("musicTwoRowItemRenderer") {
                    if let Some(song) = ytm_tile_song(tile, kind) {
                        push(song);
                    }
                }
            }
        }
    }
    let tabs = json
        .pointer("/contents/tabbedSearchResultsRenderer/tabs")
        .and_then(|tabs| tabs.as_array());
    let Some(tabs) = tabs else {
        return out;
    };
    for tab in tabs {
        let sections = tab
            .pointer("/tabRenderer/content/sectionListRenderer/contents")
            .and_then(|contents| contents.as_array());
        let Some(sections) = sections else {
            continue;
        };
        for section in sections {
            if let Some(card) = section.get("musicCardShelfRenderer") {
                let title = card.get("title").map(ytm_text).unwrap_or_default();
                let texts =
                    ytm_subtitle_texts(card.get("subtitle").unwrap_or(&serde_json::Value::Null));
                let artist = texts.first().cloned().unwrap_or_default();
                let album = texts.get(1).cloned().unwrap_or_default();
                // A top-result card has no shelf title, so classify it from its
                // own subtitle (YT puts "Song" / "Video" there) and default to
                // the card position's usual meaning.
                let kind = ytm_shelf_kind(
                    &card
                        .get("subtitle")
                        .map(|value| value.to_string())
                        .unwrap_or_default(),
                );
                let kind = if kind == "other" { "top" } else { kind };
                // The top-result card's play target lives on `onTap`, not on a
                // play-button overlay, so read it from both.
                let id = card
                    .get("title")
                    .and_then(|title| title.get("runs"))
                    .and_then(|runs| runs.as_array())
                    .and_then(|runs| runs.iter().filter_map(|run| ytm_watch_id(run)).next())
                    .or_else(|| {
                        ytm_watch_id(card.pointer("/onTap").unwrap_or(&serde_json::Value::Null))
                    })
                    .or_else(|| ytm_watch_id(card));
                let video_type = card
                    .pointer("/onTap/watchEndpoint/videoType")
                    .and_then(|value| value.as_str())
                    .unwrap_or("")
                    .to_string();
                if let Some(id) = id {
                    if !title.trim().is_empty() {
                        push(YtmSong {
                            video_id: id,
                            title: title.trim().to_string(),
                            artist: artist.trim().to_string(),
                            album: album.trim().to_string(),
                            thumbnail_url: ytm_thumbnail(card),
                            clip_url: ytm_clip_thumbnail(card),
                            kind: kind.to_string(),
                            has_video: ytm_row_is_video(kind, &video_type),
                            video_type,
                            clip_video_id: String::new(),
                            duration_secs: 0,
                        });
                    }
                }
                if let Some(contents) = card
                    .get("contents")
                    .and_then(|contents| contents.as_array())
                {
                    for item in contents {
                        if let Some(row) = item.get("musicResponsiveListItemRenderer") {
                            if let Some(song) = ytm_row_song(row, "song") {
                                push(song);
                            }
                        }
                    }
                }
            }
            if let Some(shelf) = section.get("musicShelfRenderer") {
                let kind = ytm_shelf_kind(&shelf.get("title").map(ytm_text).unwrap_or_default());
                let items = shelf
                    .get("contents")
                    .and_then(|contents| contents.as_array());
                let Some(items) = items else {
                    continue;
                };
                for item in items {
                    if let Some(row) = item.get("musicResponsiveListItemRenderer") {
                        if let Some(song) = ytm_row_song(row, kind) {
                            push(song);
                        }
                    } else if let Some(tile) = item.get("musicTwoRowItemRenderer") {
                        if let Some(song) = ytm_tile_song(tile, kind) {
                            push(song);
                        }
                    }
                }
            }
            // Carousels (Albums / Singles / Community playlists) hold two-row
            // tiles that the web player shows as a horizontal row.
            if let Some(carousel) = section.get("musicCarouselShelfRenderer") {
                let kind = ytm_shelf_kind(
                    &carousel
                        .get("header")
                        .map(ytm_header_text)
                        .unwrap_or_default(),
                );
                let items = carousel
                    .get("contents")
                    .and_then(|contents| contents.as_array());
                let Some(items) = items else {
                    continue;
                };
                for item in items {
                    let tile = item
                        .get("musicTwoRowItemRenderer")
                        .or_else(|| item.get("musicResponsiveListItemRenderer"));
                    let Some(tile) = tile else { continue };
                    let song = if tile.get("flexColumns").is_some() {
                        ytm_row_song(tile, kind)
                    } else {
                        ytm_tile_song(tile, kind)
                    };
                    if let Some(song) = song {
                        push(song);
                    }
                }
            }
        }
    }
    out
}

/// Title of a `musicCarouselShelfRenderer` header, across the shapes InnerTube
/// uses for it (`header` as a plain object or as a wrapper).
pub(super) fn ytm_header_text(value: &serde_json::Value) -> String {
    let direct = ytm_text(value);
    if !direct.trim().is_empty() {
        return direct;
    }
    ytm_text(
        value
            .pointer("/musicCarouselShelfBasicHeaderRenderer/title")
            .unwrap_or(&serde_json::Value::Null),
    )
}

/// Next continuation token in a search/browse response, if the page offered one.
pub(super) fn ytm_next_continuation(json: &serde_json::Value) -> Option<String> {
    let pointer = |path: &str| {
        json.pointer(path)
            .and_then(|value| value.as_str())
            .map(str::to_string)
            .filter(|token| !token.is_empty())
    };
    pointer("/continuationContents/musicShelfContinuation/nextContinuationData/continuation")
        .or_else(|| pointer("/continuationContents/musicShelfContinuation/nextContinuationData/continuationCommand"))
        .or_else(|| pointer("/continuationContents/musicPlaylistShelfContinuation/nextContinuationData/continuation"))
        .or_else(|| {
            json.pointer("/continuations/0/nextContinuationData/continuation")
                .and_then(|value| value.as_str())
                .map(str::to_string)
                .filter(|token| !token.is_empty())
        })
}

/// One InnerTube POST against music.youtube.com, exactly as the web client
/// issues it.
///
/// The web app calls `…/youtubei/v1/<endpoint>?prettyPrint=false` with **no**
/// `key=` - the request is authorized by the visitor id and the WEB_REMIX
/// client headers alone. We try that form first and only fall back to the
/// keyed URL if the keyless one is rejected, so a rotated public key can never
/// break search.
///
/// `continuation` is passed as a URL query parameter because that is where the
/// web client puts it; it is mirrored into the body as well since InnerTube has
/// accepted both shapes across client versions.
pub(super) async fn ytm_innertube_post(
    client: &reqwest::Client,
    endpoint: &str,
    body: &serde_json::Value,
    auth: &YtApiAuth,
    version: &str,
    continuation: Option<&str>,
) -> Option<serde_json::Value> {
    let base = format!("https://music.youtube.com/youtubei/v1/{endpoint}");
    // Keyless first (what the web player sends), keyed as a fallback.
    let urls = [
        match continuation {
            Some(token) => format!("{base}?prettyPrint=false&continuation={token}"),
            None => format!("{base}?prettyPrint=false"),
        },
        match continuation {
            Some(token) => {
                format!(
                    "{base}?key={}&prettyPrint=false&continuation={token}",
                    auth.api_key
                )
            }
            None => format!("{base}?key={}&prettyPrint=false", auth.api_key),
        },
    ];

    for (attempt, url) in urls.iter().enumerate() {
        let mut req = client
            .post(url)
            .header("User-Agent", YT_UA)
            .header("Content-Type", "application/json")
            .header("Origin", "https://music.youtube.com")
            .header("Referer", "https://music.youtube.com/")
            .header("x-youtube-client-name", "67")
            .header("x-youtube-client-version", version)
            .header("sec-ch-ua-full-version", YT_SEC_CH_UA_FULL);
        if let Some(data) = auth.visitor.as_deref() {
            req = req.header("X-Goog-Visitor-Id", data);
        }
        // Authenticated catalog calls (mirrors ytm_player_json): when a session
        // is loaded, attach SAPISIDHASH + Cookie so account-scoped browse/search
        // sees the signed-in identity. Anonymous behavior is unchanged otherwise.
        let session = yt_session_auth();
        if let Some(sapisid) = session.sapisid.as_deref() {
            req = req.header(
                "Authorization",
                format!(
                    "SAPISIDHASH {}",
                    sapisid_hash(sapisid, "https://music.youtube.com")
                ),
            );
            if let Some(cookie) = session.cookie.as_deref() {
                req = req.header("Cookie", cookie);
            }
        }
        match req.json(body).send().await {
            Ok(res) => {
                let status = res.status();
                if status.is_success() {
                    return res.json().await.ok();
                }
                eprintln!(
                    "[yt-inner] {endpoint} HTTP {status} (keyless={})",
                    attempt == 0
                );
            }
            Err(error) => {
                eprintln!("[yt-inner] {endpoint} transport error: {error}");
            }
        }
    }
    None
}

/// Current YT Music search filter params.
///
/// These rotate; the composition is `EgWKAQ` + a two-letter type code + a
/// trailing flags segment. Songs/video/albums are fetched separately because
/// that is exactly what the web "All results" page does - one request per
/// shelf - and it is what makes both cover-art songs and video clips appear.
pub(super) const SEARCH_PARAMS_SONGS: &str = "EgWKAQIIAWoMEA4QChADEAQQCRAF";
pub(super) const SEARCH_PARAMS_VIDEOS: &str = "EgWKAQIQAWoMEA4QChADEAQQCRAF";
pub(super) const SEARCH_PARAMS_ALBUMS: &str = "EgWKAQIYAWoMEA4QChADEAQQCRAF";
pub(super) const SEARCH_PARAMS_ARTISTS: &str = "EgWKAQIgAWoMEA4QChADEAQQCRAF";

pub(super) async fn ytm_search_pages_json(
    client: &reqwest::Client,
    query: &str,
) -> Vec<serde_json::Value> {
    /// How many continuation pages to chase when a query returns few rows.
    const MAX_CONTINUATIONS: usize = 2;
    let auth = youtube_auth(client).await;
    let version = YT_REMIX_VERSION;
    let mut pages = Vec::new();
    let mut tokens: Vec<String> = Vec::new();

    // Unfiltered ("All results", no `params` at all) first - it carries the
    // top-result card - then the Songs, Videos and Albums shelves.
    let filters: [Option<&str>; 4] = [
        None,
        Some(SEARCH_PARAMS_SONGS),
        Some(SEARCH_PARAMS_VIDEOS),
        Some(SEARCH_PARAMS_ALBUMS),
    ];
    for params in filters {
        let mut body = serde_json::json!({
            "context": innertube_context("WEB_REMIX", &version, auth.visitor.as_deref()),
            "query": query,
        });
        if let Some(filter) = params {
            body["params"] = serde_json::Value::String(filter.to_string());
        }
        let Some(json) = ytm_innertube_post(client, "search", &body, &auth, &version, None).await
        else {
            continue;
        };
        if let Some(token) = ytm_next_continuation(&json) {
            if !tokens.contains(&token) {
                tokens.push(token);
            }
        }
        pages.push(json);
    }

    // Follow continuations so a sparse page still fills the requested limit,
    // mirroring the web UI's infinite scroll.
    for _ in 0..MAX_CONTINUATIONS {
        let Some(token) = tokens.first().cloned() else {
            break;
        };
        tokens.remove(0);
        let body = serde_json::json!({
            "context": innertube_context("WEB_REMIX", &version, auth.visitor.as_deref()),
            "continuation": token,
        });
        let Some(json) =
            ytm_innertube_post(client, "search", &body, &auth, &version, Some(&token)).await
        else {
            continue;
        };
        if let Some(next) = ytm_next_continuation(&json) {
            if !tokens.contains(&next) {
                tokens.push(next);
            }
        }
        pages.push(json);
    }
    pages
}
