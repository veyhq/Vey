use super::*;
#[test]
fn parses_ytm_songs_with_details() {
    let json = serde_json::from_str::<serde_json::Value>(
        r#"{"contents":{"tabbedSearchResultsRenderer":{"tabs":[{"tabRenderer":{"content":{"sectionListRenderer":{"contents":[{"musicShelfRenderer":{"contents":[{"musicResponsiveListItemRenderer":{"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Europapa"}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Joost"},{"text":" • "},{"text":"Europapa"}]}}}],"fixedColumns":[{"musicResponsiveListItemFixedColumnRenderer":{"text":{"runs":[{"text":"2:40"}]}}}],"overlay":{"musicItemThumbnailOverlayRenderer":{"content":{"musicPlayButtonRenderer":{"playNavigationEndpoint":{"watchEndpoint":{"videoId":"4KrgAjLt95A"}}}}}}}},{"musicTwoRowItemRenderer":{"title":{"runs":[{"text":"Europapa"}]},"subtitle":{"runs":[{"text":"Joost"}]},"navigationEndpoint":{"watchEndpoint":{"videoId":"T3EgX7A3ThE"}}}}]}}]}}}}]}}}"#,
    )
    .expect("fixture");
    let songs = parse_ytm_songs(&json, 8);
    assert_eq!(songs.len(), 2);
    assert_eq!(songs[0].video_id, "4KrgAjLt95A");
    assert_eq!(songs[0].title, "Europapa");
    assert_eq!(songs[0].artist, "Joost");
    assert_eq!(songs[0].album, "Europapa");
    assert_eq!(songs[0].duration_secs, 160);
    assert_eq!(songs[1].video_id, "T3EgX7A3ThE");
    assert_eq!(songs[1].duration_secs, 0);
}

#[test]
fn parses_ytm_card_and_shelf() {
    let json = serde_json::json!({
        "contents": {
            "tabbedSearchResultsRenderer": {
                "tabs": [{
                    "tabRenderer": {
                        "content": {
                            "sectionListRenderer": {
                                "contents": [
                                    {
                                        "musicCardShelfRenderer": {
                                            "title": {
                                                "runs": [{
                                                    "text": "Europapa",
                                                    "navigationEndpoint": {
                                                        "watchEndpoint": { "videoId": "4KrgAjLt95A" }
                                                    }
                                                }]
                                            },
                                            "subtitle": {
                                                "runs": [{ "text": "Song" }, { "text": " • " }, { "text": "Joost" }]
                                            }
                                        }
                                    },
                                    {
                                        "musicShelfRenderer": {
                                            "contents": [
                                                {
                                                    "musicResponsiveListItemRenderer": {
                                                        "flexColumns": [
                                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Europapa" }] } } },
                                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Joost" }, { "text": " • " }, { "text": "Europapa" }] } } }
                                                        ],
                                                        "fixedColumns": [
                                                            { "musicResponsiveListItemFixedColumnRenderer": { "text": { "runs": [{ "text": "2:40" }] } } }
                                                        ],
                                                        "overlay": {
                                                            "musicItemThumbnailOverlayRenderer": {
                                                                "content": {
                                                                    "musicPlayButtonRenderer": {
                                                                        "playNavigationEndpoint": {
                                                                            "watchEndpoint": { "videoId": "T3EgX7A3ThE" }
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                },
                                                {
                                                    "musicResponsiveListItemRenderer": {
                                                        "flexColumns": [
                                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Europapa (Sped Up)" }] } } },
                                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Joost" }] } } }
                                                        ],
                                                        "overlay": {
                                                            "musicItemThumbnailOverlayRenderer": {
                                                                "content": {
                                                                    "musicPlayButtonRenderer": {
                                                                        "playNavigationEndpoint": {
                                                                            "watchEndpoint": { "videoId": "Sp3dUp00000" }
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            ]
                                        }
                                    },
                                    { "badItem": { "nope": true } }
                                ]
                            }
                        }
                    }
                }]
            }
        }
    });
    let cands = parse_ytm_results(&json, "Europapa", "Joost");
    // Card (no duration) first, then shelf rows in order; junk skipped.
    assert_eq!(
        cands,
        vec![
            ("4KrgAjLt95A".to_string(), None),
            ("T3EgX7A3ThE".to_string(), Some(160.0)),
            ("Sp3dUp00000".to_string(), None),
        ]
    );
    // Duration-aware ranking prefers the 2:40 upload for a 160s track.
    assert_eq!(
        rank_ids(&cands, Some(160.0), 5),
        vec![
            "T3EgX7A3ThE".to_string(),
            "4KrgAjLt95A".to_string(),
            "Sp3dUp00000".to_string()
        ]
    );
}

#[test]
fn parses_ytm_video_tiles_and_card_contents() {
    let json = serde_json::from_str::<serde_json::Value>(
        r#"{"contents":{"tabbedSearchResultsRenderer":{"tabs":[{"tabRenderer":{"content":{"sectionListRenderer":{"contents":[{"musicCardShelfRenderer":{"title":{"runs":[{"text":"Europapa"}]},"subtitle":{"runs":[{"text":"Song"},{"text":" • "},{"text":"Joost"}]},"contents":[{"musicResponsiveListItemRenderer":{"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Europapa (Sped Up)"}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Joost"}]}}}],"overlay":{"musicItemThumbnailOverlayRenderer":{"content":{"musicPlayButtonRenderer":{"playNavigationEndpoint":{"watchEndpoint":{"videoId":"Sp3dUp00000"}}}}}}}}]}},{"musicShelfRenderer":{"contents":[{"musicTwoRowItemRenderer":{"title":{"runs":[{"text":"Europapa"}]},"subtitle":{"runs":[{"text":"Joost"},{"text":" • "},{"text":"1M views"}]},"navigationEndpoint":{"watchEndpoint":{"videoId":"T3EgX7A3ThE"}}}},{"musicTwoRowItemRenderer":{"title":{"runs":[{"text":"Unrelated"}]},"subtitle":{"runs":[{"text":"Someone"}]},"navigationEndpoint":{"watchEndpoint":{"videoId":"NopeNope000"}}}},{"musicTwoRowItemRenderer":{"title":{"runs":[{"text":"Europapa"}]},"subtitle":{"runs":[{"text":"Joost"}]}}}]}}]}}}}]}}}"#,
    )
    .expect("fixture");
    let cands = parse_ytm_results(&json, "Europapa", "Joost");
    // Card has no usable watch id here; card contents + video tile match.
    // The id-less tile and the unrelated tile are skipped.
    assert_eq!(
        cands,
        vec![
            ("Sp3dUp00000".to_string(), None),
            ("T3EgX7A3ThE".to_string(), None),
        ]
    );
}

#[test]
fn prefers_decodable_audio_containers() {
    assert!(
        audio_container_rank("audio/mp4; codecs=\"mp4a.40.2\"")
            < audio_container_rank("audio/webm; codecs=opus")
    );
    assert!(audio_container_rank("audio/mpeg") < audio_container_rank("audio/webm; codecs=opus"));
}

#[test]
fn audio_pick_prefers_higher_bitrate_within_container() {
    let current = YtmAudio {
        url: "https://example.com/low".to_string(),
        mime: "audio/mp4".to_string(),
        bitrate: 48000,
        duration_secs: 200,
        title: "T".to_string(),
        artist: "A".to_string(),
    };
    assert!(is_better_audio_pick(
        "audio/mp4; codecs=\"mp4a.40.2\"",
        128000,
        &current
    ));
    assert!(!is_better_audio_pick(
        "audio/mp4; codecs=\"mp4a.40.2\"",
        48000,
        &current
    ));
    // Container rank still dominates: higher-bitrate Opus loses to mp4,
    // because Symphonia cannot decode Opus (see `is_better_audio_pick`).
    assert!(!is_better_audio_pick(
        "audio/webm; codecs=\"opus\"",
        160000,
        &current
    ));
}

#[test]
fn pick_best_audio_prefers_decodable_container() {
    // Android-style response: opus at higher bitrate, mp4a lower.
    // The pick must stay mp4 for decode reliability.
    let json = player_json(serde_json::json!({
        "adaptiveFormats": [
            { "mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 143465, "url": "https://example.com/opus" },
            { "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 128000, "url": "https://example.com/mp4" },
            { "mimeType": "video/mp4", "bitrate": 999999, "url": "https://example.com/video" },
        ],
    }));
    let (best, total, plain) = pick_best_audio(&json);
    let best = best.expect("audio pick");
    assert_eq!(best.mime, "audio/mp4");
    assert_eq!(best.bitrate, 128000);
    assert_eq!(best.duration_secs, 226);
    assert_eq!(best.title, "Training Season");
    assert_eq!(best.artist, "Dua Lipa");
    assert_eq!((total, plain), (3, 2));
}

#[test]
fn pick_best_audio_ignores_cipher_only_responses() {
    // WEB_REMIX-style cipher-only response: nothing playable natively,
    // so the client fallback must keep going instead of stopping here.
    let json = player_json(serde_json::json!({
        "adaptiveFormats": [
            { "mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 160000, "signatureCipher": "s=abc&url=https://example.com/x" },
        ],
    }));
    let (best, total, plain) = pick_best_audio(&json);
    assert!(best.is_none());
    assert_eq!((total, plain), (1, 0));
}

#[test]
fn pick_best_audio_tolerates_missing_streaming_data() {
    let json = serde_json::json!({ "playabilityStatus": { "status": "OK" } });
    let (best, total, plain) = pick_best_audio(&json);
    assert!(best.is_none());
    assert_eq!((total, plain), (0, 0));
}

#[test]
fn parses_content_range_total() {
    assert_eq!(
        parse_content_range_total("bytes 0-65535/1234567"),
        Some(1234567)
    );
    assert_eq!(parse_content_range_total("bytes 0-100/100"), Some(100));
    assert_eq!(parse_content_range_total("bytes */999"), None);
    assert_eq!(parse_content_range_total("garbage"), None);
}

#[test]
fn only_refreshes_expired_audio_urls() {
    assert!(should_refresh_audio_url("audio HTTP 403 Forbidden"));
    // 416 = preview-limited URL: ranges past the preview are unsatisfiable,
    // so the advertised URL must be re-resolved, not retried as-is.
    assert!(should_refresh_audio_url("audio HTTP 416"));
    assert!(should_refresh_audio_url("audio HTTP 401"));
    assert!(should_refresh_audio_url(
        "audio range-not-satisfiable on first chunk"
    ));
    assert!(!should_refresh_audio_url("audio download too small"));
    assert!(!should_refresh_audio_url(
        "audio download exceeds size limit"
    ));
}

#[test]
fn sapisid_hash_matches_known_vector() {
    // sha1("1700000000 SAPISIDTEST https://music.youtube.com") pinned; the
    // timestamp prefix is wall-clock, so verify the digest half by
    // recomputing with the same ts the function embedded.
    use sha1::{Digest, Sha1};
    let stamped = sapisid_hash("SAPISIDTEST", "https://music.youtube.com");
    let (ts, digest) = stamped.split_once('_').expect("ts_digest stamped");
    let expect = format!(
        "{:x}",
        Sha1::digest(format!("{ts} SAPISIDTEST https://music.youtube.com").as_bytes())
    );
    assert_eq!(digest, expect);
    assert!(ts.parse::<u64>().is_ok_and(|value| value > 0));
}

#[test]
fn audio_magic_accepts_real_containers_only() {
    let mut m4a = vec![0u8, 0, 0, 0x18];
    m4a.extend_from_slice(b"ftypdash");
    assert!(audio_magic_ok(&m4a, "audio/mp4"));
    assert!(!audio_magic_ok(b"<html>403 Forbidden</html>", "audio/mp4"));
    let webm = [0x1A, 0x45, 0xDF, 0xA3, 0, 0, 0, 0];
    assert!(audio_magic_ok(&webm, "audio/webm; codecs=\"opus\""));
    assert!(!audio_magic_ok(&webm, "audio/mp4"));
    assert!(audio_magic_ok(b"ID3\x04\x00\x00", "audio/mpeg"));
    assert!(audio_magic_ok(b"OggS\x00", "audio/ogg"));
    assert!(!audio_magic_ok(b"", "audio/mp4"));
}

#[test]
fn preview_cap_detection_keys_on_high_range_403() {
    assert!(is_preview_capped_error(
        "audio HTTP 403 Forbidden (bytes 1048576-1572863)"
    ));
    assert!(is_preview_capped_error(
        "audio HTTP 403 Forbidden (bytes 2097152-2621439)"
    ));
    assert!(!is_preview_capped_error(
        "audio HTTP 403 Forbidden (bytes 0-524287)"
    ));
    assert!(!is_preview_capped_error("audio HTTP 403 Forbidden"));
    assert!(!is_preview_capped_error("audio HTTP 416 (bytes 1048576-)"));
}

#[test]
fn rank_candidates_dedups_and_orders_best_first() {
    let mk = |url: &str, mime: &str, bitrate: u64| YtmAudio {
        url: url.to_string(),
        mime: mime.to_string(),
        bitrate,
        duration_secs: 200,
        title: "T".into(),
        artist: "A".into(),
    };
    let ranked = rank_audio_candidates(vec![
        mk("https://x/opus", "audio/webm", 160_000),
        mk("https://x/mp4lo", "audio/mp4", 50_000),
        mk("https://x/mp4hi", "audio/mp4", 130_000),
        mk("https://x/mp4hi", "audio/mp4", 130_000), // duplicate URL
        mk("", "audio/mp4", 999_000),                // empty URL dropped
    ]);
    let urls: Vec<&str> = ranked.iter().map(|a| a.url.as_str()).collect();
    assert_eq!(
        urls,
        ["https://x/mp4hi", "https://x/mp4lo", "https://x/opus"]
    );
}

#[test]
fn netscape_cookies_extract_sapisid_and_youtube_pairs() {
    let text = "# Netscape HTTP Cookie File\n\
        .youtube.com\tTRUE\t/\tTRUE\t1899999999\tSAPISID\tabc123\n\
        .google.com\tTRUE\t/\tTRUE\t1899999999\tSID\tsidval\n\
        .example.com\tTRUE\t/\tFALSE\t1899999999\tother\tnope\n\
        malformed line\n";
    let auth = parse_netscape_cookies(text);
    assert_eq!(auth.sapisid.as_deref(), Some("abc123"));
    let cookie = auth.cookie.expect("youtube cookie header");
    assert!(cookie.contains("SAPISID=abc123"));
    assert!(cookie.contains("SID=sidval"));
    assert!(!cookie.contains("other=nope"));
}

#[test]
fn probed_session_persists_as_netscape_and_reparses() {
    let auth = YtSessionAuth {
        sapisid: Some("persisted-sap".to_string()),
        cookie: Some("SAPISID=persisted-sap; SID=persisted-sid".to_string()),
    };
    let text = session_to_netscape(&auth);
    let reparsed = parse_netscape_cookies(&text);
    assert_eq!(reparsed.sapisid.as_deref(), Some("persisted-sap"));
    assert!(reparsed
        .cookie
        .expect("cookie header")
        .contains("SID=persisted-sid"));
}

#[test]
fn cached_audio_index_requires_matching_complete_file() {
    let dir = temp_directory("audio-cache-index");
    let id = "abcdefghijk";
    let path = dir.join(format!("{id}.m4a"));
    fs::write(&path, vec![7; 4096]).unwrap();
    let track = YtmCachedTrack {
        path: path.to_string_lossy().into_owned(),
        duration_secs: 123,
        format: "m4a".into(),
        title: "Title".into(),
        artist: "Artist".into(),
        stream_path: None,
        upgrade_rx: UpgradeRx(None),
    };
    assert!(cached_audio_from_index(&dir, id).is_none());
    write_audio_cache_index(&dir, id, &track, 4096);
    let cached = cached_audio_from_index(&dir, id).expect("valid local cache");
    assert_eq!(cached.path, track.path);
    assert_eq!(cached.duration_secs, 123);
    assert_eq!(cached.title, "Title");
    assert_eq!(cached.artist, "Artist");

    fs::write(&path, vec![7; 2048]).unwrap();
    assert!(cached_audio_from_index(&dir, id).is_none());
    fs::write(&path, vec![7; 4096]).unwrap();
    fs::write(dir.join(format!("{id}.meta.json")), b"{").unwrap();
    assert!(cached_audio_from_index(&dir, id).is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cached_audio_index_rejects_wrong_id_and_unsafe_format() {
    let dir = temp_directory("audio-cache-index-invalid");
    let id = "abcdefghijk";
    let mut index = AudioCacheIndex {
        video_id: "wrong_id___".into(),
        format: "m4a".into(),
        byte_len: 4096,
        duration_secs: 1,
        title: String::new(),
        artist: String::new(),
    };
    fs::write(dir.join(format!("{id}.m4a")), vec![7; 4096]).unwrap();
    let index_path = dir.join(format!("{id}.meta.json"));
    fs::write(&index_path, serde_json::to_vec(&index).unwrap()).unwrap();
    assert!(cached_audio_from_index(&dir, id).is_none());
    index.video_id = id.into();
    index.format = "../m4a".into();
    fs::write(&index_path, serde_json::to_vec(&index).unwrap()).unwrap();
    assert!(cached_audio_from_index(&dir, id).is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn audio_cache_publication_replaces_incomplete_file_and_cleans_failure() {
    let dir = temp_directory("audio-cache-publication");
    let path = dir.join("abcdefghijk.m4a");
    fs::write(&path, b"incomplete").unwrap();
    let complete = vec![7; 4096];
    publish_cached_audio(&path, &complete).expect("replace incomplete cache");
    assert_eq!(fs::read(&path).unwrap(), complete);

    let blocked = dir.join("blocked.m4a");
    fs::create_dir(&blocked).unwrap();
    assert!(publish_cached_audio(&blocked, b"new file").is_err());
    assert!(blocked.is_dir());
    assert_eq!(fs::read(&path).unwrap(), complete);
    assert!(fs::read_dir(&dir).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".part")
    }));
    fs::remove_dir_all(dir).unwrap();
}

/// Fake googlevideo endpoint: 403 without a bounded Range, 206 slices
/// otherwise. Records every Range header it sees.

#[test]
fn downloads_audio_in_ranged_chunks() {
    // 1.5MB forces 3 requests at 512KB chunks; the server 403s anything
    // without a bounded Range, like the real googlevideo endpoints.
    // Ranges after the probe fly in one parallel wave, so compare the
    // sorted set — arrival order is not deterministic.
    let content: Vec<u8> = (0..1_500_000u32).map(|i| (i % 251) as u8).collect();
    let (url, seen, handle) = spawn_range_server(content.clone(), None, 3);
    let downloaded = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(download_audio_bytes(&test_client(), &url))
        .expect("chunked download");
    handle.join().expect("server thread");
    assert_eq!(downloaded, content);
    let mut ranges = seen.lock().expect("seen").clone();
    ranges.sort();
    assert_eq!(
        ranges,
        vec![
            "bytes=0-524287".to_string(),
            "bytes=1048576-1499999".to_string(),
            "bytes=524288-1048575".to_string(),
        ]
    );
}

#[test]
fn audio_chunk_placement_rejects_overlap_and_unplanned_ranges() {
    let mut output = vec![0; 12];
    let ranges = [(4, 7), (8, 11)];
    let mut received = vec![false; ranges.len()];
    store_audio_chunk(&mut output, &ranges, &mut received, 8, &[2; 4]).unwrap();
    assert!(store_audio_chunk(&mut output, &ranges, &mut received, 8, &[2; 4]).is_err());
    assert!(store_audio_chunk(&mut output, &ranges, &mut received, 5, &[3; 4]).is_err());
    assert!(store_audio_chunk(&mut output, &ranges, &mut received, 4, &[1; 3]).is_err());
    assert_eq!(received, [false, true]);
    store_audio_chunk(&mut output, &ranges, &mut received, 4, &[1; 4]).unwrap();
    assert_eq!(output, [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2]);
    assert!(received.into_iter().all(|complete| complete));
}

#[test]
fn audio_ranges_replenish_before_a_slow_request_finishes() {
    use std::io::{Read, Write};
    use std::sync::{atomic::AtomicBool, Condvar};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/audio", listener.local_addr().unwrap());
    let content = Arc::new(vec![42u8; AUDIO_CHUNK_BYTES as usize * 6 + 37]);
    let server_content = Arc::clone(&content);
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let server_gate = Arc::clone(&gate);
    let overlapped = Arc::new(AtomicBool::new(false));
    let server_overlapped = Arc::clone(&overlapped);
    let server = std::thread::spawn(move || {
        let mut workers = Vec::new();
        for stream in listener.incoming().take(7) {
            let mut stream = stream.unwrap();
            let content = Arc::clone(&server_content);
            let gate = Arc::clone(&server_gate);
            let overlapped = Arc::clone(&server_overlapped);
            workers.push(std::thread::spawn(move || {
                let mut request = Vec::new();
                let mut buffer = [0u8; 4096];
                while !request.windows(4).any(|part| part == b"\r\n\r\n") {
                    let count = stream.read(&mut buffer).unwrap();
                    assert!(count > 0);
                    request.extend_from_slice(&buffer[..count]);
                }
                let head = String::from_utf8_lossy(&request);
                let range = head.lines().find_map(|line| {
                    line.strip_prefix("range:")
                        .or_else(|| line.strip_prefix("Range:"))
                }).unwrap().trim();
                let (start, end) = range.strip_prefix("bytes=").unwrap().split_once('-').unwrap();
                let start: usize = start.parse().unwrap();
                let end: usize = end.parse().unwrap();
                if start == AUDIO_CHUNK_BYTES as usize {
                    let (ready, signal) = &*gate;
                    let (ready, _) = signal.wait_timeout_while(
                        ready.lock().unwrap(), Duration::from_secs(5), |ready| !*ready,
                    ).unwrap();
                    overlapped.store(*ready, std::sync::atomic::Ordering::SeqCst);
                } else if start == AUDIO_CHUNK_BYTES as usize * 5 {
                    let (ready, signal) = &*gate;
                    *ready.lock().unwrap() = true;
                    signal.notify_all();
                }
                let end = end.min(content.len() - 1);
                let bytes = &content[start..=end];
                let response = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    content.len(), bytes.len()
                );
                stream.write_all(response.as_bytes()).unwrap();
                stream.write_all(bytes).unwrap();
            }));
        }
        for worker in workers {
            worker.join().unwrap();
        }
    });
    let downloaded = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(download_audio_bytes(&test_client(), &url))
        .unwrap();
    server.join().unwrap();
    assert_eq!(downloaded, *content);
    assert!(overlapped.load(std::sync::atomic::Ordering::SeqCst));
}

#[test]
fn audio_download_rejects_forbidden() {
    let (url, seen, handle) = spawn_range_server(Vec::new(), Some(403), 1);
    let error = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(download_audio_bytes(&test_client(), &url))
        .expect_err("403 must fail");
    handle.join().expect("server thread");
    assert!(error.contains("403"), "unexpected error: {error}");
    assert_eq!(seen.lock().expect("seen").len(), 1);
}

#[test]
fn parses_browse_response_items() {
    let json = serde_json::json!({
        "contents": {
            "singleColumnBrowseResultsRenderer": {
                "tabs": [{
                    "tabRenderer": {
                        "content": {
                            "sectionListRenderer": {
                                "contents": [
                                    {
                                        "musicCarouselShelfRenderer": {
                                            "header": {
                                                "musicCarouselShelfBasicHeaderRenderer": {
                                                    "title": { "runs": [{ "text": "Trending Songs" }] }
                                                }
                                            },
                                            "contents": [
                                                {
                                                    "musicResponsiveListItemRenderer": {
                                                        "flexColumns": [
                                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Song A" }] } } },
                                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Artist A" }, { "text": " • " }, { "text": "Album A" }] } } }
                                                        ],
                                                        "fixedColumns": [
                                                            { "musicResponsiveListItemFixedColumnRenderer": { "text": { "runs": [{ "text": "3:30" }] } } }
                                                        ],
                                                        "thumbnail": {
                                                            "musicThumbnailRenderer": {
                                                                "thumbnail": {
                                                                    "thumbnails": [{ "url": "https://example.com/thumb.jpg" }]
                                                                }
                                                            }
                                                        },
                                                        "overlay": {
                                                            "musicItemThumbnailOverlayRenderer": {
                                                                "content": {
                                                                    "musicPlayButtonRenderer": {
                                                                        "playNavigationEndpoint": {
                                                                            "watchEndpoint": { "videoId": "AbCdEfGhIjK" }
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            ]
                                        }
                                    }
                                ]
                            }
                        }
                    }
                }]
            }
        }
    });
    let items = parse_ytm_browse_response(&json, 10);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].video_id, "AbCdEfGhIjK");
    assert_eq!(items[0].title, "Song A");
    assert_eq!(items[0].artist, "Artist A");
    assert_eq!(items[0].album, "Album A");
    assert_eq!(items[0].duration_secs, 210);
    assert_eq!(items[0].thumbnail_url, "https://example.com/thumb.jpg");
    assert_eq!(items[0].category, "Trending Songs");
}

#[test]
fn parses_next_radio_recommendations() {
    let json = serde_json::json!({
        "contents": {
            "singleColumnMusicWatchNextResultsRenderer": {
                "tabbedRenderer": {
                    "watchNextTabbedResultsRenderer": {
                        "tabs": [{
                            "tabRenderer": {
                                "content": {
                                    "musicQueueRenderer": {
                                        "content": {
                                            "playlistPanelRenderer": {
                                                "contents": [
                                                    {
                                                        "playlistPanelVideoRenderer": {
                                                            "videoId": "XyZ12345678",
                                                            "title": { "runs": [{ "text": "Radio Song 1" }] },
                                                            "longBylineText": { "runs": [{ "text": "Radio Artist 1" }] },
                                                            "lengthText": { "runs": [{ "text": "2:50" }] },
                                                            "thumbnail": {
                                                                "thumbnails": [{ "url": "https://example.com/radio.jpg" }]
                                                            }
                                                        }
                                                    }
                                                ]
                                            }
                                        }
                                    }
                                }
                            }
                        }]
                    }
                }
            }
        }
    });
    let items = parse_ytm_next_response(&json, 10);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].video_id, "XyZ12345678");
    assert_eq!(items[0].title, "Radio Song 1");
    assert_eq!(items[0].artist, "Radio Artist 1");
    assert_eq!(items[0].duration_secs, 170);
    assert_eq!(items[0].thumbnail_url, "https://example.com/radio.jpg");
}

/// A real YT Music row: square album-art crops *and* a landscape video
/// still in the same `thumbnails` array. The two resolvers must hand back
/// different bytes — that pairing is the whole point of the feature.
#[test]
fn splits_cover_and_clip_from_one_thumbnail_list() {
    let json = serde_json::json!({
        "thumbnail": {
            "musicThumbnailRenderer": {
                "thumbnail": {
                    "thumbnails": [
                        { "url": "https://lh3.googleusercontent.com/a=w120-h120", "width": 120, "height": 120 },
                        { "url": "https://lh3.googleusercontent.com/a=w544-h544-l90-rj", "width": 544, "height": 544 },
                        { "url": "https://i.ytimg.com/vi/x/hq720.jpg", "width": 480, "height": 360 },
                        { "url": "https://i.ytimg.com/vi/x/maxresdefault.jpg", "width": 1280, "height": 720 }
                    ]
                }
            }
        }
    });
    let cover = ytm_thumbnail(&json);
    assert_eq!(cover, "https://lh3.googleusercontent.com/a=s0");
    let clip = ytm_clip_thumbnail(&json);
    assert_eq!(clip, "https://i.ytimg.com/vi/x/maxresdefault.jpg");
    assert_ne!(cover, clip);
}

/// A pure-audio result carries only square crops: the clip half is empty
/// so the UI knows to keep offering the cover instead of a black frame.
#[test]
fn clip_is_empty_when_only_square_crops_exist() {
    let json = serde_json::json!({
        "thumbnail": {
            "musicThumbnailRenderer": {
                "thumbnail": {
                    "thumbnails": [
                        { "url": "https://lh3.googleusercontent.com/a=w544-h544-l90-rj", "width": 544, "height": 544 }
                    ]
                }
            }
        }
    });
    assert_eq!(
        ytm_thumbnail(&json),
        "https://lh3.googleusercontent.com/a=s0"
    );
    assert_eq!(ytm_clip_thumbnail(&json), "");
}

/// Stripping a sizing suffix must still *request the original*. Returning
/// the bare host-relative URL would silently downgrade every cover to
/// googleusercontent's default size instead.
#[test]
fn upgrades_any_sizing_suffix_to_original_bytes() {
    assert_eq!(
        upgrade_cover_url("https://lh3.googleusercontent.com/a=w544-h544-l90-rj"),
        "https://lh3.googleusercontent.com/a=s0"
    );
    assert_eq!(
        upgrade_cover_url("https://lh3.googleusercontent.com/a=s0"),
        "https://lh3.googleusercontent.com/a=s0"
    );
    assert_eq!(
        upgrade_cover_url("https://lh3.googleusercontent.com/a"),
        "https://lh3.googleusercontent.com/a=s0"
    );
    // Non-Google hosts must pass through untouched.
    assert_eq!(
        upgrade_cover_url("https://i.ytimg.com/vi/x/maxresdefault.jpg"),
        "https://i.ytimg.com/vi/x/maxresdefault.jpg"
    );
}

/// The Songs and Videos shelves spell the same track differently, so
/// matching has to fold case, punctuation and the usual video decorations.
#[test]
fn normalizes_titles_for_clip_pairing() {
    assert_eq!(ytm_match_key("Що Якщо"), "що якщо");
    assert_eq!(ytm_match_key("Hello, World!"), "hello world");
    // Punctuation is dropped without leaving a gap, so "Don't" and "Dont"
    // land on the same key.
    assert_eq!(ytm_match_key("Don't Stop"), "dont stop");
    assert_eq!(ytm_match_key("  spaced   out  "), "spaced out");
}

#[test]
fn strips_video_decorations_from_titles() {
    assert_eq!(ytm_base_title("Wonderwall (Official Video)"), "wonderwall");
    assert_eq!(
        ytm_base_title("Wonderwall - Official Music Video [HD]"),
        "wonderwall"
    );
    assert_eq!(ytm_base_title("Що якщо (Official Video)"), "що якщо");
    assert_eq!(ytm_base_title("Wonderwall (Remastered)"), "wonderwall");
    // Must not eat a word that merely contains a noise word.
    assert_eq!(ytm_base_title("Videography"), "videography");
    assert_eq!(ytm_base_title("Auditorium"), "auditorium");
    // No decoration at all.
    assert_eq!(ytm_base_title("Wonderwall"), "wonderwall");
}

/// The core behaviour: an audio-only song gets the matching official video
/// from the Videos shelf, and its clip still is re-pointed at that video.
#[test]
fn pairs_audio_only_song_with_matching_music_video() {
    let mut songs = vec![
        YtmSong {
            video_id: "Audio000001".to_string(),
            title: "Wonderwall".to_string(),
            artist: "Oasis".to_string(),
            album: "Morning Glory".to_string(),
            thumbnail_url: "cover".to_string(),
            clip_url: String::new(),
            kind: "song".to_string(),
            video_type: "MUSIC_VIDEO_TYPE_ATV".to_string(),
            has_video: false,
            clip_video_id: String::new(),
            duration_secs: 259,
        },
        YtmSong {
            video_id: "Music000001".to_string(),
            title: "Wonderwall (Official Video)".to_string(),
            artist: "Oasis".to_string(),
            album: String::new(),
            thumbnail_url: "v".to_string(),
            clip_url: String::new(),
            kind: "video".to_string(),
            video_type: "MUSIC_VIDEO_TYPE_OMV".to_string(),
            has_video: true,
            clip_video_id: String::new(),
            duration_secs: 0,
        },
    ];
    let paired = pair_song_clips(&mut songs);
    assert_eq!(paired, 1);
    assert_eq!(songs[0].clip_video_id, "Music000001");
    assert!(songs[0].has_video);
    assert_eq!(
        songs[0].clip_url,
        "https://i.ytimg.com/vi/Music000001/maxresdefault.jpg"
    );
    // A song that is already a video is never re-pointed.
    assert_eq!(songs[1].clip_video_id, "");
}

#[tokio::test]
#[ignore = "live native streaming extraction; run manually"]
async fn native_streaming_yields_playable_prefix_then_upgrade() {
    let started = std::time::Instant::now();
    let mut track = ytm_cache_stream("kJQP7kiw5Fk".to_string())
        .await
        .expect("stream resolve")
        .expect("track");
    let playable = track
        .stream_path
        .clone()
        .unwrap_or_else(|| track.path.clone());
    let md = std::fs::metadata(&playable).expect("playable file exists");
    eprintln!(
        "streaming start: {} bytes via {} (stream={}) in {:?}",
        md.len(),
        playable,
        track.stream_path.is_some(),
        started.elapsed()
    );
    assert!(md.len() > 32_000);
    // The handed-out prefix must actually decode (not just exist): this
    // is the file the player starts from while the rest downloads.
    let (_source, prefix_secs) = decode_track(&playable).expect("prefix decodes");
    eprintln!("prefix decodes to {prefix_secs:.1}s of audio");
    assert!(prefix_secs > 1.0);
    if let Some(rx) = track.upgrade_rx.0.take() {
        let full = tokio::time::timeout(std::time::Duration::from_secs(600), rx)
            .await
            .expect("upgrade timeout")
            .expect("upgrade channel");
        let fmd = std::fs::metadata(&full).expect("full file exists");
        eprintln!("upgraded to {} bytes in {:?}", fmd.len(), started.elapsed());
        assert!(fmd.len() > md.len());
    }
}

#[tokio::test]
#[ignore = "live background prefetch warming; run manually"]
async fn prefetch_warms_track_for_instant_play() {
    // Start from a cold cache for this id.
    let dir = std::env::temp_dir().join("vey-yt");
    for name in [
        "kJQP7kiw5Fk.meta.json",
        "kJQP7kiw5Fk.ogg",
        "kJQP7kiw5Fk.stream.ogg",
    ] {
        let _ = std::fs::remove_file(dir.join(name));
    }
    let started = std::time::Instant::now();
    ytm_prefetch_track("kJQP7kiw5Fk".to_string()).await;
    eprintln!("prefetch warm in {:?}", started.elapsed());
    assert!(
        cached_audio_from_index(&dir, "kJQP7kiw5Fk").is_some(),
        "prefetch must publish the full cache file"
    );
    let play_started = std::time::Instant::now();
    let track = ytm_cache_stream("kJQP7kiw5Fk".to_string())
        .await
        .expect("stream resolve")
        .expect("track");
    eprintln!(
        "warmed play in {:?} via {} (stream={})",
        play_started.elapsed(),
        track.path,
        track.stream_path.is_some()
    );
    assert!(track.stream_path.is_none());
    assert!(play_started.elapsed() < std::time::Duration::from_secs(2));
}
