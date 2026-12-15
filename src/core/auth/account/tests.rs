use super::*;

#[test]
fn library_snapshot_declares_remote_catalog_membership() {
    let track = Track {
        path: "yt://abcdefghijk".into(),
        video_id: Some("abcdefghijk".into()),
        title: "Song".into(),
        artist: "Artist".into(),
        ..Default::default()
    };
    let mut store = Store {
        tracks: vec![track.clone()],
        likes: BTreeSet::from([track.path.clone()]),
        ..Default::default()
    };
    store.remember(track.clone());
    let cloud = CloudLibrary::capture(&store, false);
    // Blueberry authorizes a catalog import only when the key is both in
    // `tracks` and declared in `catalogLibraryKeys`; plain saved YouTube
    // rows must therefore stay in the declared set.
    assert!(
        cloud.catalog_library_keys.contains(&track.path),
        "missing remote library key: {:?}",
        cloud.catalog_library_keys
    );
    assert!(cloud.tracks.iter().any(|row| row.path == track.path));

    // A played, unliked history row also resolves to a catalog entry.
    let played = Track {
        path: "yt://lmnopqrstuv".into(),
        video_id: Some("lmnopqrstuv".into()),
        title: "Played".into(),
        artist: "Artist".into(),
        ..Default::default()
    };
    let mut store = Store {
        tracks: vec![played.clone()],
        ..Default::default()
    };
    store.history.push(History {
        track: played.clone(),
        play_count: 1,
        ..Default::default()
    });
    store.remember(played.clone());
    let cloud = CloudLibrary::capture(&store, false);
    assert!(cloud.catalog_library_keys.contains(&played.path));
    assert!(cloud.tracks.iter().any(|row| row.path == played.path));
}

#[test]
fn library_snapshot_keeps_canonicalized_local_song_membership() {
    let local = Track {
        path: "C:/Music/song.flac".into(),
        video_id: Some("abcdefghijk".into()),
        title: "Song".into(),
        artist: "Artist".into(),
        ..Default::default()
    };
    let mut store = Store::default();
    store.remember(local);

    let cloud = CloudLibrary::capture(&store, false);
    assert!(cloud.catalog_library_keys.contains("yt://abcdefghijk"));
    assert!(cloud
        .tracks
        .iter()
        .any(|track| track.path == "yt://abcdefghijk"));
}

#[test]
fn unplayed_recommendations_are_not_submitted_to_shared_catalog() {
    let suggestion = Track {
        path: "yt://abcdefghijk".into(),
        video_id: Some("abcdefghijk".into()),
        title: "Suggested song".into(),
        artist: "Artist".into(),
        ..Default::default()
    };
    let mut store = Store::default();
    store.recommendations.tracks.push(suggestion.clone());
    store.remember(suggestion.clone());
    store.history.push(History {
        track: suggestion.clone(),
        ..Default::default()
    });
    assert!(catalog_candidates(&store, &BTreeMap::new()).is_empty());
    let snapshot = CloudLibrary::capture(&store, false);
    assert!(snapshot.tracks.is_empty());
    assert_eq!(
        serde_json::to_value(snapshot).unwrap()["catalogLibraryKeys"],
        json!([])
    );
    store.history[0].play_count = 1;
    assert_eq!(catalog_candidates(&store, &BTreeMap::new()).len(), 1);
    store.history.clear();
    store.likes.insert(suggestion.path);
    assert_eq!(catalog_candidates(&store, &BTreeMap::new()).len(), 1);
}

#[test]
fn public_catalog_payload_never_contains_private_signals() {
    let mut track = Track {
        path: "yt://abcdefghijk".into(),
        video_id: Some("abcdefghijk".into()),
        title: "Song".into(),
        artist: "Artist".into(),
        ..Default::default()
    };
    track.catalog_metadata = Some(crate::services::CatalogMetadata {
        title: track.title.clone(),
        artist: track.artist.clone(),
        album: String::new(),
        duration_secs: 180.0,
        thumbnail_url: String::new(),
        local_source_key: None,
    });
    let store = Store {
        tracks: vec![track.clone()],
        history: vec![History {
            track,
            play_count: 4,
            completion_count: 2,
            skip_count: 1,
            played_at: 123,
            ..Default::default()
        }],
        ..Default::default()
    };
    let public = catalog_candidates(&store, &BTreeMap::new());
    let private = analysis_candidates(&store, &BTreeMap::new());
    assert_eq!(public.len(), 1);
    assert!(public[0].2.signals.is_none());
    assert_eq!(private[0].2.signals.as_ref().unwrap().play_count, 4);
    assert_eq!(history_candidates(&store, &BTreeMap::new()).len(), 1);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn local_youtube_matching_requires_one_standard_recording() {
    let local = Track {
        path: "C:/Music/song.flac".into(),
        title: "Song".into(),
        artist: "Artist".into(),
        duration_secs: 180.0,
        ..Default::default()
    };
    let good = Track {
        path: "yt://abcdefghijk".into(),
        video_id: Some("abcdefghijk".into()),
        duration_secs: 183.0,
        ..local.clone()
    };
    let wrong_artist = Track {
        artist: "Another artist".into(),
        ..good.clone()
    };
    let wrong_length = Track {
        duration_secs: 200.0,
        ..good.clone()
    };
    let cover = Track {
        title: "Song (Cover)".into(),
        ..good.clone()
    };
    assert_eq!(
        select_local_youtube_match(
            &local,
            vec![wrong_artist, wrong_length, cover, good.clone()]
        ),
        Some(good.clone())
    );
    let second = Track {
        path: "yt://other000001".into(),
        video_id: Some("other000001".into()),
        ..good.clone()
    };
    assert!(select_local_youtube_match(&local, vec![good.clone(), second]).is_none());
    assert!(select_local_youtube_match(
        &Track {
            duration_secs: 0.0,
            ..local.clone()
        },
        vec![good.clone()]
    )
    .is_none());

    let linked = Track {
        video_id: good.video_id,
        ..local.clone()
    };
    let store = Store {
        tracks: vec![linked],
        likes: BTreeSet::from([local.path.clone()]),
        playlists: vec![Playlist {
            tracks: vec![local.path],
            ..Default::default()
        }],
        ..Default::default()
    };
    let cloud = CloudLibrary::capture(&store, false);
    assert_eq!(cloud.tracks[0].path, "yt://abcdefghijk");
    assert!(cloud.likes.contains("yt://abcdefghijk"));
    assert_eq!(cloud.playlists[0].tracks, vec!["yt://abcdefghijk"]);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn automatic_local_matching_runs_only_when_sync_is_enabled_and_retry_is_due() {
    let local = Track {
        path: "C:/Music/song.flac".into(),
        title: "Song".into(),
        artist: "Artist".into(),
        duration_secs: 180.0,
        ..Default::default()
    };
    let store = Store {
        tracks: vec![local.clone()],
        ..Default::default()
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();
    for (enabled, retry_at, busy, expect_match) in [
        (true, 0, false, true),
        (false, 0, false, false),
        (true, u64::MAX, false, false),
        (true, 0, true, false),
    ] {
        let session = Session {
            auto_sync: enabled,
            revision: Some(1),
            ..Default::default()
        };
        let snapshot = serde_json::to_string(&CloudLibrary::capture(&store, false)).unwrap();
        let attempts = BTreeMap::from([(local_catalog_track(&local).unwrap().path, retry_at)]);
        let output = runtime
            .block_on(work(
                session,
                Action::Prepare {
                    store: store.clone(),
                    last_snapshot: snapshot,
                    verified: true,
                    check_due: true,
                    match_attempts: attempts,
                    match_busy: busy,
                },
            ))
            .unwrap();
        let Output::Prepared(action, ..) = output else {
            panic!("prepared action expected")
        };
        assert_eq!(
            action.is_some_and(|action| matches!(*action, Action::MatchLocal(_))),
            expect_match
        );
    }
}

#[test]
fn indexed_account_identities_preserve_first_match_and_download_fallback() {
    let store = Store {
        tracks: vec![
            Track {
                path: "C:/Music/a.mp3".into(),
                ..Default::default()
            },
            Track {
                path: "C:/Music/a.mp3".into(),
                video_id: Some("abcdefghijk".into()),
                ..Default::default()
            },
            Track {
                path: "C:/Music/b.mp3".into(),
                video_id: Some("lmnopqrstuv".into()),
                ..Default::default()
            },
        ],
        downloads: BTreeMap::from([("yt://12345678901".into(), "C:/Music/a.mp3".into())]),
        ..Default::default()
    };
    let index = CloudIdentities::new(&store);
    for key in [
        "C:/Music/a.mp3",
        "C:/Music/b.mp3",
        "C:/Music/no.mp3",
        "yt://abcdefghijk",
        "vid:abcdefghijk",
    ] {
        assert_eq!(index.identity(key), cloud_identity(&store, key), "{key}");
    }
    assert_eq!(
        index.identity("C:/Music/a.mp3").as_deref(),
        Some("yt://12345678901")
    );
}

#[test]
fn catalog_collects_lyrics_from_local_alias_when_public_track_has_none() {
    let remote = Track {
        path: "yt://abcdefghijk".into(),
        title: "Song".into(),
        artist: "Artist".into(),
        ..Default::default()
    };
    let local = Track {
        path: "C:/Music/song.mp3".into(),
        video_id: Some("abcdefghijk".into()),
        title: "Song".into(),
        artist: "Artist".into(),
        ..Default::default()
    };
    let mut store = Store {
        tracks: vec![remote, local.clone()],
        ..Default::default()
    };
    store.cache_lyrics(
        local.path,
        vec![crate::lyrics::LyricsAlternative {
            provider: "local".into(),
            sync_type: crate::lyrics::LyricsSyncType::Plain,
            format: "text".into(),
            lyrics: crate::lyrics::ParsedLyrics {
                lines: vec![crate::lyrics::LyricLine {
                    text: "Text".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },

            ..Default::default()
        }],
    );
    let pending = catalog_candidates(&store, &BTreeMap::new());
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].2.lyrics_text, "Text");
    assert_eq!(pending[0].2.lyrics_variants.len(), 1);
}

#[test]
fn catalog_snapshot_packs_non_dominated_variants_and_sorts_by_quality() {
    let remote = Track {
        path: "yt://abcdefghijk".into(),
        title: "Song".into(),
        artist: "Artist".into(),
        ..Default::default()
    };
    let local = Track {
        path: "C:/Music/song.mp3".into(),
        video_id: Some("abcdefghijk".into()),
        ..remote.clone()
    };
    let mut store = Store {
        tracks: vec![remote.clone(), local.clone()],
        ..Default::default()
    };
    let make = |provider: &str, start| crate::lyrics::LyricsAlternative {
        provider: provider.into(),
        sync_type: crate::lyrics::LyricsSyncType::Synced,
        format: "lrc".into(),
        lyrics: crate::lyrics::ParsedLyrics {
            lines: vec![crate::lyrics::LyricLine {
                text: "Lyrics".into(),
                start_ms: start,
                translation: "Translation".into(),
                ..Default::default()
            }],
            ..Default::default()
        },

        ..Default::default()
    };
    store.cache_lyrics(
        remote.path,
        vec![make("provider-a", 0), make("provider-b", 1000)],
    );
    store.cache_lyrics(local.path, vec![make("Unison", 2000)]);
    let items = catalog_candidates(&snapshot(&store), &BTreeMap::new());
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].2.recording_type, "unknown");
    // Plain from provider-a (worse rank, lower sync tier, no extra layers) is dropped to save D1 writes.
    assert_eq!(items[0].2.lyrics_variants.len(), 1);
    assert_eq!(
        items[0].2.lyrics_variants[0].sync_type,
        crate::lyrics::LyricsSyncType::Synced
    );
    assert_eq!(items[0].2.lyrics_variants[0].provider, "Unison");
    assert_eq!(items[0].2.lyrics_variants[0].lyrics.lines[0].start_ms, 2000);
    assert_eq!(
        items[0].2.lyrics_variants[0].lyrics.lines[0].translation,
        "Translation"
    );
    assert_eq!(items[0].2.lyrics_provider.as_deref(), Some("Unison"));
    assert_eq!(items[0].2.lyrics_sync_type.as_deref(), Some("Synced"));
    assert_eq!(items[0].2.lyrics_has_translation, Some(true));
    assert_eq!(
        items[0].2.source_url,
        "https://music.youtube.com/watch?v=abcdefghijk"
    );
}

#[test]
fn catalog_packing_keeps_higher_ranked_lower_tier_variant_and_sorts_richsync_first() {
    let track = Track {
        path: "yt://abcdefghijk".into(),
        title: "Song".into(),
        artist: "Artist".into(),
        ..Default::default()
    };
    let mut store = Store {
        tracks: vec![track.clone()],
        ..Default::default()
    };
    store.likes.insert(track.path.clone());
    let plain_unison = crate::lyrics::LyricsAlternative {
        provider: "Unison".into(),
        sync_type: crate::lyrics::LyricsSyncType::Plain,
        format: "plain".into(),
        lyrics: crate::lyrics::ParsedLyrics {
            lines: vec![crate::lyrics::LyricLine {
                text: "Plain Unison".into(),
                ..Default::default()
            }],
            ..Default::default()
        },

        ..Default::default()
    };
    let synced_lrclib = crate::lyrics::LyricsAlternative {
        provider: "LRCLIB".into(),
        sync_type: crate::lyrics::LyricsSyncType::Synced,
        format: "lrc".into(),
        lyrics: crate::lyrics::ParsedLyrics {
            lines: vec![crate::lyrics::LyricLine {
                text: "Timed Lrclib".into(),
                start_ms: 1000,
                duration_ms: 1500,
                ..Default::default()
            }],
            ..Default::default()
        },

        ..Default::default()
    };
    store.cache_lyrics(track.path, vec![plain_unison, synced_lrclib]);
    let items = catalog_candidates(&snapshot(&store), &BTreeMap::new());
    assert_eq!(items.len(), 1);
    // Synced comes first (best tier), Plain from Unison (rank 1 < rank 5) is kept as secondary.
    assert_eq!(items[0].2.lyrics_variants.len(), 2);
    assert_eq!(
        items[0].2.lyrics_variants[0].sync_type,
        crate::lyrics::LyricsSyncType::Synced
    );
    assert_eq!(items[0].2.lyrics_variants[0].provider, "LRCLIB");
    assert_eq!(
        items[0].2.lyrics_variants[1].sync_type,
        crate::lyrics::LyricsSyncType::Plain
    );
    assert_eq!(items[0].2.lyrics_variants[1].provider, "Unison");
}

#[test]
fn catalog_pyramid_prefers_higher_sync_quality_over_lower_timed_top_provider() {
    let track = Track {
        path: "yt://abcdefghijk".into(),
        title: "Song".into(),
        artist: "Artist".into(),
        ..Default::default()
    };
    let mut store = Store {
        tracks: vec![track.clone()],
        ..Default::default()
    };
    store.likes.insert(track.path.clone());
    let plain_unison = crate::lyrics::LyricsAlternative {
        provider: "Unison".into(),
        sync_type: crate::lyrics::LyricsSyncType::Plain,
        format: "plain".into(),
        lyrics: crate::lyrics::ParsedLyrics {
            lines: vec![crate::lyrics::LyricLine {
                text: "Plain Unison".into(),
                ..Default::default()
            }],
            ..Default::default()
        },

        ..Default::default()
    };
    let synced_better = crate::lyrics::LyricsAlternative {
        provider: "Better Lyrics".into(),
        sync_type: crate::lyrics::LyricsSyncType::Synced,
        format: "lrc".into(),
        lyrics: crate::lyrics::ParsedLyrics {
            lines: vec![crate::lyrics::LyricLine {
                text: "Timed Better".into(),
                start_ms: 1500,
                duration_ms: 2000,
                ..Default::default()
            }],
            ..Default::default()
        },

        ..Default::default()
    };
    store.cache_lyrics(track.path, vec![plain_unison, synced_better]);
    let items = catalog_candidates(&snapshot(&store), &BTreeMap::new());
    assert_eq!(items.len(), 1);
    assert!(items[0].2.lyrics_text.contains("Timed Better"));
    assert!(!items[0].2.lyrics_text.contains("Plain Unison"));
}

#[test]
fn recording_categories_require_explicit_version_labels() {
    assert_eq!(recording_type("Song (Club Mix)"), "mix");
    assert_eq!(recording_type("Song - Live at Home"), "live");
    assert_eq!(recording_type("I Believe"), "unknown");
    assert_eq!(recording_type("Cover Me"), "unknown");
}

#[test]
fn catalog_waits_for_a_public_identity_for_local_tracks() {
    let local = Track {
        path: "C:/private/music/song.flac".into(),
        title: "Song".into(),
        artist: "Artist".into(),
        album: "Record".into(),
        duration_secs: 123.,
        ..Default::default()
    };
    let mut store = Store {
        tracks: vec![local.clone()],
        ..Default::default()
    };
    store.cache_lyrics(
        local.path.clone(),
        vec![crate::lyrics::LyricsAlternative {
            provider: "fixture".into(),
            format: "plain".into(),
            sync_type: crate::lyrics::LyricsSyncType::Plain,
            lyrics: crate::lyrics::ParsedLyrics {
                lines: vec![crate::lyrics::LyricLine {
                    text: "Words".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },

            ..Default::default()
        }],
    );
    let items = catalog_candidates(&snapshot(&store), &BTreeMap::new());
    assert!(items.is_empty());
    let key = local_catalog_track(&local).unwrap().path;
    assert!(!key.contains("C:/private"));
    let mut moved = local;
    moved.path = "D:/elsewhere/song.flac".into();
    assert_eq!(local_catalog_track(&moved).unwrap().path, key);
}

#[test]
fn catalog_does_not_submit_orphaned_lyrics_even_with_song_metadata() {
    let mut store = Store::default();
    let lyrics = |title: Option<&str>, artist: Option<&str>| crate::lyrics::LyricsAlternative {
        provider: "fixture".into(),
        format: "plain".into(),
        sync_type: crate::lyrics::LyricsSyncType::Plain,
        lyrics: crate::lyrics::ParsedLyrics {
            title: title.map(str::to_owned),
            artist: artist.map(str::to_owned),
            lines: vec![crate::lyrics::LyricLine {
                text: "Words".into(),
                ..Default::default()
            }],
            ..Default::default()
        },

        ..Default::default()
    };
    store.cache_lyrics(
        "C:/private/one.mp3".into(),
        vec![lyrics(Some("Song"), Some("Artist"))],
    );
    store.cache_lyrics("C:/private/two.mp3".into(), vec![lyrics(None, None)]);
    store.cache_lyrics(
        "yt://abcdefghijk".into(),
        vec![lyrics(Some("Song"), Some("Artist"))],
    );
    let items = catalog_candidates(&snapshot(&store), &BTreeMap::new());
    assert!(items.is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn cloud_restore_is_prepared_off_thread_and_keeps_conflict_checks() {
    let local = Track {
        path: "C:/Music/local.flac".into(),
        title: "Local".into(),
        artist: "Artist".into(),
        ..Default::default()
    };
    let remote = Track {
        path: "yt://abcdefghijk".into(),
        title: "Remote".into(),
        artist: "Artist".into(),
        ..Default::default()
    };
    let store = Store {
        tracks: vec![local.clone()],
        ..Default::default()
    };
    let cloud = CloudLibrary::capture(
        &Store {
            tracks: vec![remote.clone()],
            likes: BTreeSet::from([remote.path.clone()]),
            ..Default::default()
        },
        false,
    );
    let baseline = serde_json::to_string(&CloudLibrary::capture(&store, false)).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    for (force, snapshot, expected) in [
        (false, baseline.as_str(), true),
        (false, "stale", false),
        (true, "stale", true),
    ] {
        let output = runtime
            .block_on(work(
                Session::default(),
                Action::PrepareRestore {
                    store: store.clone(),
                    cloud: cloud.clone(),
                    cloud_revision: 4,
                    store_revision: 7,
                    last_snapshot: snapshot.into(),
                    force,
                },
            ))
            .unwrap();
        let Output::PreparedRestore {
            restored,
            store_revision,
            cloud_revision,
            ..
        } = output
        else {
            panic!("restore output expected")
        };
        assert_eq!((store_revision, cloud_revision), (7, 4));
        assert_eq!(restored.is_some(), expected);
        if let Some((restored, snapshot)) = restored {
            assert!(restored.tracks.iter().any(|track| track.path == local.path));
            assert!(restored
                .tracks
                .iter()
                .any(|track| track.path == remote.path));
            assert_eq!(
                snapshot,
                serde_json::to_string(&CloudLibrary::capture(&restored, false)).unwrap()
            );
        }
    }
}

#[test]
fn catalog_splits_provider_versions_without_losing_them() {
    let item = CatalogImportTrack {
        path: "yt://abcdefghijk".into(),
        title: "Song".into(),
        artist: "Artist".into(),
        album: String::new(),
        duration_secs: 1.0,
        thumbnail_url: String::new(),
        clip_video_id: None,
        source_url: "https://music.youtube.com/watch?v=abcdefghijk".into(),
        youtube_music_url: "https://music.youtube.com/watch?v=abcdefghijk".into(),
        local_source_key: None,
        recording_type: "unknown".into(),
        lyrics_text: "Hello".into(),
        lyrics_tracks: Vec::new(),
        lyrics_variants: (0..101)
            .map(|i| crate::lyrics::LyricsAlternative {
                provider: format!("provider-{i}"),
                format: "plain".into(),
                sync_type: crate::lyrics::LyricsSyncType::Plain,
                lyrics: crate::lyrics::ParsedLyrics {
                    lines: vec![crate::lyrics::LyricLine {
                        text: "Hello".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },

                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let parts = split_catalog_track(&item).unwrap();
    assert_eq!(parts.len(), 2);
    assert_eq!(
        parts
            .iter()
            .map(|part| part.lyrics_variants.len())
            .sum::<usize>(),
        101
    );
    assert_eq!(parts[0].lyrics_text, "Hello");
    assert!(parts[1].lyrics_text.is_empty());
    assert!(parts
        .iter()
        .all(|part| serde_json::to_vec(part).unwrap().len() < 900_000));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn catalog_acknowledges_only_after_every_fragment_and_v2_response() {
    use std::io::{Read, Write};
    for scenario in ["success", "second_failed", "legacy"] {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let api = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let mut seen = 0;
            let mut seen_items = 0;
            let response_count = if scenario == "legacy" { 1 } else { 2 };
            for index in 0..response_count {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut request = Vec::new();
                let end = loop {
                    let mut bytes = [0; 4096];
                    let size = stream.read(&mut bytes).unwrap();
                    assert!(size > 0);
                    request.extend_from_slice(&bytes[..size]);
                    if let Some(end) = request.windows(4).position(|part| part == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&request[..end]).to_ascii_lowercase();
                        let size = headers
                            .lines()
                            .find_map(|line| {
                                line.strip_prefix("content-length:")?
                                    .trim()
                                    .parse::<usize>()
                                    .ok()
                            })
                            .unwrap();
                        if request.len() >= end + 4 + size {
                            break end;
                        }
                    }
                };
                let payload: Value = serde_json::from_slice(&request[end + 4..]).unwrap();
                let items = payload["items"].as_array().unwrap();
                assert_eq!(items.len(), 10);
                assert_eq!(
                    items
                        .iter()
                        .map(|item| item["path"].as_str().unwrap())
                        .collect::<std::collections::BTreeSet<_>>()
                        .len(),
                    10
                );
                seen_items += items.len();
                seen += items
                    .iter()
                    .map(|item| item["lyricsVariants"].as_array().map_or(0, Vec::len))
                    .sum::<usize>();
                let (status, body) = if scenario == "legacy" {
                    (200, r#"{"accepted":10}"#)
                } else if scenario == "second_failed" && index == 1 {
                    (500, r#"{"error":{"message":"fixture"}}"#)
                } else {
                    (200, r#"{"accepted":10,"catalogVersion":2}"#)
                };
                write!(stream, "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
            (seen, seen_items)
        });
        let variant = crate::lyrics::LyricsAlternative {
            provider: "fixture".into(),
            format: "plain".into(),
            sync_type: crate::lyrics::LyricsSyncType::Plain,
            lyrics: crate::lyrics::ParsedLyrics::default(),

            ..Default::default()
        };
        let item = CatalogImportTrack {
            path: "yt://abcdefghijk".into(),
            title: "Song".into(),
            artist: "Artist".into(),
            album: String::new(),
            duration_secs: 0.,
            thumbnail_url: String::new(),
            clip_video_id: None,
            source_url: "https://music.youtube.com/watch?v=abcdefghijk".into(),
            youtube_music_url: "https://music.youtube.com/watch?v=abcdefghijk".into(),
            local_source_key: None,
            recording_type: "unknown".into(),
            lyrics_text: String::new(),
            lyrics_tracks: Vec::new(),
            lyrics_variants: vec![variant; if scenario == "legacy" { 1 } else { 101 }],
            ..Default::default()
        };
        let items = (0..10)
            .map(|i| {
                let mut item = item.clone();
                item.path = format!("yt://song{i:07}");
                item.source_url = format!("https://music.youtube.com/watch?v=song{i:07}");
                item.youtube_music_url = item.source_url.clone();
                (item.path.clone(), format!("fingerprint-{i}"), item)
            })
            .collect();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let result = runtime
            .block_on(work(
                Session {
                    api,
                    ..Default::default()
                },
                Action::CatalogImport(items),
            ))
            .unwrap();
        let Output::CatalogQueued(acknowledged, accepted, failure) = result else {
            panic!("catalog output expected")
        };
        let (seen, seen_items) = server.join().unwrap();
        if scenario == "success" {
            assert_eq!(seen, 1010);
            assert_eq!(seen_items, 20);
            assert_eq!(accepted, 10);
            assert_eq!(acknowledged.len(), 10);
            assert!(failure.is_none());
        } else if scenario == "second_failed" {
            assert_eq!(seen, 1010);
            assert_eq!(seen_items, 20);
            assert_eq!(accepted, 0);
            assert!(acknowledged.is_empty());
            assert!(failure.is_some());
        } else {
            assert_eq!(seen, 10);
            assert_eq!(seen_items, 10);
            assert_eq!(accepted, 0);
            assert!(acknowledged.is_empty());
            assert!(failure.is_some());
        }
    }
}

#[test]
#[ignore = "comparative performance fixture"]
fn catalog_alias_lookup_performance() {
    let store = if let Some(path) = std::env::var_os("VEY_ACCOUNT_BENCH_STATE") {
        let contents = std::fs::read(path).expect("read benchmark state");
        let original: Store = serde_json::from_slice(&contents).expect("parse benchmark state");
        snapshot(&original)
    } else {
        let mut tracks = (0..88)
            .map(|i| Track {
                path: format!("C:/Music/local-{i}.mp3"),
                ..Default::default()
            })
            .collect::<Vec<_>>();
        tracks.extend((0..472).map(|i| Track {
            path: format!("yt://{i:011}"),
            title: "Song".into(),
            artist: "Artist".into(),
            ..Default::default()
        }));
        Store {
            tracks,
            ..Default::default()
        }
    };
    let ids = store
        .tracks
        .iter()
        .filter(|t| t.path.starts_with("yt://"))
        .map(|t| t.path.clone())
        .collect::<Vec<_>>();
    let start = std::time::Instant::now();
    let old = ids
        .iter()
        .map(|id| {
            store.tracks.iter().position(|track| {
                cloud_identity(&store, &track.path).as_deref() == Some(id.as_str())
            })
        })
        .collect::<Vec<_>>();
    let old_time = start.elapsed();
    let start = std::time::Instant::now();
    let identities = CloudIdentities::new(&store);
    let mut indexed = BTreeMap::new();
    for (position, track) in store.tracks.iter().enumerate() {
        if let Some(id) = identities.identity(&track.path) {
            indexed.entry(id).or_insert(position);
        }
    }
    let new = ids
        .iter()
        .map(|id| indexed.get(id).copied())
        .collect::<Vec<_>>();
    let new_time = start.elapsed();
    assert_eq!(old, new);
    println!(
        "{} tracks, {} lookups: old={old_time:?} indexed={new_time:?}",
        store.tracks.len(),
        ids.len()
    );
}

#[test]
fn catalog_retry_keeps_public_metadata_and_cached_lyrics_only_until_acknowledged() {
    let track = Track {
        path: "C:/Music/song.flac".into(),
        video_id: Some("abcdefghijk".into()),
        title: "Song".into(),
        artist: "Artist".into(),
        album: "Album".into(),
        duration_secs: 181.0,
        thumbnail_url: "https://img.youtube.com/vi/abcdefghijk/hqdefault.jpg".into(),
        ..Default::default()
    };
    let mut store = Store {
        tracks: vec![track.clone()],
        ..Default::default()
    };
    store.cache_lyrics(
        track.path.clone(),
        vec![crate::lyrics::LyricsAlternative {
            provider: "local".into(),
            sync_type: crate::lyrics::LyricsSyncType::Synced,
            format: "lrc".into(),
            lyrics: crate::lyrics::ParsedLyrics {
                lines: vec![crate::lyrics::LyricLine {
                    start_ms: 1250,
                    text: "歌詞".into(),
                    romanization: "kashi".into(),
                    translation: "Переклад".into(),
                    translations: BTreeMap::from([("uk".into(), "Переклад".into())]),
                    ..Default::default()
                }],
                ..Default::default()
            },

            ..Default::default()
        }],
    );

    let pending = catalog_candidates(&store, &BTreeMap::new());
    assert_eq!(pending.len(), 1);
    let (id, fingerprint, item) = &pending[0];
    assert_eq!(id, "yt://abcdefghijk");
    assert!(item.path.starts_with("yt://"));
    assert!(item.thumbnail_url.starts_with("https://"));
    assert!(item.lyrics_text.contains("歌詞"));
    assert!(item
        .lyrics_tracks
        .iter()
        .any(|layer| layer.kind == "romanization" && layer.text.contains("kashi")));
    assert!(item
        .lyrics_tracks
        .iter()
        .any(|layer| layer.kind == "translation" && layer.text.contains("Переклад")));
    let public_json = serde_json::to_string(item).unwrap();
    assert!(!public_json.contains("C:/Music"));
    assert!(!public_json.contains("audio"));

    let acknowledged = BTreeMap::from([(id.clone(), fingerprint.clone())]);
    assert!(catalog_candidates(&store, &acknowledged).is_empty());
    store.tracks[0].album = "Updated album".into();
    assert_eq!(catalog_candidates(&store, &acknowledged).len(), 1);
}

#[test]
fn imported_playlists_use_deployed_cloud_contract_and_keep_local_appearance() {
    let mut store = Store::default();
    let imported = crate::library_import::ImportedPlaylist {
        id: "youtube-PL1234567890".into(),
        name: "Imported".into(),
        tracks: vec![Track {
            path: "yt://abcdefghijk".into(),
            video_id: Some("abcdefghijk".into()),
            ..Default::default()
        }],
    };
    crate::library_import::apply(&mut store, &imported, None).unwrap();
    store.settings.home_layout = 4;
    store.settings.home_rotate = true;
    store.settings.lyrics_theme_css = "local style".into();
    let cloud = CloudLibrary::capture(&store, false);
    let value = serde_json::to_value(&cloud).unwrap();
    assert_eq!(value["playlists"][0]["tracks"][0], "yt://abcdefghijk");
    assert!(value["settings"].get("home_layout").is_none());
    assert!(value["settings"].get("lyrics_theme_css").is_none());
    let received: CloudLibrary = serde_json::from_value(value).unwrap();
    received.restore(&mut store);
    assert_eq!(store.settings.home_layout, 4);
    assert!(store.settings.home_rotate);
    assert_eq!(store.settings.lyrics_theme_css, "local style");
}
#[test]
fn cloud_snapshot_excludes_local_paths_and_credentials_and_preserves_settings() {
    let mut store = Store::default();
    let remote = Track {
        path: "yt://abcdefghijk".into(),
        video_id: Some("abcdefghijk".into()),
        title: "Saved song".into(),
        thumbnail_url: "C:/private/cover.jpg".into(),
        ..Track::default()
    };
    let local = Track {
        path: "C:/private/music/song.flac".into(),
        title: "Local song".into(),
        ..Track::default()
    };
    store.tracks = vec![remote.clone(), local.clone()];
    store
        .likes
        .extend([remote.path.clone(), local.path.clone()]);
    store.playlists.push(Playlist {
        id: "mixed".into(),
        name: "My playlist".into(),
        tracks: vec![remote.path.clone(), local.path.clone()],
        ..Default::default()
    });
    store.history = vec![
        History {
            track: remote.clone(),
            played_at: 123,
            play_count: 4,
            ..Default::default()
        },
        History {
            track: local.clone(),
            played_at: 124,
            play_count: 2,
            ..Default::default()
        },
    ];
    store
        .legacy
        .insert("password".into(), json!("private-password"));
    store.sources.push(crate::services::Source {
        id: "source".into(),
        kind: "folder".into(),
        path: "C:/private/music".into(),
    });
    store.settings.volume = 0.25;
    store.settings.lyrics_translation = true;
    let mut cloud = CloudLibrary::capture(&store, false);
    let text = serde_json::to_string(&cloud).unwrap();
    assert!(!text.contains("C:/private"));
    assert!(!text.contains("private-password"));
    assert_eq!(cloud.history.len(), 1);
    assert_eq!(cloud.history[0].play_count, 4);
    assert_eq!(cloud.settings.volume, 0.25);
    assert!(cloud.settings.lyrics_translation);
    cloud.likes.clear();
    cloud.settings.volume = 0.6;
    cloud.restore(&mut store);
    assert!(store.tracks.iter().any(|t| t.path == local.path));
    assert!(store.likes.contains(&local.path));
    assert!(!store.likes.contains(&remote.path));
    assert!(store.playlists[0].tracks.contains(&local.path));
    assert_eq!(store.settings.volume, 0.6);
    assert_eq!(store.history.len(), 2);
    assert!(store.legacy.contains_key("password"));
}

#[test]
fn recommendation_profile_is_private_and_restores_from_account_snapshot() {
    let mut local = Store::default();
    local.recommendations.profile_updated_at = 10;
    local
        .recommendations
        .track_weights
        .insert("yt://abcdefghijk".into(), 7);
    local
        .recommendations
        .track_weights
        .insert("C:/private/song.mp3".into(), 9);
    let captured = CloudLibrary::capture(&local, false);
    assert!(captured
        .recommendations
        .track_weights
        .contains_key("yt://abcdefghijk"));
    assert!(!captured
        .recommendations
        .track_weights
        .contains_key("C:/private/song.mp3"));
    assert!(!serde_json::to_string(&captured)
        .unwrap()
        .contains("C:/private"));

    let restored = CloudLibrary {
        recommendations: RecommendationModel {
            schema_version: 1,
            profile_updated_at: 20,
            updated_at: 30,
            personalized: true,
            track_weights: BTreeMap::from([("yt://abcdefghijk".into(), 42)]),
            artist_weights: BTreeMap::from([("artist".into(), 11)]),
            disliked_tracks: BTreeSet::from(["yt://lmnopqrstuv".into()]),
            tracks: vec![Track {
                path: "yt://lmnopqrstuv".into(),
                video_id: Some("lmnopqrstuv".into()),
                title: "Recommended".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
        ..Default::default()
    };
    restored.restore(&mut local);
    assert_eq!(local.recommendations.profile_updated_at, 20);
    assert_eq!(local.recommendations.track_weights["yt://abcdefghijk"], 42);
    assert!(local
        .recommendations
        .disliked_tracks
        .contains("yt://lmnopqrstuv"));
    assert_eq!(local.recommendations.tracks[0].title, "Recommended");
}

#[test]
fn tagged_local_files_sync_under_their_video_key() {
    let local = Track {
        path: "C:/private/music/song.mp3".into(),
        video_id: Some("abcdefghijk".into()),
        title: "Local song".into(),
        ..Default::default()
    };
    let mut store = Store {
        tracks: vec![local.clone()],
        ..Default::default()
    };
    store.likes.insert(local.path.clone());
    store.playlists.push(Playlist {
        id: "mix".into(),
        name: "Mix".into(),
        tracks: vec![local.path.clone()],
        ..Default::default()
    });
    store.history.push(History {
        track: local.clone(),
        played_at: 10,
        play_count: 3,
        ..Default::default()
    });
    store.offsets.insert(local.path.clone(), 500);
    store.lyrics_choices.insert(
        local.path.clone(),
        crate::services::LyricsChoice {
            provider: "auto".into(),
            format: "lrc".into(),
            sync_type: crate::lyrics::LyricsSyncType::Synced,
            fingerprint: "match".into(),
        },
    );
    let cloud = CloudLibrary::capture(&store, false);
    let text = serde_json::to_string(&cloud).unwrap();
    assert!(!text.contains("C:/private"));
    assert_eq!(cloud.tracks[0].path, "yt://abcdefghijk");
    assert_eq!(cloud.likes.iter().collect::<Vec<_>>(), ["yt://abcdefghijk"]);
    assert_eq!(cloud.playlists[0].tracks, ["yt://abcdefghijk"]);
    assert_eq!(cloud.history[0].track.path, "yt://abcdefghijk");
    assert_eq!(cloud.offsets["yt://abcdefghijk"], 500);
    assert!(cloud.lyrics_choices.contains_key("yt://abcdefghijk"));

    let mut restored = store.clone();
    cloud.restore(&mut restored);
    assert!(restored.tracks.iter().any(|t| t.path == local.path));
    assert!(restored.likes.contains("yt://abcdefghijk"));
    assert!(!restored.likes.contains(&local.path));
    assert_eq!(restored.playlists[0].tracks, ["yt://abcdefghijk"]);
    assert_eq!(restored.history.len(), 1);
    assert_eq!(restored.offsets["yt://abcdefghijk"], 500);
}

#[test]
fn api_url_cannot_embed_credentials_or_downgrade_https() {
    assert_eq!(
        base("https://example.test/api/v1/").unwrap(),
        "https://example.test/api/v1"
    );
    assert!(base("http://127.0.0.1:4879").is_ok());
    for bad in [
        "http://example.test",
        "https://user:pass@example.test",
        "https://example.test?token=secret",
        "javascript:alert(1)",
    ] {
        assert!(base(bad).is_err(), "{bad}");
    }
}

#[test]
fn batch_packing_avoids_undersized_tails_across_counts_and_bytes() {
    let make = |n: usize, size: usize| {
        (0..n)
            .map(|i| (size, format!("yt://song{i:07}"), format!("fp-{i}"), i))
            .collect::<Vec<_>>()
    };
    let split_55 = pack_batches(make(55, 500), "overflow").unwrap();
    assert_eq!(
        split_55.iter().map(Vec::len).collect::<Vec<_>>(),
        vec![45, 10]
    );
    let split_23_heavy = pack_batches(make(23, 50_000), "overflow").unwrap();
    assert_eq!(
        split_23_heavy.iter().map(Vec::len).collect::<Vec<_>>(),
        vec![13, 10]
    );
    let split_15_heavy = pack_batches(make(15, 75_000), "overflow").unwrap();
    assert_eq!(
        split_15_heavy.iter().map(Vec::len).collect::<Vec<_>>(),
        vec![11]
    );
    let split_10_too_heavy = pack_batches(make(10, 90_000), "overflow").unwrap();
    assert!(split_10_too_heavy.is_empty());
    assert!(pack_batches(make(1, 900_000), "overflow").is_err());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn analysis_batch_preserves_private_signals_and_catalog_strips_them() {
    use std::io::{Read, Write};
    let read_http = |listener: &std::net::TcpListener| -> (String, Value) {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut request = Vec::new();
        let end = loop {
            let mut bytes = [0; 4096];
            let size = stream.read(&mut bytes).unwrap();
            assert!(size > 0);
            request.extend_from_slice(&bytes[..size]);
            if let Some(end) = request.windows(4).position(|part| part == b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&request[..end]).to_ascii_lowercase();
                let size = headers
                    .lines()
                    .find_map(|line| {
                        line.strip_prefix("content-length:")?
                            .trim()
                            .parse::<usize>()
                            .ok()
                    })
                    .unwrap();
                if request.len() >= end + 4 + size {
                    break end;
                }
            }
        };
        let head = String::from_utf8_lossy(&request[..end]);
        let path = head
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .unwrap()
            .to_owned();
        let payload: Value = serde_json::from_slice(&request[end + 4..]).unwrap();
        let count = payload["items"].as_array().unwrap().len();
        let body = if path.contains("catalog") {
            format!(r#"{{"accepted":{count},"catalogVersion":2}}"#)
        } else {
            format!(r#"{{"accepted":{count},"batchVersion":1}}"#)
        };
        write!(
            stream,
            "HTTP/1.1 202 Accepted\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        (path, payload)
    };

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let api = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let first = read_http(&listener);
        let second = read_http(&listener);
        let third = read_http(&listener);
        (first, second, third)
    });

    let items = (0..55)
        .map(|i| {
            let path = format!("yt://song{i:07}");
            let track = CatalogImportTrack {
                path: path.clone(),
                title: format!("Song {i}"),
                artist: "Artist".into(),
                source_url: format!("https://music.youtube.com/watch?v=song{i:07}"),
                youtube_music_url: format!("https://music.youtube.com/watch?v=song{i:07}"),
                recording_type: "unknown".into(),
                signals: Some(CatalogUserSignals {
                    play_count: 3,
                    completion_count: 2,
                    skip_count: 1,
                    played_at: 999,
                    liked: true,
                    track_taste_score: 12,
                    artist_taste_score: 5,
                }),
                ..Default::default()
            };
            (path, format!("fp-{i}"), track)
        })
        .collect::<Vec<_>>();

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let session = Session {
        api,
        ..Default::default()
    };
    let Output::AnalysisQueued(ack, accepted, _, failure) = runtime
        .block_on(work(session.clone(), Action::AnalysisBatch(items.clone())))
        .unwrap()
    else {
        panic!("analysis queued expected")
    };
    assert!(failure.is_none(), "{failure:?}");
    assert_eq!(accepted, 55);
    assert_eq!(ack.len(), 55);

    let catalog_batch = items[..10]
        .iter()
        .map(|(id, fp, item)| (id.clone(), fp.clone(), item.clone(), true))
        .collect::<Vec<_>>();
    runtime
        .block_on(send_catalog_batch(&session, &catalog_batch))
        .unwrap();

    let ((p1, b1), (p2, b2), (p3, b3)) = server.join().unwrap();
    assert_eq!(p1, "/vey/analysis/batch");
    assert_eq!(p2, "/vey/analysis/batch");
    assert_eq!(p3, "/vey/catalog/import");
    assert_eq!(b1["items"].as_array().unwrap().len(), 45);
    assert_eq!(b2["items"].as_array().unwrap().len(), 10);
    assert!(b1["items"]
        .as_array()
        .unwrap()
        .iter()
        .chain(b2["items"].as_array().unwrap().iter())
        .all(|item| item["signals"]["playCount"] == 3 && item["signals"]["trackTasteScore"] == 12));
    assert!(b3["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|item| item.get("signals").is_none()));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn catalog_fragment_padding_leaves_room_when_part_is_near_limit() {
    use std::io::{Read, Write};
    let big_line = "x".repeat(790_000);
    let make_variant = |provider: &str| crate::lyrics::LyricsAlternative {
        provider: provider.into(),
        format: "plain".into(),
        sync_type: crate::lyrics::LyricsSyncType::Plain,
        lyrics: crate::lyrics::ParsedLyrics {
            lines: vec![crate::lyrics::LyricLine {
                text: big_line.clone(),
                ..Default::default()
            }],
            ..Default::default()
        },

        ..Default::default()
    };
    let big_item = CatalogImportTrack {
        path: "yt://bigsong0001".into(),
        title: "Big Song".into(),
        artist: "Artist".into(),
        source_url: "https://music.youtube.com/watch?v=bigsong0001".into(),
        youtube_music_url: "https://music.youtube.com/watch?v=bigsong0001".into(),
        recording_type: "unknown".into(),
        lyrics_variants: vec![make_variant("p1"), make_variant("p2")],
        ..Default::default()
    };
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let api = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let mut sizes = Vec::new();
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let end = loop {
                let mut bytes = [0; 4096];
                let size = stream.read(&mut bytes).unwrap();
                assert!(size > 0);
                request.extend_from_slice(&bytes[..size]);
                if let Some(end) = request.windows(4).position(|part| part == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&request[..end]).to_ascii_lowercase();
                    let size = headers
                        .lines()
                        .find_map(|line| {
                            line.strip_prefix("content-length:")?
                                .trim()
                                .parse::<usize>()
                                .ok()
                        })
                        .unwrap();
                    if request.len() >= end + 4 + size {
                        break end;
                    }
                }
            };
            let body_len = request.len() - (end + 4);
            assert!(body_len <= 880_000, "payload exceeded limit: {body_len}");
            let payload: Value = serde_json::from_slice(&request[end + 4..]).unwrap();
            let items = payload["items"].as_array().unwrap();
            assert_eq!(items.len(), 10);
            sizes.push(items.len());
            let body = r#"{"accepted":10,"catalogVersion":2}"#;
            write!(
                stream,
                "HTTP/1.1 202 Accepted\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
        sizes
    });

    let mut items = vec![("yt://bigsong0001".into(), "fp-big".into(), big_item)];
    for i in 0..9 {
        let path = format!("yt://pad{i:08}");
        items.push((
            path.clone(),
            format!("fp-{i}"),
            CatalogImportTrack {
                path,
                title: format!("Pad {i}"),
                artist: "Artist".into(),
                source_url: format!("https://music.youtube.com/watch?v=pad{i:08}"),
                youtube_music_url: format!("https://music.youtube.com/watch?v=pad{i:08}"),
                recording_type: "unknown".into(),
                ..Default::default()
            },
        ));
    }
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let Output::CatalogQueued(ack, accepted, failure) = runtime
        .block_on(work(
            Session {
                api,
                ..Default::default()
            },
            Action::CatalogImport(items),
        ))
        .unwrap()
    else {
        panic!("catalog output expected")
    };
    assert!(failure.is_none(), "{failure:?}");
    assert_eq!(accepted, 10);
    assert_eq!(ack.len(), 10);
    assert_eq!(server.join().unwrap(), vec![10, 10]);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn prepare_queues_catalog_and_analysis_before_history_mirror() {
    let mut store = Store::default();
    for i in 0..10 {
        let track = Track {
            path: format!("yt://prep{i:07}"),
            video_id: Some(format!("prep{i:07}")),
            title: format!("Song {i}"),
            artist: "Artist".into(),
            ..Default::default()
        };
        store.tracks.push(track.clone());
        store.history.push(History {
            track,
            play_count: 1,
            played_at: 100 + i as u64,
            ..Default::default()
        });
    }
    let snapshot = serde_json::to_string(&CloudLibrary::capture(&store, false)).unwrap();
    let mut session = Session {
        auto_sync: true,
        share_listening_history: true,
        revision: Some(1),
        ..Default::default()
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let Output::Prepared(action, ..) = runtime
        .block_on(work(
            session.clone(),
            Action::Prepare {
                store: store.clone(),
                last_snapshot: snapshot.clone(),
                verified: true,
                check_due: true,
                match_attempts: BTreeMap::new(),
                match_busy: false,
            },
        ))
        .unwrap()
    else {
        panic!("prepared expected")
    };
    assert!(matches!(action.as_deref(), Some(Action::CatalogImport(_))));

    session.catalog_uploaded = catalog_candidates(&store, &BTreeMap::new())
        .into_iter()
        .map(|(id, fp, _)| (id, fp))
        .collect();
    let Output::Prepared(action, ..) = runtime
        .block_on(work(
            session.clone(),
            Action::Prepare {
                store: store.clone(),
                last_snapshot: snapshot.clone(),
                verified: true,
                check_due: true,
                match_attempts: BTreeMap::new(),
                match_busy: false,
            },
        ))
        .unwrap()
    else {
        panic!("prepared expected")
    };
    assert!(matches!(action.as_deref(), Some(Action::AnalysisBatch(_))));

    session.analysis_uploaded = analysis_candidates(&store, &BTreeMap::new())
        .into_iter()
        .map(|(id, fp, _)| (id, fp))
        .collect();
    let Output::Prepared(action, ..) = runtime
        .block_on(work(
            session.clone(),
            Action::Prepare {
                store: store.clone(),
                last_snapshot: snapshot.clone(),
                verified: true,
                check_due: true,
                match_attempts: BTreeMap::new(),
                match_busy: false,
            },
        ))
        .unwrap()
    else {
        panic!("prepared expected")
    };
    assert!(matches!(action.as_deref(), Some(Action::HistoryBatch(_))));

    session.history_uploaded = history_candidates(&store, &BTreeMap::new())
        .into_iter()
        .map(|(id, fp, _)| (id, fp))
        .collect();
    session.server_model_version = 2;
    let Output::Prepared(action, ..) = runtime
        .block_on(work(
            session,
            Action::Prepare {
                store,
                last_snapshot: snapshot,
                verified: true,
                check_due: true,
                match_attempts: BTreeMap::new(),
                match_busy: false,
            },
        ))
        .unwrap()
    else {
        panic!("prepared expected")
    };
    assert!(matches!(action.as_deref(), Some(Action::FetchMiniModel)));
}

#[test]
fn cloud_history_capture_and_restore_dedupe_local_and_remote_twins() {
    let local = Track {
        path: "C:/music/song.flac".into(),
        video_id: Some("abcdefghijk".into()),
        title: "Song".into(),
        artist: "Artist".into(),
        duration_secs: 180.0,
        ..Default::default()
    };
    let remote = Track {
        path: "yt://abcdefghijk".into(),
        video_id: Some("abcdefghijk".into()),
        title: "Song".into(),
        artist: "Artist".into(),
        duration_secs: 180.0,
        ..Default::default()
    };
    let mut store = Store {
        tracks: vec![local.clone(), remote.clone()],
        history: vec![
            History {
                track: local.clone(),
                played_at: 200,
                play_count: 2,
                completion_count: 1,
                skip_count: 0,
            },
            History {
                track: remote.clone(),
                played_at: 100,
                play_count: 3,
                completion_count: 2,
                skip_count: 1,
            },
        ],
        ..Default::default()
    };
    let captured = CloudLibrary::capture(&store, false);
    assert_eq!(captured.history.len(), 1);
    assert_eq!(captured.history[0].track.path, "yt://abcdefghijk");
    assert_eq!(captured.history[0].played_at, 200);
    assert_eq!(captured.history[0].play_count, 5);
    assert_eq!(captured.history[0].completion_count, 3);
    assert_eq!(captured.history[0].skip_count, 1);

    // Restoring a cloud twin with a different timestamp must merge into the
    // local entry without duplicating it.
    store.history.truncate(1);
    let mut incoming = CloudLibrary::capture(&store, false);
    incoming.history[0].played_at = 350;
    incoming.history[0].play_count = 4;
    incoming.restore(&mut store);
    assert_eq!(store.history.len(), 1);
    assert_eq!(store.history[0].track.path, local.path);
    assert_eq!(store.history[0].played_at, 350);
    assert_eq!(store.history[0].play_count, 4);
}

#[test]
fn mini_model_features_and_server_update_refine_local_weights() {
    let track = Track {
        path: "yt://abcdefghijk".into(),
        video_id: Some("abcdefghijk".into()),
        title: "Song".into(),
        artist: "Artist".into(),
        duration_secs: 180.0,
        ..Default::default()
    };
    let mut store = Store {
        tracks: vec![track.clone()],
        history: vec![History {
            track,
            played_at: crate::services::now_ms(),
            play_count: 4,
            completion_count: 4,
            skip_count: 0,
        }],
        ..Default::default()
    };
    store.refresh_recommendation_signals();
    let baseline_weight = store.recommendations.track_weights["yt://abcdefghijk"];
    let analysis = analysis_candidates(&store, &BTreeMap::new());
    let mf = analysis[0].2.model_features.as_ref().unwrap();
    assert_eq!(mf.model_version, 0);
    assert!((mf.completion_rate - 1.0).abs() < 1e-5);
    assert!(mf.predicted_affinity > 0.5);

    let updated = json!({
        "modelVersion": 3,
        "updatedAt": 1234567,
        "trainedSamples": 24,
        "weights": {
            "play": 2.0,
            "completion": 4.0,
            "skip": 4.5,
            "like": 10.0,
            "dislike": 14.0,
            "recency": 1.5,
            "artistAffinity": 2.0,
            "consensus": 1.0,
            "bias": 0.5
        },
        "trackScores": { "yt://abcdefghijk": 6 },
        "artistScores": { "artist": 5 }
    });
    assert_eq!(apply_mini_model(&mut store, &updated), Some(3));
    assert_eq!(store.recommendations.model_version, 3);
    assert_eq!(store.recommendations.trained_samples, 24);
    assert!(store.recommendations.track_weights["yt://abcdefghijk"] > baseline_weight);
}
#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires isolated Miniflare fixture on 127.0.0.1:4879"]
fn native_client_worker_contract() {
    let api = std::env::var("VEY_FIXTURE_API").expect("set VEY_FIXTURE_API for isolated fixture");
    assert_eq!(api, "http://127.0.0.1:4879");
    let dir = std::env::current_dir()
        .unwrap()
        .join("target/account-contract");
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("VEY_DATA_DIR", &dir);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let initial = Session {
            api,
            auto_sync: true,
            ..Session::default()
        };
        let email = format!("rust-{}@example.test", crate::services::now_ms());
        let Output::Session(mut signed) = work(
            initial.clone(),
            Action::Login {
                email,
                password: "Fixture-only-password-123".into(),
                name: "Rust fixture".into(),
                register: true,
            },
        )
        .await
        .unwrap() else {
            panic!("session expected")
        };
        let Output::Device(device) = work(signed.clone(), Action::Device).await.unwrap() else {
            panic!("OAuth device expected")
        };
        let code = device["device_code"].as_str().unwrap().to_owned();
        assert!(matches!(
            work(signed.clone(), Action::Poll(code.clone()))
                .await
                .unwrap(),
            Output::Pending(0)
        ));
        request(
            &signed,
            "auth/device/approve",
            "POST",
            Some(json!({"user_code":device["user_code"]})),
        )
        .await
        .unwrap();
        tokio::time::sleep(Duration::from_millis(5200)).await;
        let Output::Session(oauth) = work(signed.clone(), Action::Poll(code)).await.unwrap() else {
            panic!("OAuth session expected")
        };
        assert_eq!(oauth.id, signed.id);
        work(oauth, Action::Logout).await.unwrap();
        let mut store = Store::default();
        let track = Track {
            path: "yt://abcdefghijk".into(),
            video_id: Some("abcdefghijk".into()),
            title: "Rust contract".into(),
            ..Track::default()
        };
        store.tracks.push(track.clone());
        store.likes.insert(track.path.clone());
        store.history.push(History {
            track: track.clone(),
            played_at: 1234,
            play_count: 7,
            ..Default::default()
        });
        store.lyrics_choices.insert(
            track.path.clone(),
            crate::services::LyricsChoice {
                provider: "fixture".into(),
                format: "lrc".into(),
                sync_type: crate::lyrics::LyricsSyncType::Synced,
                fingerprint: "a".repeat(40),
            },
        );
        let expected = CloudLibrary::capture(&store, false);
        let Output::Pushed(revision, _) = work(signed.clone(), Action::Push(expected.clone()))
            .await
            .unwrap()
        else {
            panic!("push expected")
        };
        signed.revision = Some(revision);
        let Output::Pulled(_, actual, _) = work(signed.clone(), Action::Pull).await.unwrap() else {
            panic!("pull expected")
        };
        assert_eq!(
            serde_json::to_value(&actual).unwrap(),
            serde_json::to_value(&expected).unwrap()
        );
        let file = dir.join("contract.mp3");
        let mut audio = vec![0u8; 5 * 1024 * 1024 + 2048];
        audio[..3].copy_from_slice(b"ID3");
        std::fs::write(&file, &audio).unwrap();
        assert!(upload_file(&signed, file.to_string_lossy().into())
            .await
            .is_err());
        let Output::Session(admin) = work(
            initial,
            Action::Login {
                email: "admin@example.test".into(),
                password: "Fixture-only-password-123".into(),
                name: String::new(),
                register: false,
            },
        )
        .await
        .unwrap() else {
            panic!("admin expected")
        };
        request(
            &admin,
            &format!("admin/entitlements/{}", signed.id),
            "PUT",
            Some(json!({"premium":true,"reason":"tester"})),
        )
        .await
        .unwrap();
        let Output::Uploaded(uploaded, _, _) = upload_file(&signed, file.to_string_lossy().into())
            .await
            .unwrap()
        else {
            panic!("upload expected")
        };
        let Output::Downloaded(_, path) = download_file(&signed, uploaded.clone()).await.unwrap()
        else {
            panic!("download expected")
        };
        assert_eq!(std::fs::read(&path).unwrap(), audio);
        request(&signed, &format!("files/{}", uploaded.id), "DELETE", None)
            .await
            .unwrap();
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(file).unwrap();
        work(signed.clone(), Action::Logout).await.unwrap();
        assert!(request(&signed, "account", "GET", None).await.is_err());
    });
}
