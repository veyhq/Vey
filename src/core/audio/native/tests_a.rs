use super::*;

#[test]
fn artist_page_keeps_albums_and_videos_as_links_not_songs() {
    let tile = |title: &str, nav: serde_json::Value, width, height| {
        serde_json::json!({
            "musicTwoRowItemRenderer": {"title":{"simpleText":title}, "subtitle":{"simpleText":"Artist"},
                "navigationEndpoint":nav, "thumbnailRenderer":{"musicThumbnailRenderer":{"thumbnail":{"thumbnails":[
                    {"url":"https://example.test/art","width":width,"height":height}
                ]}}}}
        })
    };
    let json = serde_json::json!({"contents":[{"musicCarouselShelfRenderer":{
        "header":{"musicCarouselShelfBasicHeaderRenderer":{"title":{"simpleText":"Artist"}}},
        "contents":[tile("Song",serde_json::json!({"watchEndpoint":{"videoId":"abcdefghijk"}}),300,300),
            tile("Album",serde_json::json!({"browseEndpoint":{"browseId":"MPREalbum"}}),300,300),
            tile("Video",serde_json::json!({"watchEndpoint":{"videoId":"12345678901"}}),640,360)]
    }}]});
    let page = parse_ytm_artist_page(&json);
    assert_eq!(page.tracks.len(), 1);
    assert_eq!(page.tracks[0].path, "yt://abcdefghijk");
    assert_eq!(
        page.catalog
            .sections
            .iter()
            .map(|s| s.kind.as_str())
            .collect::<Vec<_>>(),
        ["album", "video"]
    );
    assert_eq!(page.catalog.sections[0].items[0].browse_id, "MPREalbum");
}

#[test]
fn artist_page_extracts_header_bio_subscribers_and_avatar() {
    let json = serde_json::json!({
        "header": {
            "musicImmersiveHeaderRenderer": {
                "title": { "runs": [{ "text": "Daft Punk" }] },
                "subtitle": { "runs": [{ "text": "276 тис. слухачів на місяць" }] },
                "description": { "runs": [{ "text": "French electronic duo." }] },
                "subscriptionButton": {
                    "subscribeButtonRenderer": {
                        "longSubscriberCountText": { "runs": [{ "text": "3.4M subscribers" }] }
                    }
                },
                "thumbnail": {
                    "musicThumbnailRenderer": {
                        "thumbnail": {
                            "thumbnails": [
                                { "url": "https://example.test/artist-square.jpg", "width": 400, "height": 400 },
                                { "url": "https://example.test/artist-banner.jpg", "width": 1600, "height": 600 }
                            ]
                        }
                    }
                }
            }
        },
        "contents": []
    });
    let page = parse_ytm_artist_page(&json);
    assert_eq!(page.name, "Daft Punk");
    assert_eq!(page.description, "French electronic duo.");
    assert_eq!(
        page.subscribers,
        "276 тис. слухачів на місяць · 3.4M subscribers"
    );
    assert_eq!(page.thumbnail_url, "https://example.test/artist-banner.jpg");
}

#[test]
fn artist_id_lookup_prefers_exact_match_and_requires_uc_prefix() {
    let json = serde_json::json!({
        "contents": [
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [{ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Daft Punk Tribute" }] } } }],
                    "navigationEndpoint": { "browseEndpoint": { "browseId": "UCtribute000000000000" } }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [{ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Daft Punk" }] } } }],
                    "navigationEndpoint": { "browseEndpoint": { "browseId": "UCexact00000000000000" } }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [{ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Not Artist" }] } } }],
                    "navigationEndpoint": { "browseEndpoint": { "browseId": "MPREnotartist" } }
                }
            }
        ]
    });
    assert_eq!(
        parse_ytm_artist_id(&json, "Daft Punk").as_deref(),
        Some("UCexact00000000000000")
    );
    assert_eq!(
        parse_ytm_artist_id(&json, "Unknown").as_deref(),
        Some("UCtribute000000000000")
    );
}

#[test]
fn cancelled_library_scan_stops_before_enumerating_sources() {
    let cancellation = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let result = scan_library_cancellable(Vec::new(), cancellation);
    assert!(result.tracks.is_empty());
    assert!(result.source_statuses.is_empty());
}

#[test]
fn public_playlist_pages_keep_repeats_and_only_playlist_rows() {
    let unavailable = serde_json::json!({"playlistItemData":{"videoId":"abcdefghijk"}});
    assert_eq!(
        public_playlist_track(&unavailable).unwrap().path,
        "yt://abcdefghijk"
    );
    let row = serde_json::json!({"musicResponsiveListItemRenderer":{
        "flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Song"}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Artist"}]}}}],
        "overlay":{"musicItemThumbnailOverlayRenderer":{"content":{"musicPlayButtonRenderer":{"playNavigationEndpoint":{"watchEndpoint":{"videoId":"abcdefghijk"}}}}}}
    }});
    let first = serde_json::json!({"header":{"musicDetailHeaderRenderer":{"title":{"runs":[{"text":"Public fixture"}]}}},"contents":{"musicPlaylistShelfRenderer":{"contents":[row.clone(),row.clone()],"continuations":[{"nextContinuationData":{"continuation":"page2"}}]}}});
    let (tracks, next) = public_playlist_page(&first).unwrap();
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0].path, tracks[1].path);
    assert_eq!(next.as_deref(), Some("page2"));
    assert_eq!(
        public_playlist_title(&first).as_deref(),
        Some("Public fixture")
    );
    let second = serde_json::json!({"onResponseReceivedActions":[{"appendContinuationItemsAction":{"continuationItems":[row,{"continuationItemRenderer":{"continuationEndpoint":{"continuationCommand":{"token":"page3"}}}}]}}]});
    let (tracks, next) = public_playlist_page(&second).unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(next.as_deref(), Some("page3"));
    assert!(
        public_playlist_page(&serde_json::json!({"musicShelfRenderer":{"contents":[]}})).is_err(),
        "recommendations are not playlist contents"
    );
    assert!(public_playlist_page(&serde_json::json!({"musicPlaylistShelfRenderer":{"contents":[{"musicResponsiveListItemRenderer":{}}]}})).is_err(),"unavailable rows cannot silently disappear");
}

#[test]
fn audio_status_projects_timestamped_samples_without_polling_phase_lag() {
    let at = std::time::Instant::now();
    let mut status = SharedStatus {
        state: PlaybackState::Playing,
        position_secs: 35.3,
        duration_secs: 300.,
        rate: 1.,
        sampled_at: Some(at),
        ..Default::default()
    };
    assert!((status.position_at(at + Duration::from_millis(68)) - 35.368).abs() < 1e-8);
    status.rate = 2.;
    assert!((status.position_at(at + Duration::from_millis(68)) - 35.436).abs() < 1e-8);
    assert!(
        (status.position_at(at + Duration::from_secs(2)) - 35.8).abs() < 1e-8,
        "stale status extrapolation is bounded"
    );
    status.state = PlaybackState::Paused;
    assert_eq!(status.position_at(at + Duration::from_secs(2)), 35.3);
    status.state = PlaybackState::Playing;
    status.duration_secs = 35.4;
    assert_eq!(status.position_at(at + Duration::from_millis(100)), 35.4);
}

#[test]
fn indexed_audio_merges_custom_sources_and_ignores_duplicate_stale_or_non_audio_records() {
    let root = temp_directory("android-media-index");
    let first = root.join("Музика.wav");
    let second = root.join("podcast.wav");
    let other = root.join("cover.png");
    write_wav(&first);
    write_wav(&second);
    fs::write(&other, b"not audio").unwrap();
    let sources = vec![
        LibrarySource {
            id: "custom".into(),
            kind: LibrarySourceKind::File,
            path: first.to_string_lossy().into(),
        },
        LibrarySource {
            id: "old-system".into(),
            kind: LibrarySourceKind::System,
            path: "desktop/Music".into(),
        },
    ];
    let result = scan_indexed_audio(
        sources,
        vec![
            first.to_string_lossy().into(),
            second.to_string_lossy().into(),
            second.to_string_lossy().into(),
            other.to_string_lossy().into(),
            root.join("deleted.wav").to_string_lossy().into(),
        ],
    );
    assert_eq!(result.tracks.len(), 2);
    assert!(result.tracks.iter().all(|t| t.duration_secs > 0.));
    assert_eq!(result.source_statuses.len(), 1);
    assert_eq!(result.source_statuses[0].state, SourceScanState::Ready);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn decodes_playable_wav_files_before_replacing_the_sink() {
    let root = temp_directory("decode-wav");
    let song = root.join("song.wav");
    write_wav(&song);

    let (_decoder, duration_secs) = decode_track(&song.to_string_lossy()).expect("decode wav");

    assert!(duration_secs > 0.0);
    fs::remove_dir_all(root).expect("remove test directory");
}

#[test]
fn scans_and_decodes_opus_files_with_unicode_names() {
    let root = temp_directory("decode-opus");
    let song =
        root.join("\u{0430}\u{043d}\u{0433}\u{0435}\u{043b}\u{043e}\u{0447}\u{0435}\u{043a}.opus");
    write_opus(&song);

    let track = read_track(&song).expect("scan Opus");
    let (_source, duration_secs) = decode_track(&song.to_string_lossy()).expect("decode Opus");

    assert_eq!(track.format, "opus");
    assert!(duration_secs > 0.0);
    fs::remove_dir_all(root).expect("remove test directory");
}

#[test]
fn reports_invalid_media_without_panicking() {
    let root = temp_directory("decode-invalid");
    let song = root.join("broken.mp3");
    fs::write(&song, b"not an audio file").expect("write invalid media");

    let error = match decode_track(&song.to_string_lossy()) {
        Ok(_) => panic!("invalid media should not decode"),
        Err(error) => error,
    };

    assert!(error.contains("Cannot decode broken.mp3"));
    fs::remove_dir_all(root).expect("remove test directory");
}

#[test]
fn metered_source_tracks_loudness_with_attack_and_release() {
    use rodio::Source as _;

    struct Constant {
        remaining: usize,
        level: f32,
    }
    impl Iterator for Constant {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            if self.remaining == 0 {
                return None;
            }
            self.remaining -= 1;
            Some(self.level)
        }
    }
    impl rodio::Source for Constant {
        fn current_span_len(&self) -> Option<usize> {
            None
        }
        fn channels(&self) -> u16 {
            1
        }
        fn sample_rate(&self) -> u32 {
            48_000
        }
        fn total_duration(&self) -> Option<Duration> {
            None
        }
        fn try_seek(&mut self, _pos: Duration) -> Result<(), rodio::source::SeekError> {
            Ok(())
        }
    }

    let meter = Arc::new(Mutex::new(LevelMeter::default()));
    // 0.5 amplitude → RMS 0.5 → target 1.0 after boost+clamp.
    let mut loud = MeteredSource::new(
        Box::new(Constant {
            remaining: 10 * 2048,
            level: 0.5,
        }),
        Arc::clone(&meter),
    );
    let mut count = 0;
    while loud.next().is_some() {
        count += 1;
    }
    assert_eq!(count, 10 * 2048);
    // Passthrough must preserve decoding geometry.
    assert_eq!(loud.channels(), 1);
    assert_eq!(loud.sample_rate(), 48_000);
    let value = meter.lock().expect("meter").value;
    assert!(
        value > 0.95,
        "loud signal should drive the meter near 1, got {value}"
    );

    // Silence releases back down (target 0 each window).
    let mut quiet = MeteredSource::new(
        Box::new(Constant {
            remaining: 4 * 2048,
            level: 0.0,
        }),
        Arc::clone(&meter),
    );
    while quiet.next().is_some() {}
    let cooled = meter.lock().expect("meter").value;
    assert!(
        cooled < value * 0.25,
        "silence should release the meter, got {cooled}"
    );

    // Non-finite samples are zeroed, never poison the meter.
    let mut poison = MeteredSource::new(
        Box::new(Constant {
            remaining: 2048,
            level: f32::NAN,
        }),
        Arc::clone(&meter),
    );
    while poison.next().is_some() {}
    assert!(meter.lock().expect("meter").value.is_finite());
}

#[test]
fn scans_supported_files_when_metadata_is_unreadable() {
    let root = temp_directory("scan-unreadable-metadata");
    let song = root.join("untagged.mp3");
    fs::write(&song, b"not an audio file").expect("write unsupported media");

    let result = scan_sources(vec![source("file", LibrarySourceKind::File, &song)], None);

    assert_eq!(result.tracks.len(), 1);
    assert_eq!(result.tracks[0].title, "untagged");
    fs::remove_dir_all(root).expect("remove test directory");
}

#[test]
fn scans_folder_sources_recursively() {
    let root = temp_directory("folder");
    let nested = root.join("nested");
    fs::create_dir_all(&nested).expect("create nested directory");
    write_wav(&nested.join("song.wav"));

    let result = scan_sources(
        vec![source("folder", LibrarySourceKind::Folder, &root)],
        None,
    );

    assert_eq!(result.tracks.len(), 1);
    assert_eq!(result.source_statuses[0].state, SourceScanState::Ready);
    assert_eq!(result.source_statuses[0].track_count, 1);
    fs::remove_dir_all(root).expect("remove test directory");
}

#[test]
fn scans_individual_file_sources() {
    let root = temp_directory("file");
    let song = root.join("song.wav");
    write_wav(&song);

    let result = scan_sources(vec![source("file", LibrarySourceKind::File, &song)], None);

    assert_eq!(result.tracks.len(), 1);
    assert_eq!(result.source_statuses[0].state, SourceScanState::Ready);
    fs::remove_dir_all(root).expect("remove test directory");
}

#[test]
fn unavailable_source_does_not_block_available_sources() {
    let root = temp_directory("missing");
    let song = root.join("song.wav");
    write_wav(&song);
    let missing = root.join("gone");

    let result = scan_sources(
        vec![
            source("missing", LibrarySourceKind::Folder, &missing),
            source("file", LibrarySourceKind::File, &song),
        ],
        None,
    );

    assert_eq!(result.tracks.len(), 1);
    assert_eq!(
        result.source_statuses[0].state,
        SourceScanState::Unavailable
    );
    assert_eq!(result.source_statuses[1].state, SourceScanState::Ready);
    fs::remove_dir_all(root).expect("remove test directory");
}

#[test]
fn deduplicates_canonical_paths_from_overlapping_sources() {
    let root = temp_directory("dedupe");
    let song = root.join("song.wav");
    write_wav(&song);

    let result = scan_sources(
        vec![
            source("folder", LibrarySourceKind::Folder, &root),
            source("file", LibrarySourceKind::File, &song),
        ],
        None,
    );

    assert_eq!(result.tracks.len(), 1);
    assert_eq!(result.source_statuses[0].track_count, 1);
    assert_eq!(result.source_statuses[1].track_count, 0);
    fs::remove_dir_all(root).expect("remove test directory");
}

#[test]
fn keeps_system_music_first_when_caller_omits_or_duplicates_it() {
    let root = temp_directory("system-first");
    let folder = source("folder", LibrarySourceKind::Folder, &root);
    let duplicate_system = LibrarySource {
        id: "different-system-id".into(),
        kind: LibrarySourceKind::System,
        path: "ignored".into(),
    };

    let sources = sources_with_system_music(vec![folder, duplicate_system]);

    assert_eq!(sources.len(), 2);
    assert_eq!(sources[0].id, "system-music");
    assert_eq!(sources[0].kind, LibrarySourceKind::System);
    assert_eq!(sources[1].kind, LibrarySourceKind::Folder);
    fs::remove_dir_all(root).expect("remove test directory");
}

#[test]
fn parses_youtube_length_text() {
    assert_eq!(parse_yt_length("3:17"), Some(197.0));
    assert_eq!(parse_yt_length("1:02:03"), Some(3723.0));
    assert_eq!(parse_yt_length("0:45"), Some(45.0));
    assert_eq!(parse_yt_length("LIVE"), None);
    assert_eq!(parse_yt_length(""), None);
    assert_eq!(parse_yt_length("SHORTS"), None);
}

#[test]
fn collect_renderers_survives_multibyte_split_at_window_edge() {
    // Regression: `&html[abs..abs + 12000]` panicked when byte 12000
    // landed inside a 2-byte Cyrillic char (tokio worker crash in
    // production: "end byte index ... is not a char boundary ... 'я'").
    let prefix = renderer_html("UlwfDIf8e3Q", "Король и Шут", "Король и Шут", "3:17");
    let mut html = prefix;
    while html.len() < 11999 {
        html.push('x');
    }
    assert_eq!(html.len(), 11999);
    // Bytes 11999..12001 are the two bytes of 'я': window_end = 12000
    // would split the char without the floor_char_boundary clamp.
    assert!(!html.is_char_boundary(12000));
    html.push_str("яяя хвост");
    let found = collect_renderers(&html, "Король и Шут", "Король и Шут");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "UlwfDIf8e3Q");
    assert_eq!(found[0].1, Some(197.0));
}

#[test]
fn prefers_duration_matching_upload_over_earlier_mismatch() {
    // Wrong-video pick first (3:03), correct upload (3:17) second.
    let html = format!(
        "{}---{}",
        renderer_html("jyFivH9gxz0", "Bumble Bee", "Bambee", "3:03"),
        renderer_html("UlwfDIf8e3Q", "Bumble Bee", "Bambee", "3:17"),
    );
    assert_eq!(
        extract_matching_youtube_video_id(&html, "Bumble Bee", "Bambee", Some(197.0)),
        Some("UlwfDIf8e3Q".to_string())
    );
    // Without a known duration the first title match wins (legacy).
    assert_eq!(
        extract_matching_youtube_video_id(&html, "Bumble Bee", "Bambee", None),
        Some("jyFivH9gxz0".to_string())
    );
}

#[test]
fn falls_back_to_title_match_when_no_length_fits() {
    let html = renderer_html("jyFivH9gxz0", "Bumble Bee", "Bambee", "3:03");
    assert_eq!(
        extract_matching_youtube_video_id(&html, "Bumble Bee", "Bambee", Some(197.0)),
        Some("jyFivH9gxz0".to_string())
    );
    assert_eq!(
        extract_matching_youtube_video_id(&html, "Other Song", "Bambee", Some(197.0)),
        None
    );
}

#[test]
fn extracts_caption_tracks_and_prefers_manual_english() {
    let html = r#"{"captions":{"playerCaptionsTracklistRenderer":{"captionTracks":[{"baseUrl":"https://example.com/asr?x=1","name":{"simpleText":"English (auto)"},"languageCode":"en","kind":"asr"},{"baseUrl":"https://example.com/en?x=1","name":{"runs":[{"text":"English"}]},"languageCode":"en","kind":""},{"baseUrl":"https://example.com/de?x=1","name":{"simpleText":"German"},"languageCode":"de","kind":""}]}}}"#;
    let tracks = extract_caption_tracks(html).expect("caption tracks");
    assert_eq!(tracks.len(), 3);
    let (url, _name, lang, asr) = pick_caption_track(&tracks, Some("en")).expect("picked track");
    assert_eq!(url, "https://example.com/en?x=1");
    assert_eq!(lang, "en");
    assert!(!asr);
    // Unknown language falls back to the first manual track, not ASR.
    let (url, _, _, asr) = pick_caption_track(&tracks, Some("uk")).expect("fallback");
    assert_eq!(url, "https://example.com/en?x=1");
    assert!(!asr);
}

#[test]
fn parses_json3_caption_events() {
    let body = r#"{"events":[{"tStartMs":1500,"dDurationMs":1200,"segs":[{"utf8":"Hello "},{"utf8":"world"}]},{"tStartMs":3000,"segs":[{"utf8":"   "}]},{"noSegs":true}]}"#;
    let lines = parse_json3_captions(body);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].start_ms, 1500);
    assert_eq!(lines[0].dur_ms, 1200);
    assert_eq!(lines[0].text, "Hello world");
    assert!(parse_json3_captions("not json").is_empty());
}

#[test]
fn ranks_duration_fits_first_then_page_order_deduped() {
    let html = format!(
        "{}---{}---{}",
        renderer_html("jyFivH9gxz0", "Bumble Bee", "Bambee", "3:03"),
        renderer_html("UlwfDIf8e3Q", "Bumble Bee", "Bambee", "3:17"),
        renderer_html("UlwfDIf8e3Q", "Bumble Bee", "Bambee", "3:17"),
    );
    let cands = collect_renderers(&html, "Bumble Bee", "Bambee");
    assert_eq!(cands.len(), 3);
    // Duration fit first, duplicates removed, limit honoured.
    assert_eq!(
        rank_ids(&cands, Some(197.0), 5),
        vec!["UlwfDIf8e3Q".to_string(), "jyFivH9gxz0".to_string()]
    );
    assert_eq!(
        rank_ids(&cands, Some(197.0), 1),
        vec!["UlwfDIf8e3Q".to_string()]
    );
    // No duration info: pure page order.
    assert_eq!(
        rank_ids(&cands, None, 5),
        vec!["jyFivH9gxz0".to_string(), "UlwfDIf8e3Q".to_string()]
    );
}

#[test]
fn parses_youtubei_results_skipping_non_videos() {
    let json = serde_json::from_str::<serde_json::Value>(
        r#"{"contents":{"twoColumnSearchResultsRenderer":{"primaryContents":{"sectionListRenderer":{"contents":[{"itemSectionRenderer":{"contents":[{"videoRenderer":{"videoId":"UlwfDIf8e3Q","title":{"runs":[{"text":"Bambee - Bumble Bee"}]},"longBylineText":{"runs":[{"text":"Bambee"}]},"lengthText":{"simpleText":"3:17"}}},{"channelRenderer":{"channelId":"UCxxxx"}},{"videoRenderer":{"videoId":"jyFivH9gxz0","title":{"runs":[{"text":"Bumble Bee"}]},"shortBylineText":{"runs":[{"text":"Bambee"}]},"lengthText":{"runs":[{"text":"3:03"}]}}},{"videoRenderer":{"videoId":"short","title":{"runs":[{"text":"Bumble Bee"}]},"longBylineText":{"runs":[{"text":"Bambee"}]}}},{"videoRenderer":{"videoId":"AAAAAAAAAAA","title":{"runs":[{"text":"Unrelated Song"}]},"longBylineText":{"runs":[{"text":"Someone Else"}]},"lengthText":{"simpleText":"3:17"}}}]}}]}}}}}"#,
    )
    .expect("fixture");
    let cands = parse_youtubei_results(&json, "Bumble Bee", "Bambee");
    assert_eq!(
        cands,
        vec![
            ("UlwfDIf8e3Q".to_string(), Some(197.0)),
            ("jyFivH9gxz0".to_string(), Some(183.0)),
        ]
    );
    // Duration-aware ranking prefers the 3:17 upload for a 197s track.
    assert_eq!(
        rank_ids(&cands, Some(197.0), 5),
        vec!["UlwfDIf8e3Q".to_string(), "jyFivH9gxz0".to_string()]
    );
}

#[test]
fn duration_fit_respects_tolerance() {
    let cands = vec![("UlwfDIf8e3Q".to_string(), Some(197.0))];
    assert!(duration_fit(&cands, "UlwfDIf8e3Q", Some(197.0)));
    assert!(!duration_fit(&cands, "UlwfDIf8e3Q", Some(300.0)));
    assert!(!duration_fit(&cands, "UlwfDIf8e3Q", None));
    assert!(!duration_fit(&cands, "missing-id", Some(197.0)));
    assert!(!duration_fit(
        &vec![("x".to_string(), None)],
        "x",
        Some(197.0)
    ));
}

#[test]
fn transliterates_cyrillic_for_cross_script_matching() {
    assert_eq!(
        transliterate_cyrillic_to_latin("король и шут"),
        "korol i shut"
    );
    assert_eq!(
        transliterate_cyrillic_to_latin("дурак и молния"),
        "durak i molniya"
    );
    // Latin passes through untouched.
    assert_eq!(
        transliterate_cyrillic_to_latin("korol i shut"),
        "korol i shut"
    );
}

#[test]
fn matches_transliterated_tags_against_native_titles() {
    let query_artist = normalize_search_text("Korol I Shut");
    let title_artist = normalize_search_text("Король и Шут");
    assert!(texts_match(&title_artist, &query_artist));
    assert!(texts_match(&query_artist, &title_artist));
    let query_song = normalize_search_text("Дурак и молния");
    let title_song = normalize_search_text("дурак и молния (official video)");
    assert!(texts_match(&title_song, &query_song));
    // Genuine mismatches still rejected.
    assert!(!texts_match(
        &normalize_search_text("Король и Шут"),
        &normalize_search_text("Bambee")
    ));
    assert!(!texts_match(
        &normalize_search_text("Лесник"),
        &normalize_search_text("Дурак и молния")
    ));
    // Empty query matches anything (legacy semantics).
    assert!(texts_match(&normalize_search_text("xxx"), ""));
}

#[test]
fn parses_youtubei_cyrillic_results() {
    let json = serde_json::from_str::<serde_json::Value>(
        r#"{"contents":{"twoColumnSearchResultsRenderer":{"primaryContents":{"sectionListRenderer":{"contents":[{"itemSectionRenderer":{"contents":[{"videoRenderer":{"videoId":"AAAAAAAAAAA","title":{"runs":[{"text":"Король и Шут — Дурак и молния"}]},"longBylineText":{"runs":[{"text":"Король и Шут"}]},"lengthText":{"simpleText":"1:55"}}}]}}]}}}}}"#,
    )
    .expect("fixture");
    let cands = parse_youtubei_results(&json, "Дурак и молния", "Korol I Shut");
    assert_eq!(cands, vec![("AAAAAAAAAAA".to_string(), Some(115.0))]);
}

#[test]
fn matches_words_modulo_endings() {
    assert!(words_match("молния", "молнией"));
    assert!(words_match("bumblebee", "bumble"));
    assert!(!words_match("лесник", "молния"));
    assert!(!words_match("ab", "cd"));
}

#[test]
fn overlaps_reworded_titles() {
    assert!(words_overlap("дурак и молния концерт", "дурак и молния") >= 0.6);
    assert!(words_overlap("лесник", "дурак и молния") < 0.6);
    assert_eq!(words_overlap("anything", ""), 1.0);
}

#[test]
fn builds_transliterated_query_variant() {
    assert_eq!(
        transliterated_query_variant("Дурак и молния Korol I Shut"),
        Some("durak i molniya korol i shut".to_string())
    );
    assert_eq!(transliterated_query_variant("Bumble Bee Bambee"), None);
}

#[test]
fn client_snapshots_are_pinned() {
    // Proven snapshots (reference yt_music_api defaults). Dynamic/future
    // versions get "Requested entity was not found" 404s.
    assert_eq!(YT_REMIX_VERSION, "1.20250310.01.00");
    assert_eq!(YT_WEB_VERSION, "2.20250310.01.00");
    // Pinned Android release: older ones get HTTP 400, and this one
    // returns plain audio URLs where WEB_REMIX answers UNPLAYABLE.
    assert_eq!(YT_ANDROID_VERSION, "20.10.38");
    assert!(YT_UA.contains("Chrome/134.0.0.0"));
}

#[test]
fn player_clients_try_remix_before_android() {
    assert_eq!(PLAYER_CLIENTS.len(), 2);
    assert_eq!(PLAYER_CLIENTS[0].name, "WEB_REMIX");
    assert_eq!(PLAYER_CLIENTS[0].host, "https://music.youtube.com");
    assert_eq!(PLAYER_CLIENTS[1].name, "ANDROID");
    assert_eq!(PLAYER_CLIENTS[1].host, "https://www.youtube.com");
    assert_eq!(PLAYER_CLIENTS[1].version, YT_ANDROID_VERSION);
}

#[test]
fn sanitizes_filenames() {
    assert_eq!(sanitize_filename("Joost - Europapa"), "Joost - Europapa");
    assert_eq!(
        sanitize_filename("a/b\\c:d*e?f\"g<h>i|j"),
        "a_b_c_d_e_f_g_h_i_j"
    );
    assert_eq!(sanitize_filename("   "), "track");
    assert_eq!(sanitize_filename("..."), "track");
    assert_eq!(audio_ext_for_mime("audio/mp4; codecs=\"mp4a.40.2\""), "m4a");
    assert_eq!(audio_ext_for_mime("audio/webm; codecs=opus"), "webm");
    assert_eq!(audio_ext_for_mime("audio/mpeg"), "mp3");
    assert_eq!(audio_ext_for_mime("audio/unknown"), "m4a");
}

#[test]
fn yt_rust_top_card_does_not_use_view_counts_as_album_metadata() {
    let response = serde_json::json!({"contents":{"tabbedSearchResultsRenderer":{"tabs":[{"tabRenderer":{"content":{"sectionListRenderer":{"contents":[
        {"musicCardShelfRenderer":{
            "title":{"runs":[{"text":"A song"}]},
            "subtitle":{"runs":[{"text":"Video"},{"text":" • "},{"text":"An Artist"},{"text":" • "},{"text":"709M views"},{"text":" • "},{"text":"4:17"}]},
            "onTap":{"watchEndpoint":{"videoId":"abcdefghijk"}}
        }}
    ]}}}}]}}});
    let songs = parse_ytm_songs(&response, 40);
    assert_eq!(songs.len(), 1);
    assert_eq!(songs[0].artist, "An Artist");
    assert!(songs[0].album.is_empty());
    assert_eq!(songs[0].duration_secs, 257);
}

#[test]
fn yt_rust_search_normalizes_linked_metadata_and_skips_unplayable_entities() {
    let response = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/yt-rust-search.json"
    ))
    .unwrap();
    let songs = parse_ytm_songs(&response, 40);
    assert_eq!(songs.len(), 1);
    let song = &songs[0];
    assert_eq!(song.video_id, "abcdefghijk");
    assert_eq!(song.title, "Shared Song");
    assert_eq!(song.artist, "First Artist, Second Artist");
    assert_eq!(song.album, "The Album");
    assert_eq!(song.duration_secs, 226);
    assert_eq!(song.thumbnail_url, "https://example.invalid/cover.jpg");
    assert!(!song.has_video);
    assert!(song.clip_video_id.is_empty());
    assert!(parse_ytm_songs(&response, 0).is_empty());
}

#[test]
fn yt_rust_metadata_merge_preserves_host_video_and_artwork_hints() {
    let mut row = test_search_row("abcdefghijk", "Song");
    row["musicResponsiveListItemRenderer"]["flexColumns"][1]
        ["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"] = serde_json::json!([
        {"text":"First Artist", "navigationEndpoint":{"browseEndpoint":{"browseId":"UC_first"}}},
        {"text":" & "},
        {"text":"Second Artist", "navigationEndpoint":{"browseEndpoint":{"browseId":"UC_second"}}}
    ]);
    let response = serde_json::json!({"contents":{"tabbedSearchResultsRenderer":{"tabs":[{"tabRenderer":{"content":{"sectionListRenderer":{"contents":[
        {"musicShelfRenderer":{"title":{"simpleText":"Songs"},"contents":[row]}}
    ]}}}}]}}});
    let host = parse_ytm_songs_host(&response, 40);
    let merged = parse_ytm_songs(&response, 40);
    assert_eq!(merged.len(), host.len());
    assert_eq!(merged[0].artist, "First Artist, Second Artist");
    assert_eq!(merged[0].thumbnail_url, host[0].thumbnail_url);
    assert_eq!(merged[0].video_type, host[0].video_type);
    assert_eq!(merged[0].has_video, host[0].has_video);
}

#[test]
fn yt_rust_suggestions_accept_display_text_when_query_endpoint_is_missing() {
    let response = serde_json::json!({"contents":[{"searchSuggestionsSectionRenderer":{"contents":[
        {"searchSuggestionRenderer":{"suggestion":{"runs":[{"text":"first "},{"text":"query"}]}}},
        {"searchSuggestionRenderer":{"suggestion":{"runs":[{"text":"first query"}]}}},
        {"searchSuggestionRenderer":{"suggestion":{"runs":[{"text":" "}]}}}
    ]}}]});
    let suggestions = parse_ytm_suggestions(&response, 10);
    assert_eq!(suggestions.len(), 1);
    assert_eq!(suggestions[0].text, "first query");
    assert_eq!(suggestions[0].runs[0].text, "first query");
    assert!(parse_ytm_suggestions(&response, 0).is_empty());
}
