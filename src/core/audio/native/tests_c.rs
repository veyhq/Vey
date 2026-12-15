use super::*;
/// The targeted follow-up search accepts the official video and rejects
/// everything that would be a wrong clip.
#[test]
fn fallback_accepts_matching_video_only() {
    let song = clip_test_song("Audio000001", "Wonderwall", "song", false);
    // Exact official video.
    let good = clip_test_song(
        "Music000001",
        "Oasis - Wonderwall (Official Video)",
        "video",
        true,
    );
    assert!(ytm_clip_fallback_accept(&song, &good));
    // Lyric video still shares the bare title, so it is acceptable.
    let lyric = clip_test_song("Music000002", "Wonderwall (Lyrics)", "video", true);
    assert!(ytm_clip_fallback_accept(&song, &lyric));
    // A different song must never be attached.
    let other = clip_test_song(
        "Music000003",
        "Champagne Supernova (Official Video)",
        "video",
        true,
    );
    assert!(!ytm_clip_fallback_accept(&song, &other));
    // The song's own id is never a clip.
    let same_id = clip_test_song("Audio000001", "Wonderwall (Official Video)", "video", true);
    assert!(!ytm_clip_fallback_accept(&song, &same_id));
    // Non-video rows and unplayable rows are rejected.
    let album = clip_test_song("Music000004", "Wonderwall", "album", false);
    assert!(!ytm_clip_fallback_accept(&song, &album));
    let grey = clip_test_song("Music000005", "Wonderwall (Official Video)", "video", false);
    assert!(!ytm_clip_fallback_accept(&song, &grey));
    // Cyrillic titles match the same way.
    let ua_song = clip_test_song("Audio000002", "Що якщо", "song", false);
    let ua_video = clip_test_song(
        "Music000006",
        "Dо Sliz - Що якщо (Official Lyric Video)",
        "video",
        true,
    );
    assert!(ytm_clip_fallback_accept(&ua_song, &ua_video));
}

/// One-letter titles would match everything, so they never match.
#[test]
fn fallback_rejects_too_short_titles() {
    let song = clip_test_song("Audio000003", "Я", "song", false);
    let video = clip_test_song("Music000007", "Я (Official Video)", "video", true);
    assert!(!ytm_clip_fallback_accept(&song, &video));
}

/// Nothing to pair against means no clip, so the UI can hide the control.
#[test]
fn leaves_song_without_clip_when_no_video_matches() {
    let mut songs = vec![YtmSong {
        video_id: "Audio000002".to_string(),
        title: "Totally Different Song".to_string(),
        artist: "Nobody".to_string(),
        album: String::new(),
        thumbnail_url: "cover".to_string(),
        clip_url: String::new(),
        kind: "song".to_string(),
        video_type: "MUSIC_VIDEO_TYPE_ATV".to_string(),
        has_video: false,
        clip_video_id: String::new(),
        duration_secs: 100,
    }];
    let paired = pair_song_clips(&mut songs);
    assert_eq!(paired, 0);
    assert_eq!(songs[0].clip_video_id, "");
    assert!(!songs[0].has_video);
}

/// A song must never be paired with itself, even when the same id shows up
/// as a video row.
#[test]
fn never_pairs_a_song_with_itself() {
    let mut songs = vec![YtmSong {
        video_id: "Same0000001".to_string(),
        title: "Loop".to_string(),
        artist: "A".to_string(),
        album: String::new(),
        thumbnail_url: String::new(),
        clip_url: String::new(),
        kind: "song".to_string(),
        video_type: String::new(),
        // Pretend YouTube called it a video, but the only same-title
        // candidate is this very row.
        has_video: true,
        clip_video_id: String::new(),
        duration_secs: 0,
    }];
    let paired = pair_song_clips(&mut songs);
    assert_eq!(paired, 0);
    assert_eq!(songs[0].clip_video_id, "");
}

/// The Songs shelf omits `videoType` entirely. Treating a missing value as
/// "has a video" made every song claim a clip and stopped pairing from ever
/// running — so a song with no `videoType` must be treated as audio.
#[test]
fn song_rows_without_videotype_are_not_videos() {
    // A song row: no videoType, and it must not be treated as a video.
    assert!(!ytm_row_is_video("song", ""));
    assert!(!ytm_row_is_video("song", "MUSIC_VIDEO_TYPE_ATV"));
    assert!(!ytm_row_is_video("album", ""));
    // A Videos-shelf row is a video.
    assert!(ytm_row_is_video("video", ""));
    assert!(ytm_row_is_video("video", "MUSIC_VIDEO_TYPE_OMV"));
    // ...unless InnerTube explicitly says it is audio-only.
    assert!(!ytm_row_is_video("video", "MUSIC_VIDEO_TYPE_ATV"));
}

/// A song row from the real Songs shelf (no `videoType` on the play button)
/// must come out of the parser as audio, not as a video with a clip.
#[test]
fn parses_audio_song_row_as_having_no_video() {
    // test_search_row has no videoType, exactly like a real Songs row.
    let json = serde_json::json!({
        "contents": {
            "tabbedSearchResultsRenderer": {
                "tabs": [{
                    "tabRenderer": {
                        "content": {
                            "sectionListRenderer": {
                                "contents": [{
                                    "musicShelfRenderer": {
                                        "title": { "runs": [{ "text": "Пісні" }] },
                                        "contents": [test_search_row("SongOnly001", "Wonderwall")]
                                    }
                                }]
                            }
                        }
                    }
                }]
            }
        }
    });
    let items = parse_ytm_songs(&json, 10);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].kind, "song");
    assert!(!items[0].has_video, "song row must not claim a video");
    assert_eq!(items[0].video_type, "");
}

/// A browse continuation can nest whole carousels under
/// `sectionListContinuation` rather than rows directly. Missing that shape
/// silently dropped every continuation page.
#[test]
fn parses_rows_from_section_list_continuation() {
    let json = serde_json::json!({
        "continuationContents": {
            "sectionListContinuation": {
                "contents": [
                    {
                        "musicCarouselShelfRenderer": {
                            "header": {
                                "musicCarouselShelfBasicHeaderRenderer": {
                                    "title": { "runs": [{ "text": "Відкриті зараз" }] }
                                }
                            },
                            "contents": [{
                                "musicTwoRowItemRenderer": {
                                    "title": { "runs": [{ "text": "Пісня" }] },
                                    "subtitle": { "runs": [{ "text": "Виконавець" }] },
                                    "navigationEndpoint": {
                                        "watchEndpoint": { "videoId": "Cont0000001" }
                                    }
                                }
                            }]
                        }
                    }
                ]
            }
        }
    });
    let items = parse_ytm_browse_continuation(&json, 10);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].video_id, "Cont0000001");
    assert_eq!(items[0].title, "Пісня");
    assert_eq!(items[0].category, "Відкриті зараз");
}

/// `videoType` is what separates a real music video from an audio-only
/// upload, which is exactly the "does a clip exist" question.
#[test]
fn distinguishes_real_video_from_audio_only() {
    assert!(ytm_is_real_video("MUSIC_VIDEO_TYPE_OMV"));
    assert!(ytm_is_real_video("MUSIC_VIDEO_TYPE_UGC_BROWSED"));
    assert!(ytm_is_real_video(""));
    assert!(!ytm_is_real_video("MUSIC_VIDEO_TYPE_ATV"));
    assert!(!ytm_is_real_video("MUSIC_VIDEO_TYPE_PODCAST_EPISODE"));
}

/// browseId prefixes are stable across languages, so a row is still typed
/// correctly when the shelf heading is in a language we don't list.
#[test]
fn detects_kind_from_browse_id_prefix() {
    assert_eq!(ytm_kind_from_browse_id("MPREb_9nqEki4ZDpp"), Some("album"));
    assert_eq!(
        ytm_kind_from_browse_id("VLPLK1PkWQlWtnNfovRdG"),
        Some("playlist")
    );
    assert_eq!(
        ytm_kind_from_browse_id("UCmMUZbaYdNH0bEd1PAlAqsA"),
        Some("artist")
    );
    assert_eq!(ytm_kind_from_browse_id("MPLA1234"), Some("artist"));
    assert_eq!(ytm_kind_from_browse_id(""), None);
}

/// A row InnerTube greys out cannot be played here, so it must not be
/// offered as a result.
#[test]
fn drops_greyed_out_unplayable_rows() {
    let mut row = test_search_row("Grey0000001", "Unavailable");
    row["musicResponsiveListItemRenderer"]["musicItemRendererDisplayPolicy"] =
        serde_json::Value::String("MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT".to_string());
    let json = serde_json::json!({
        "contents": {
            "tabbedSearchResultsRenderer": {
                "tabs": [{
                    "tabRenderer": {
                        "content": {
                            "sectionListRenderer": {
                                "contents": [{
                                    "musicShelfRenderer": {
                                        "title": { "runs": [{ "text": "Пісні" }] },
                                        "contents": [row]
                                    }
                                }]
                            }
                        }
                    }
                }]
            }
        }
    });
    assert!(parse_ytm_songs(&json, 10).is_empty());
}

/// The videoType read off a real play button decides `has_video`, which is
/// what gates the clip control in the UI.
#[test]
fn marks_audio_only_songs_as_having_no_video() {
    let mut row = test_search_row("Audio000001", "Audio Only");
    row["musicResponsiveListItemRenderer"]["overlay"]["musicItemThumbnailOverlayRenderer"]
        ["content"]["musicPlayButtonRenderer"]["playNavigationEndpoint"]["watchEndpoint"]
        ["videoType"] = serde_json::Value::String("MUSIC_VIDEO_TYPE_ATV".to_string());
    let json = serde_json::json!({
        "contents": {
            "tabbedSearchResultsRenderer": {
                "tabs": [{
                    "tabRenderer": {
                        "content": {
                            "sectionListRenderer": {
                                "contents": [{
                                    "musicShelfRenderer": {
                                        "title": { "runs": [{ "text": "Пісні" }] },
                                        "contents": [row]
                                    }
                                }]
                            }
                        }
                    }
                }]
            }
        }
    });
    let items = parse_ytm_songs(&json, 10);
    assert_eq!(items.len(), 1);
    assert!(!items[0].has_video);
    assert_eq!(items[0].video_type, "MUSIC_VIDEO_TYPE_ATV");
}

/// `music/get_search_suggestions` takes `input` and returns only query
/// strings, with the typed prefix flagged so the UI can bold it.
#[test]
fn parses_search_suggestions_with_bold_prefix() {
    let json = serde_json::json!({
        "contents": [{
            "searchSuggestionsSectionRenderer": {
                "contents": [
                    {
                        "searchSuggestionRenderer": {
                            "navigationEndpoint": {
                                "searchEndpoint": { "query": "faded alan walker" }
                            },
                            "suggestion": {
                                "runs": [
                                    { "text": "fade", "bold": true },
                                    { "text": "d alan walker" }
                                ]
                            }
                        }
                    },
                    {
                        "historySuggestionRenderer": {
                            "navigationEndpoint": {
                                "searchEndpoint": { "query": "faded" }
                            },
                            "suggestion": { "runs": [{ "text": "faded" }] },
                            "serviceEndpoint": {
                                "feedbackEndpoint": { "feedbackToken": "TOKEN" }
                            }
                        }
                    }
                ]
            }
        }]
    });
    let items = parse_ytm_suggestions(&json, 10);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].text, "faded alan walker");
    assert!(!items[0].from_history);
    assert_eq!(items[0].runs.len(), 2);
    assert!(items[0].runs[0].bold);
    assert!(!items[0].runs[1].bold);
    assert!(items[1].from_history);
}

#[test]
fn suggestions_tolerate_empty_and_malformed_responses() {
    assert!(parse_ytm_suggestions(&serde_json::json!({}), 10).is_empty());
    assert!(parse_ytm_suggestions(&serde_json::json!({ "contents": [{}] }), 10).is_empty());
    // An entry with no query text is skipped rather than rendered blank.
    let blank = serde_json::json!({
        "contents": [{
            "searchSuggestionsSectionRenderer": {
                "contents": [{ "searchSuggestionRenderer": {} }]
            }
        }]
    });
    assert!(parse_ytm_suggestions(&blank, 10).is_empty());
}

#[test]
fn classifies_localized_shelf_titles() {
    assert_eq!(ytm_shelf_kind("Songs"), "song");
    assert_eq!(ytm_shelf_kind("Пісні"), "song");
    assert_eq!(ytm_shelf_kind("Відео"), "video");
    assert_eq!(ytm_shelf_kind("Videos"), "video");
    assert_eq!(ytm_shelf_kind("Альбоми"), "album");
    assert_eq!(ytm_shelf_kind("Плейлисти"), "playlist");
    assert_eq!(ytm_shelf_kind("Виконавці"), "artist");
    assert_eq!(ytm_shelf_kind(""), "other");
}

/// A minimal `musicResponsiveListItemRenderer` for search tests.

/// Search must walk every tab, not just index 0, and each row must be
/// labelled with the kind of shelf it came from.
#[test]
fn search_labels_rows_per_shelf_across_tabs() {
    let song_row = test_search_row("Song0000001", "Song One");
    let clip_row = test_search_row("Clip0000001", "Clip One");
    let json = serde_json::json!({
        "contents": {
            "tabbedSearchResultsRenderer": {
                "tabs": [
                    {
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [
                                        {
                                            "musicShelfRenderer": {
                                                "title": { "runs": [{ "text": "Пісні" }] },
                                                "contents": [song_row]
                                            }
                                        }
                                    ]
                                }
                            }
                        }
                    },
                    {
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [
                                        {
                                            "musicShelfRenderer": {
                                                "title": { "runs": [{ "text": "Відео" }] },
                                                "contents": [clip_row]
                                            }
                                        }
                                    ]
                                }
                            }
                        }
                    }
                ]
            }
        }
    });
    let items = parse_ytm_songs(&json, 10);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].title, "Song One");
    assert_eq!(items[0].kind, "song");
    assert_eq!(items[1].title, "Clip One");
    assert_eq!(items[1].kind, "video");
}

/// Continuation pages arrive outside any tab/section wrapper.
#[test]
fn search_parses_continuation_pages() {
    let row = test_search_row("Next0000001", "Page Two");
    let json = serde_json::json!({
        "continuationContents": {
            "musicShelfContinuation": {
                "header": {
                    "musicShelfHeaderBasicRenderer": {
                        "title": { "runs": [{ "text": "Пісні" }] }
                    }
                },
                "contents": [row],
                "nextContinuationData": { "continuation": "TOKEN_2" }
            }
        }
    });
    let items = parse_ytm_songs(&json, 10);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Page Two");
    assert_eq!(items[0].kind, "song");
    assert_eq!(ytm_next_continuation(&json).as_deref(), Some("TOKEN_2"));
}

#[test]
fn prefers_progressive_mp4_for_the_clip_preview() {
    let json = serde_json::json!({
        "streamingData": {
            "formats": [
                { "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 128000, "url": "https://ex/aud" },
                { "mimeType": "video/mp4; codecs=\"avc1\"", "bitrate": 500000, "url": "https://ex/small" },
                { "mimeType": "video/mp4; codecs=\"avc1\"", "bitrate": 900000, "url": "https://ex/big" }
            ],
            "adaptiveFormats": [
                { "mimeType": "video/mp4; codecs=\"avc1\"", "bitrate": 4000000, "url": "https://ex/adaptive" }
            ]
        }
    });
    let (url, mime, has_audio) = pick_best_video(&json).expect("video stream");
    assert_eq!(url, "https://ex/big");
    assert_eq!(mime, "video/mp4");
    // Progressive (muxed) pick: carries sound, so clip-audio mode is possible.
    assert!(has_audio);
}

/// With no muxed format, a video-only MP4 still plays muted in a `<video>`.
#[test]
fn falls_back_to_adaptive_video_only_stream() {
    let json = serde_json::json!({
        "streamingData": {
            "adaptiveFormats": [
                { "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 128000, "url": "https://ex/aud" },
                { "mimeType": "video/webm; codecs=\"vp9\"", "bitrate": 3000000, "url": "https://ex/webm" },
                { "mimeType": "video/mp4; codecs=\"avc1\"", "bitrate": 2500000, "url": "https://ex/adaptive" }
            ]
        }
    });
    let (url, _, has_audio) = pick_best_video(&json).expect("video stream");
    assert_eq!(url, "https://ex/adaptive");
    // Adaptive video-only pick: no sound, so the song audio must stay.
    assert!(!has_audio);
}

#[test]
fn no_video_stream_for_audio_only_player_response() {
    let json = serde_json::json!({
        "streamingData": {
            "adaptiveFormats": [
                { "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 128000, "url": "https://ex/aud" }
            ]
        }
    });
    assert!(pick_best_video(&json).is_none());
}

// ── Live InnerTube probes ────────────────────────────────────────────
// These hit the real API, so they are `#[ignore]`d: the normal suite stays
// hermetic and fast. Run them explicitly to check real-world behaviour:
//
//     cargo test --lib -- --ignored --nocapture
//
// They assert only loose invariants and print the real payload, because
// YouTube's shapes rotate and a strict assertion here would be noise.

/// Does search actually find a music video for a song, and does the clip
/// pairing wire it up? This is the check that matters for the clip feature.
#[tokio::test]
#[ignore = "live network test"]
async fn live_search_finds_and_pairs_clips() {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .expect("client");
    for query in ["oasis wonderwall", "daft punk around the world", "Що якщо"] {
        let pages = ytm_search_pages_json(&client, query).await;
        println!("\n=== {query:?}: {} pages ===", pages.len());
        let mut all: Vec<YtmSong> = Vec::new();
        for page in &pages {
            all.extend(parse_ytm_songs(page, 15));
        }
        let mut seen = std::collections::HashSet::new();
        all.retain(|song| seen.insert(song.video_id.clone()));
        println!("gathered {} unique rows", all.len());
        for song in &all {
            println!(
                "  kind={:<8} video={:<6} has_video={:<5} clip={:<12} title={:?}",
                song.kind,
                song.video_id,
                song.has_video,
                if song.clip_video_id.is_empty() {
                    "-"
                } else {
                    &song.clip_video_id
                },
                song.title
            );
        }
        let mut all = all;
        let paired = pair_song_clips(&mut all);
        println!("paired_clips={paired}");
        for song in &all {
            if !song.clip_video_id.is_empty() {
                println!(
                    "  PAIRED {:?} -> {} ({})",
                    song.title, song.clip_video_id, song.kind
                );
            }
        }
        // A well-known track must at least return results.
        assert!(!all.is_empty(), "no results for {query:?}");
    }
}

/// Sanity-check the typeahead endpoint end to end.
#[tokio::test]
#[ignore = "live network test"]
async fn live_search_suggestions() {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .expect("client");
    for input in ["fade", "oasis won", "щастя"] {
        let auth = youtube_auth(&client).await;
        let body = serde_json::json!({
            "context": innertube_context("WEB_REMIX", YT_REMIX_VERSION, auth.visitor.as_deref()),
            "input": input,
        });
        let json = ytm_innertube_post(
            &client,
            "music/get_search_suggestions",
            &body,
            &auth,
            YT_REMIX_VERSION,
            None,
        )
        .await;
        match json {
            Some(json) => {
                let items = parse_ytm_suggestions(&json, 10);
                println!("{input:?} -> {} suggestions", items.len());
                for item in &items {
                    println!("    {:?} (history={})", item.text, item.from_history);
                }
            }
            None => println!("{input:?} -> NO RESPONSE"),
        }
    }
}

/// `browse` currently reports zero items for home/charts in the dev log.
/// Dump the real response shape so the parser can be pointed at it.
#[tokio::test]
#[ignore = "live network test"]
async fn live_browse_shape() {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .expect("client");
    let auth = youtube_auth(&client).await;
    for id in ["FEmusic_home", "FEmusic_charts"] {
        let body = serde_json::json!({
            "context": innertube_context("WEB_REMIX", YT_REMIX_VERSION, auth.visitor.as_deref()),
            "browseId": id,
        });
        let json =
            ytm_innertube_post(&client, "browse", &body, &auth, YT_REMIX_VERSION, None).await;
        let Some(json) = json else {
            println!("{id}: NO RESPONSE");
            continue;
        };
        println!("\n=== {id} ===");
        println!(
            "top-level keys: {:?}",
            json.as_object()
                .map(|map| map.keys().cloned().collect::<Vec<_>>())
        );
        if let Some(contents) = json.get("contents").and_then(|c| c.as_object()) {
            println!("contents keys: {:?}", contents.keys().collect::<Vec<_>>());
            for (key, value) in contents {
                if let Some(map) = value.as_object() {
                    println!(
                        "  contents.{key} keys: {:?}",
                        map.keys().collect::<Vec<_>>()
                    );
                }
            }
        }
        if let Some(error) = json.pointer("/error/message") {
            println!("error: {error}");
        }
        // Precisely which renderer holds each section, and how many items
        // each candidate path yields.
        let sections = json
            .pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
            .and_then(|c| c.as_array());
        match sections {
            None => println!("sections: NONE"),
            Some(sections) => {
                println!("sections: {}", sections.len());
                for (n, section) in sections.iter().enumerate() {
                    let keys: Vec<&str> = section
                        .as_object()
                        .map(|map| map.keys().map(String::as_str).collect())
                        .unwrap_or_default();
                    println!("  section[{n}] keys={keys:?}");
                    if let Some(carousel) = section.get("musicCarouselShelfRenderer") {
                        let items = carousel.get("contents").and_then(|c| c.as_array());
                        println!("    carousel items={}", items.map(|i| i.len()).unwrap_or(0));
                        for item in items.unwrap_or(&Vec::new()).iter().take(2) {
                            let item_keys: Vec<&str> = item
                                .as_object()
                                .map(|map| map.keys().map(String::as_str).collect())
                                .unwrap_or_default();
                            println!("      item keys={item_keys:?}");
                            if let Some(tile) = item.get("musicTwoRowItemRenderer") {
                                let title =
                                    ytm_text(tile.get("title").unwrap_or(&serde_json::Value::Null));
                                let id = ytm_watch_id(
                                    tile.get("navigationEndpoint")
                                        .unwrap_or(&serde_json::Value::Null),
                                );
                                println!(
                                    "        tile title={title:?} id={id:?} => {:?}",
                                    ytm_browse_item_from_tile(tile, "x").map(|i| i.title)
                                );
                            }
                        }
                    }
                    if let Some(shelf) = section.get("musicShelfRenderer") {
                        println!(
                            "    shelf items={}",
                            shelf
                                .get("contents")
                                .and_then(|c| c.as_array())
                                .map(|i| i.len())
                                .unwrap_or(0)
                        );
                    }
                    // Inspect the real rows in a carousel: these are the
                    // chart entries currently being dropped.
                    if let Some(items) = section
                        .get("musicCarouselShelfRenderer")
                        .and_then(|c| c.get("contents"))
                        .and_then(|c| c.as_array())
                    {
                        let mut parsed = 0usize;
                        let mut by_reason: std::collections::BTreeMap<&str, usize> =
                            Default::default();
                        for item in items {
                            let Some(row) = item.get("musicResponsiveListItemRenderer") else {
                                *by_reason.entry("not-a-row").or_default() += 1;
                                continue;
                            };
                            if ytm_browse_item_from_row(row, "x").is_some() {
                                parsed += 1;
                            } else if row.get("flexColumns").is_none() {
                                *by_reason.entry("no-flexColumns").or_default() += 1;
                            } else if ytm_watch_id(row).is_some() {
                                *by_reason.entry("no-id-from-row").or_default() += 1;
                            } else if row
                                .get("navigationEndpoint")
                                .and_then(|e| e.get("browseEndpoint"))
                                .is_some()
                            {
                                *by_reason.entry("browse-only(artist/album)").or_default() += 1;
                            } else {
                                *by_reason.entry("other").or_default() += 1;
                            }
                        }
                        println!(
                            "    carousel rows={} parsed={} reasons={by_reason:?}",
                            items.len(),
                            parsed
                        );
                    }
                }
            }
        }
        let items = parse_ytm_browse_response(&json, 30);
        println!("parsed items={}", items.len());
        for item in items.iter().take(5) {
            println!("  {:?} - {:?}", item.artist, item.title);
        }
    }
}

/// The real `ytm_browse` command, including the continuation fallback that
/// `FEmusic_charts` needs.
#[tokio::test]
#[ignore = "live network test"]
async fn live_browse_command_yields_items() {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .expect("client");
    let auth = youtube_auth(&client).await;
    for id in ["FEmusic_home", "FEmusic_charts"] {
        let body = serde_json::json!({
            "context": innertube_context("WEB_REMIX", YT_REMIX_VERSION, auth.visitor.as_deref()),
            "browseId": id,
        });
        let json =
            ytm_innertube_post(&client, "browse", &body, &auth, YT_REMIX_VERSION, None).await;
        let Some(json) = json else {
            println!("{id}: NO RESPONSE");
            continue;
        };
        // Where do the tokens live, and what comes back?
        let tokens: Vec<String> = json
            .pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/continuations")
            .and_then(|c| c.as_array())
            .map(|list| {
                list.iter()
                    .filter_map(|c| {
                        c.pointer("/nextContinuationData/continuation")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let extra: Vec<String> = json
            .pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
            .and_then(|c| c.as_array())
            .map(|sections| {
                sections
                    .iter()
                    .filter_map(|s| {
                        s.pointer("/musicShelfRenderer/continuations/0/nextContinuationData/continuation")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                    })
                    .collect()
            })
            .unwrap_or_default();
        println!("{id}: tokens={} shelf_tokens={}", tokens.len(), extra.len());
        for token in tokens.iter().chain(extra.iter()).take(2) {
            let cbody = serde_json::json!({
                "context": innertube_context("WEB_REMIX", YT_REMIX_VERSION, auth.visitor.as_deref()),
                "continuation": token,
            });
            let page = ytm_innertube_post(
                &client,
                "browse",
                &cbody,
                &auth,
                YT_REMIX_VERSION,
                Some(token),
            )
            .await;
            let Some(page) = page else {
                println!("  continuation: NO RESPONSE");
                continue;
            };
            let keys: Vec<&str> = page
                .as_object()
                .map(|m| m.keys().map(String::as_str).collect())
                .unwrap_or_default();
            println!("  continuation top keys={keys:?}");
            if let Some(cc) = page.get("continuationContents").and_then(|c| c.as_object()) {
                let names: Vec<&str> = cc.keys().map(String::as_str).collect();
                println!("    continuationContents={names:?}");
                for (name, value) in cc {
                    let n = value
                        .get("contents")
                        .and_then(|c| c.as_array())
                        .map(|c| c.len())
                        .unwrap_or(0);
                    let first: Vec<&str> = value
                        .get("contents")
                        .and_then(|c| c.as_array())
                        .and_then(|c| c.first())
                        .and_then(|c| c.as_object())
                        .map(|m| m.keys().map(String::as_str).collect())
                        .unwrap_or_default();
                    println!("      {name}: contents={n} first_keys={first:?}");
                }
            }
            let parsed = parse_ytm_browse_continuation(&page, 30);
            println!("    parsed={} ", parsed.len());
        }
        match ytm_browse(Some(id.to_string()), Some(30)).await {
            Ok(items) => println!("{id}: command returned {} items", items.len()),
            Err(error) => println!("{id}: error {error}"),
        }
    }
}

/// Does the clip preview have a real video stream to play?
#[tokio::test]
#[ignore = "live network test"]
async fn live_video_stream_for_clip() {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .expect("client");
    // Wonderwall's official video vs. an audio-only upload.
    for id in ["Xq3soeUcMBc", "vU05Eksc_iM"] {
        match ytm_video_stream(&client, id).await {
            Ok(Some((url, mime, has_audio))) => println!(
                "{id}: {mime} audio={has_audio} {}",
                &url[..url.len().min(80)]
            ),
            Ok(None) => println!("{id}: no video stream"),
            Err(error) => println!("{id}: error {error}"),
        }
    }
}

/// The per-track command the player calls when the now-playing song has no
/// clip: one targeted search, first acceptable hit.
#[tokio::test]
#[ignore = "live network test"]
async fn live_find_clip_for_single_track() {
    for (title, artist) in [
        ("Wonderwall", "Oasis"),
        ("Що якщо", "Do Sliz"),
        ("Around the World", "Daft Punk"),
        ("", "Nobody"),
    ] {
        match ytm_find_clip(title.to_string(), artist.to_string()).await {
            Ok(Some(clip)) => println!(
                "{title:?} / {artist:?} -> {} {}",
                clip.video_id, clip.still_url
            ),
            Ok(None) => println!("{title:?} / {artist:?} -> none"),
            Err(error) => println!("{title:?} / {artist:?} -> error {error}"),
        }
    }
}

#[tokio::test]
#[ignore = "live SABR clip fallback; run manually"]
async fn live_video_url_falls_back_to_sabr_mp4() {
    // Wonderwall only resolves through WEB_REMIX's ciphered URLs, which
    // reject plain GETs; ytm_video_url must fall back to a locally
    // downloaded SABR MP4 that ffmpeg can decode.
    let video = ytm_video_url("6hzrDeceEKc".to_string())
        .await
        .expect("video resolve should not error")
        .expect("SABR fallback should yield a clip source");
    assert_eq!(video.mime_type, "video/mp4");
    assert!(!video.has_audio);
    let path = std::path::Path::new(&video.url);
    assert!(
        path.is_file(),
        "fallback source should be a local file: {}",
        video.url
    );
    // Streaming resolve returns after the first chunks; the background
    // download finishes the file and writes the `.done` size marker.
    let done_path = std::path::PathBuf::from(format!("{}.done", video.url));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !done_path.is_file() {
        assert!(
            std::time::Instant::now() < deadline,
            "streamed clip never completed"
        );
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    assert!(std::fs::metadata(path).unwrap().len() > 1024 * 1024);
    assert_eq!(
        std::fs::metadata(path).unwrap().len(),
        std::fs::read_to_string(&done_path)
            .unwrap()
            .trim()
            .parse::<u64>()
            .unwrap()
    );
    let decoded = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-nostdin",
            "-ss",
            "5",
            "-i",
            path.to_str().unwrap(),
            "-an",
            "-frames:v",
            "1",
            "-f",
            "null",
            "-",
        ])
        .output()
        .expect("ffmpeg available");
    assert!(
        decoded.status.success(),
        "ffmpeg decode of SABR clip failed: {}",
        String::from_utf8_lossy(&decoded.stderr)
    );
    // Second resolve reuses the cached file.
    let again = ytm_video_url("6hzrDeceEKc".to_string())
        .await
        .expect("second resolve should not error")
        .expect("cached clip should resolve");
    assert_eq!(again.url, video.url);
    // Manual quality cap resolves to its own quality-keyed cache file.
    let manual = ytm_video_url_q("6hzrDeceEKc".to_string(), Some(240))
        .await
        .expect("manual resolve should not error")
        .expect("manual 240p clip should resolve");
    assert!(
        manual.url.ends_with("-240.mp4"),
        "manual cap should use the 240 cache file: {}",
        manual.url
    );
    let manual_done = std::path::PathBuf::from(format!("{}.done", manual.url));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !manual_done.is_file() {
        assert!(
            std::time::Instant::now() < deadline,
            "manual-quality clip never completed"
        );
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
}
