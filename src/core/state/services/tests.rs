use super::*;
#[test]
fn batched_catalog_merge_matches_sequential_updates_and_serializes_identically() {
    let make = |path: &str, title: &str| Track {
        path: path.into(),
        title: title.into(),
        ..Default::default()
    };
    let initial = vec![
        make("a", "old"),
        make("b", "keep"),
        make("a", "legacy duplicate"),
    ];
    let updates = vec![make("c", "first"), make("a", "updated"), make("c", "last")];
    let mut sequential = Store {
        tracks: initial.clone(),
        ..Default::default()
    };
    for track in updates.clone() {
        sequential.remember(track);
    }
    let mut batched = Store {
        tracks: initial,
        ..Default::default()
    };
    batched.remember_all(updates);
    assert_eq!(
        serde_json::to_value(&batched).unwrap(),
        serde_json::to_value(&sequential).unwrap()
    );
}
#[test]
fn indexed_playlist_preserves_order_repeats_and_first_catalog_match() {
    let make = |path: &str, title: &str| Track {
        path: path.into(),
        title: title.into(),
        ..Default::default()
    };
    let store = Store {
        tracks: vec![
            make("a", "first"),
            make("b", "second"),
            make("a", "duplicate"),
        ],
        playlists: vec![Playlist {
            id: "p".into(),
            name: "Test".into(),
            tracks: ["b", "missing", "a", "b"].map(str::to_string).to_vec(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let titles: Vec<_> = store
        .playlist_tracks("p")
        .into_iter()
        .map(|t| t.title)
        .collect();
    assert_eq!(titles, ["second", "first", "second"]);
    assert!(store.playlist_tracks("missing").is_empty());
}

#[test]
fn playlist_resolves_canonical_identity_to_local_track() {
    let local = Track {
        path: "C:/Music/song.flac".into(),
        video_id: Some("abcdefghijk".into()),
        title: "Same title".into(),
        ..Default::default()
    };
    let store = Store {
        tracks: vec![local.clone()],
        playlists: vec![Playlist {
            id: "p".into(),
            tracks: vec!["yt://abcdefghijk".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(store.playlist_tracks("p"), [local]);
}

#[test]
fn library_view_filters_and_sorts_without_collapsing_distinct_files() {
    let tracks = vec![
        Track {
            path: "a-present.mp3".into(),
            title: "Same".into(),
            artist: "Zulu".into(),
            album: "Beta".into(),
            duration_secs: 240.0,
            ..Default::default()
        },
        Track {
            path: "b-missing.mp3".into(),
            title: "Same".into(),
            artist: "Alpha".into(),
            album: "Alpha".into(),
            duration_secs: 120.0,
            ..Default::default()
        },
        Track {
            path: "yt://abcdefghijk".into(),
            title: "Remote".into(),
            artist: "Zulu".into(),
            album: "Gamma".into(),
            duration_secs: 180.0,
            video_id: Some("abcdefghijk".into()),
            ..Default::default()
        },
    ];
    let mut store = Store {
        tracks: tracks.clone(),
        ..Default::default()
    };
    let view = LibraryViewState {
        sort: LibrarySort::Artist,
        ..Default::default()
    };
    let sorted = view.apply(&store, &tracks, |track| track.path.contains("present"));
    assert_eq!(
        sorted
            .iter()
            .map(|track| track.path.as_str())
            .collect::<Vec<_>>(),
        ["b-missing.mp3", "yt://abcdefghijk", "a-present.mp3"]
    );

    let by_title = LibraryViewState {
        sort: LibrarySort::Title,
        ..Default::default()
    }
    .apply(&store, &tracks, |_| true);
    assert_eq!(
        by_title
            .iter()
            .map(|track| track.path.as_str())
            .collect::<Vec<_>>(),
        ["yt://abcdefghijk", "b-missing.mp3", "a-present.mp3"]
    );
    let by_album = LibraryViewState {
        sort: LibrarySort::Album,
        ..Default::default()
    }
    .apply(&store, &tracks, |_| true);
    assert_eq!(
        by_album
            .iter()
            .map(|track| track.path.as_str())
            .collect::<Vec<_>>(),
        ["b-missing.mp3", "a-present.mp3", "yt://abcdefghijk"]
    );
    let by_duration = LibraryViewState {
        sort: LibrarySort::Duration,
        ..Default::default()
    }
    .apply(&store, &tracks, |_| true);
    assert_eq!(
        by_duration
            .iter()
            .map(|track| track.path.as_str())
            .collect::<Vec<_>>(),
        ["b-missing.mp3", "yt://abcdefghijk", "a-present.mp3"]
    );
    let by_source = LibraryViewState {
        sort: LibrarySort::Source,
        ..Default::default()
    }
    .apply(&store, &tracks, |_| true);
    assert_eq!(
        by_source
            .iter()
            .map(|track| track.path.as_str())
            .collect::<Vec<_>>(),
        ["a-present.mp3", "b-missing.mp3", "yt://abcdefghijk"]
    );
    let matching_query = LibraryViewState {
        query: "same".into(),
        ..Default::default()
    }
    .apply(&store, &tracks, |_| true);
    assert_eq!(
        matching_query
            .iter()
            .map(|track| track.path.as_str())
            .collect::<Vec<_>>(),
        ["b-missing.mp3", "a-present.mp3"]
    );

    let missing = LibraryViewState {
        filter: LibraryFilter::Missing,
        ..Default::default()
    }
    .apply(&store, &tracks, |track| track.path.contains("present"));
    assert_eq!(
        missing
            .iter()
            .map(|track| track.path.as_str())
            .collect::<Vec<_>>(),
        ["b-missing.mp3"]
    );
    let local = LibraryViewState {
        filter: LibraryFilter::Local,
        ..Default::default()
    }
    .apply(&store, &tracks, |_| true);
    assert_eq!(local.len(), 2);
    store.likes.insert("yt://abcdefghijk".into());
    let liked = LibraryViewState {
        filter: LibraryFilter::Liked,
        ..Default::default()
    }
    .apply(&store, &tracks, |_| true);
    assert_eq!(
        liked
            .iter()
            .map(|track| track.path.as_str())
            .collect::<Vec<_>>(),
        ["yt://abcdefghijk"]
    );
    store
        .downloads
        .insert("yt://abcdefghijk".into(), "C:/download/remote.m4a".into());
    let downloaded = LibraryViewState {
        filter: LibraryFilter::Downloaded,
        ..Default::default()
    }
    .apply(&store, &tracks, |_| false);
    assert_eq!(
        downloaded
            .iter()
            .map(|track| track.path.as_str())
            .collect::<Vec<_>>(),
        ["yt://abcdefghijk"]
    );

    store.set_library_excluded(&tracks[0], true);
    let excluded = store.excluded_library_tracks();
    assert_eq!(
        excluded
            .iter()
            .map(|track| track.path.as_str())
            .collect::<Vec<_>>(),
        ["a-present.mp3"]
    );
    assert_eq!(store.library_tracks().len(), 2);
    assert!(LibraryViewState::default()
        .apply(&store, &[], |_| false)
        .is_empty());
}

#[test]
fn library_collections_normalize_metadata_and_keep_ambiguous_tracks_in_songs() {
    let tracks = vec![
        Track {
            path: "one.flac".into(),
            title: "One".into(),
            artist: "The Artist".into(),
            album: "Blue Room".into(),
            duration_secs: 120.0,
            ..Default::default()
        },
        Track {
            path: "two.flac".into(),
            title: "Two".into(),
            artist: " the   ARTIST ".into(),
            album: " blue room ".into(),
            duration_secs: 180.0,
            ..Default::default()
        },
        Track {
            path: "three.flac".into(),
            title: "Three".into(),
            artist: "Other Artist".into(),
            album: "Blue Room".into(),
            duration_secs: 200.0,
            ..Default::default()
        },
        Track {
            path: "untagged.flac".into(),
            title: "Unknown".into(),
            artist: "".into(),
            album: "".into(),
            ..Default::default()
        },
    ];
    let store = Store {
        tracks: tracks.clone(),
        ..Default::default()
    };
    let albums = LibraryViewState {
        category: LibraryCategory::Albums,
        ..Default::default()
    }
    .collections(&store, &tracks, |_| false);
    assert_eq!(
        albums.len(),
        2,
        "same album title by different artists stays separate"
    );
    assert!(albums.iter().any(|album| album.tracks.len() == 2));
    assert!(albums.iter().any(|album| album.tracks.len() == 1));
    assert!(albums.iter().all(|album| album.kind == "album"));

    let artists = LibraryViewState {
        category: LibraryCategory::Artists,
        ..Default::default()
    }
    .collections(&store, &tracks, |_| false);
    assert_eq!(artists.len(), 2);
    assert!(artists.iter().any(|artist| artist.tracks.len() == 2));
    assert!(LibraryViewState {
        category: LibraryCategory::Albums,
        ..Default::default()
    }
    .collections(&store, &tracks, |_| false)
    .iter()
    .all(|album| !album
        .tracks
        .iter()
        .any(|track| track.path == "untagged.flac")));
}

#[test]
fn recently_played_sort_and_download_category_use_existing_store_data() {
    let tracks = vec![
        Track {
            path: "older.mp3".into(),
            title: "Older".into(),
            artist: "A".into(),
            ..Default::default()
        },
        Track {
            path: "newer.mp3".into(),
            title: "Newer".into(),
            artist: "B".into(),
            ..Default::default()
        },
    ];
    let store = Store {
        tracks: tracks.clone(),
        history: vec![
            History {
                track: tracks[0].clone(),
                played_at: 10,
                ..Default::default()
            },
            History {
                track: tracks[1].clone(),
                played_at: 20,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let recently_played = LibraryViewState {
        sort: LibrarySort::RecentlyPlayed,
        ..Default::default()
    }
    .apply(&store, &tracks, |_| true);
    assert_eq!(recently_played[0].path, "newer.mp3");

    let downloads = LibraryViewState {
        category: LibraryCategory::Downloads,
        ..Default::default()
    }
    .apply(&store, &tracks, |track| track.path == "older.mp3");
    assert_eq!(
        downloads
            .iter()
            .map(|track| track.path.as_str())
            .collect::<Vec<_>>(),
        ["older.mp3"]
    );
    assert!(LibraryViewState {
        category: LibraryCategory::Downloads,
        ..Default::default()
    }
    .apply(&store, &[], |_| true)
    .is_empty());
}

#[test]
fn recent_sort_matches_local_aliases_without_merging_distinct_video_ids() {
    let remote = Track {
        path: "yt://abcdefghijk".into(),
        title: "Song".into(),
        artist: "Artist".into(),
        album: "Album A".into(),
        duration_secs: 180.0,
        ..Default::default()
    };
    let local = Track {
        path: "song.flac".into(),
        title: "Song".into(),
        artist: "Artist".into(),
        album: "Album A".into(),
        duration_secs: 180.0,
        ..Default::default()
    };
    let other = Track {
        path: "yt://12345678901".into(),
        title: "Song".into(),
        artist: "Artist".into(),
        album: "Album B".into(),
        duration_secs: 180.0,
        ..Default::default()
    };
    let tracks = vec![other.clone(), local.clone(), remote.clone()];
    let store = Store {
        tracks: tracks.clone(),
        history: vec![History {
            track: remote,
            played_at: 50,
            ..Default::default()
        }],
        ..Default::default()
    };
    let view = LibraryViewState {
        sort: LibrarySort::RecentlyPlayed,
        ..Default::default()
    };
    let sorted = view.apply(&store, &tracks, |_| true);
    assert_eq!(
        sorted
            .iter()
            .map(|track| track.path.as_str())
            .collect::<Vec<_>>(),
        ["song.flac", "yt://abcdefghijk", "yt://12345678901"]
    );

    let albums = LibraryViewState {
        category: LibraryCategory::Albums,
        sort: LibrarySort::RecentlyPlayed,
        ..Default::default()
    }
    .collections(&store, &tracks, |_| true);
    assert_eq!(
        albums
            .iter()
            .map(|album| album.title.as_str())
            .collect::<Vec<_>>(),
        ["Album A", "Album B"]
    );
    assert_eq!(
        albums
            .iter()
            .map(|album| album.last_played)
            .collect::<Vec<_>>(),
        [50, 0]
    );
}

#[test]
fn relinking_updates_saved_references_without_touching_the_file() {
    let old = Track {
        path: "C:/gone/old.mp3".into(),
        title: "Old title".into(),
        ..Default::default()
    };
    let replacement = Track {
        path: "D:/Music/new.mp3".into(),
        title: "New title".into(),
        ..Default::default()
    };
    let mut store = Store {
        tracks: vec![old.clone()],
        likes: [old.path.clone()].into_iter().collect(),
        playlists: vec![Playlist {
            id: "p".into(),
            tracks: vec![old.path.clone(), old.path.clone()],
            ..Default::default()
        }],
        history: vec![History {
            track: old.clone(),
            ..Default::default()
        }],
        downloads: [("yt://abcdefghijk".into(), old.path.clone())]
            .into_iter()
            .collect(),
        ..Default::default()
    };
    assert!(store.relink_local_path(&old.path, replacement.clone()));
    assert_eq!(store.tracks[0].path, replacement.path);
    assert!(store.likes.contains("yt://abcdefghijk"));
    assert_eq!(
        store.playlists[0].tracks,
        ["yt://abcdefghijk", "yt://abcdefghijk"]
    );
    assert_eq!(store.history[0].track.path, replacement.path);
    assert_eq!(store.downloads["yt://abcdefghijk"], replacement.path);
    assert!(store.is_liked(&replacement));
    assert_eq!(
        store.playlist_tracks("p"),
        [replacement.clone(), replacement]
    );
}
#[test]
fn source_roots_and_dedup() {
    assert_eq!(normalize_path(" C:\\\\ ".trim()), "C:/");
    assert_eq!(normalize_path("//server//share/"), "//server/share");
    assert_eq!(
        normalize_sources(vec![
            Source {
                id: "1".into(),
                kind: "folder".into(),
                path: "C:\\Music\\".into()
            },
            Source {
                id: "2".into(),
                kind: "folder".into(),
                path: "c:/music".into()
            }
        ])
        .len(),
        1
    );
}
#[test]
fn migration_never_copies_credentials_and_only_runs_once() {
    let mut s = Store::default();
    let n=s.migrate(r#"{"pvf:liked":"[\"a\"]","pvf:cfapi:jwt":"secret","SAPISID":"secret","pvf:lyrics:offset:a":"-250"}"#).unwrap();
    assert_eq!(n, 2);
    assert!(s.likes.contains("a"));
    assert_eq!(s.offsets["a"], -250);
    assert!(!serde_json::to_string(&s).unwrap().contains("secret"));
    assert!(s.migrate("{}").is_err());
}
#[test]
fn track_clip_identity_is_optional_and_backward_compatible() {
    let legacy: Track =
        serde_json::from_str(r#"{"path":"yt://audio-id","title":"Song","videoId":"audio-id"}"#)
            .unwrap();
    assert_eq!(legacy.video_id.as_deref(), Some("audio-id"));
    assert_eq!(legacy.clip_video_id, None);

    let paired = Track {
        clip_video_id: Some("clip-id".into()),
        ..legacy
    };
    let restored: Track = serde_json::from_str(&serde_json::to_string(&paired).unwrap()).unwrap();
    assert_eq!(restored.video_id.as_deref(), Some("audio-id"));
    assert_eq!(restored.clip_video_id.as_deref(), Some("clip-id"));
}

#[test]
fn library_keeps_local_files_and_saved_remote_songs_only() {
    let path = std::env::temp_dir().join(format!(
        "vey-library-{}-{}.mp3",
        std::process::id(),
        now_ms()
    ));
    std::fs::write(&path, b"audio").unwrap();
    let local_path = path.to_string_lossy().to_string();
    let remote = |id: &str, title: &str| Track {
        path: format!("yt://{id}"),
        video_id: Some(id.into()),
        title: title.into(),
        ..Default::default()
    };
    let mut store = Store {
        tracks: vec![
            remote("aaaaaaaaaaa", "Saved"),
            remote("bbbbbbbbbbb", "Search result"),
            remote("ccccccccccc", "Remote duplicate"),
            Track {
                path: local_path.clone(),
                video_id: Some("ccccccccccc".into()),
                title: "Local file".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    store.likes.insert("yt://aaaaaaaaaaa".into());
    store
        .downloads
        .insert("yt://ccccccccccc".into(), local_path.clone());
    let titles: Vec<_> = store
        .library_tracks()
        .into_iter()
        .map(|track| track.title)
        .collect();
    assert_eq!(titles, ["Local file", "Saved"]);
    let _ = std::fs::remove_file(path);
}

#[test]
fn library_download_projection_uses_scanned_tracks_without_disk_access() {
    let remote = Track {
        path: "yt://abcdefghijk".into(),
        title: "Remote".into(),
        ..Default::default()
    };
    let local = Track {
        path: "Z:/offline/song.mp3".into(),
        title: "Local".into(),
        ..Default::default()
    };
    let mut store = Store {
        tracks: vec![remote.clone()],
        ..Default::default()
    };
    store.likes.insert(remote.path.clone());
    store
        .downloads
        .insert(remote.path.clone(), local.path.clone());
    assert_eq!(store.library_tracks()[0].path, remote.path);
    store.tracks.push(local.clone());
    let tracks = store.library_tracks();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].path, local.path);
}

#[test]
fn identities_migrate_from_local_paths_to_video_keys() {
    let local = Track {
        path: "C:/Music/song.mp3".into(),
        video_id: Some("abcdefghijk".into()),
        title: "Song".into(),
        ..Default::default()
    };
    let mut store = Store {
        tracks: vec![local.clone()],
        ..Default::default()
    };
    store.likes.insert(local.path.clone());
    store.playlists.push(Playlist {
        id: "p".into(),
        name: "Mix".into(),
        tracks: vec![local.path.clone(), local.path.clone()],
        ..Default::default()
    });
    store.offsets.insert(local.path.clone(), 250);
    store.lyrics_choices.insert(
        local.path.clone(),
        LyricsChoice {
            provider: "auto".into(),
            format: "lrc".into(),
            sync_type: crate::lyrics::LyricsSyncType::Synced,
            fingerprint: "x".into(),
        },
    );
    store.migrate_identities();
    assert_eq!(store.likes.iter().collect::<Vec<_>>(), ["yt://abcdefghijk"]);
    assert_eq!(
        store.playlists[0].tracks,
        ["yt://abcdefghijk", "yt://abcdefghijk"]
    );
    assert_eq!(store.offsets["yt://abcdefghijk"], 250);
    assert!(store.lyrics_choices.contains_key("yt://abcdefghijk"));
    assert!(store.is_liked(&local));
    store.toggle_like_track(&local);
    assert!(!store.is_liked(&local));
}

#[test]
fn queue_repeat_and_end() {
    let mut q = Queue::default();
    let t = Track {
        path: "a".into(),
        ..Default::default()
    };
    assert!(q.select(vec![t], 2).is_none());
    q.select(vec![Track::default(), Track::default()], 0);
    assert!(q.advance(false, true).is_some());
    assert!(q.advance(false, true).is_none());
    q.repeat = "all".into();
    assert!(q.advance(false, true).is_some());
    assert_eq!(q.index, Some(0));
}

#[test]
fn queue_insert_remove_and_reorder_keep_the_current_track_selected() {
    let track = |path: &str| Track {
        path: path.into(),
        ..Default::default()
    };
    let mut queue = Queue::default();
    queue.append([track("a"), track("b")]);
    assert_eq!(queue.index, None);
    queue.insert_next([track("c")]);
    assert_eq!(
        queue
            .tracks
            .iter()
            .map(|item| item.path.as_str())
            .collect::<Vec<_>>(),
        ["c", "a", "b"]
    );
    assert_eq!(queue.select(queue.tracks.clone(), 1).unwrap().path, "a");
    assert!(queue.remove(1).is_none());
    assert_eq!(queue.remove(0).unwrap().path, "c");
    assert_eq!(queue.index, Some(0));
    assert!(queue.move_item(1, 0));
    assert_eq!(queue.index, Some(1));
    assert_eq!(queue.tracks[1].path, "a");
    queue.clear();
    assert!(queue.tracks.is_empty());
    assert_eq!(queue.index, None);
}

#[test]
fn playlist_rename_and_reorder_preserve_repeated_entries() {
    let mut store = Store {
        playlists: vec![Playlist {
            id: "p".into(),
            name: "Old name".into(),
            tracks: ["a", "b", "a"].map(str::to_string).to_vec(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(store.rename_playlist("p", "  New name  "));
    assert_eq!(store.playlists[0].name, "New name");
    assert!(!store.rename_playlist("p", "  "));
    assert!(store.move_playlist_track("p", 2, 0));
    assert_eq!(store.playlists[0].tracks, ["a", "a", "b"]);
    assert!(!store.move_playlist_track("p", 3, 0));
}

#[test]
fn store_v1_without_ephemeral_library_fields_still_loads() {
    let store: Store =
        serde_json::from_str(r#"{"version":1,"tracks":[],"likes":[],"playlists":[]}"#).unwrap();
    assert_eq!(store.version, 1);
    assert!(store.library_excluded.is_empty());
}

#[test]
fn history_compacts_events_while_playlists_preserve_repeats() {
    let mut s = Store::default();
    let t = Track {
        path: "a".into(),
        title: "Known song".into(),
        artist: "Known artist".into(),
        duration_secs: 180.0,
        ..Default::default()
    };
    s.record(&t);
    s.record(&t);
    assert_eq!(s.history.len(), 1);
    assert_eq!(s.history[0].play_count, 2);
    let id = s.create_playlist("Test").unwrap();
    s.playlist_add(&id, "a");
    s.playlist_add(&id, "a");
    assert_eq!(s.playlists[0].tracks.len(), 2);
}

#[test]
fn canonical_track_dedup_prefers_id_and_local_path() {
    let local = Track {
        path: "C:/music/song.mp3".into(),
        video_id: Some("abcdefghijk".into()),
        title: "Song".into(),
        artist: "Artist".into(),
        duration_secs: 180.0,
        ..Default::default()
    };
    let remote = Track {
        path: "yt://abcdefghijk".into(),
        video_id: Some("abcdefghijk".into()),
        title: "Song (Official Audio)".into(),
        thumbnail_url: "https://example.test/cover.jpg".into(),
        ..Default::default()
    };
    let unique = deduplicate_tracks([local.clone(), remote]);
    assert_eq!(unique.len(), 1);
    assert_eq!(unique[0].path, local.path);
    assert_eq!(unique[0].thumbnail_url, "https://example.test/cover.jpg");
    assert_eq!(unique[0].video_id.as_deref(), Some("abcdefghijk"));
}

#[test]
fn rescan_preserves_only_the_matching_recordings_links() {
    let saved = Track {
        path: "C:/music/song.mp3".into(),
        title: "Song".into(),
        artist: "Artist".into(),
        duration_secs: 180.0,
        video_id: Some("abcdefghijk".into()),
        clip_video_id: Some("clip0000001".into()),
        thumbnail_url: "https://example.test/art".into(),
        ..Default::default()
    };
    let scan = Track {
        video_id: None,
        clip_video_id: None,
        thumbnail_url: String::new(),
        ..saved.clone()
    };
    let merged = deduplicate_tracks([saved.clone(), scan.clone()]);
    assert_eq!(merged[0].video_id, saved.video_id);
    assert_eq!(merged[0].clip_video_id, saved.clip_video_id);
    assert_eq!(merged[0].thumbnail_url, saved.thumbnail_url);

    let changed = Track {
        title: "Different song".into(),
        ..scan.clone()
    };
    let replaced = deduplicate_tracks([saved.clone(), changed]);
    assert!(replaced[0].video_id.is_none());
    assert!(replaced[0].clip_video_id.is_none());

    let new_identity = Track {
        video_id: Some("other000001".into()),
        ..scan
    };
    let replaced = deduplicate_tracks([saved, new_identity]);
    assert_eq!(replaced[0].video_id.as_deref(), Some("other000001"));
    assert!(replaced[0].clip_video_id.is_none());
}

#[test]
fn metadata_fallback_pairs_local_and_web_when_one_id_is_missing() {
    let local = Track {
        path: "C:/music/song.mp3".into(),
        title: "A Song!".into(),
        artist: "The Artist".into(),
        duration_secs: 180.0,
        ..Default::default()
    };
    let matching = Track {
        path: "search-result".into(),
        video_id: Some("abcdefghijk".into()),
        clip_video_id: Some("clip0000001".into()),
        title: "a-song".into(),
        artist: "the artist".into(),
        duration_secs: 185.0,
        ..Default::default()
    };
    let merged = deduplicate_tracks([local.clone(), matching]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].path, local.path);
    assert_eq!(merged[0].video_id.as_deref(), Some("abcdefghijk"));
    assert_eq!(merged[0].clip_video_id.as_deref(), Some("clip0000001"));
    assert_eq!(merged[0].duration_secs, 180.0);

    let no_id_copy = Track {
        path: "C:/music/song-copy.mp3".into(),
        ..local.clone()
    };
    assert_eq!(deduplicate_tracks([local.clone(), no_id_copy]).len(), 1);

    let outside_tolerance = Track {
        path: "search-result".into(),
        video_id: Some("abcdefghijk".into()),
        title: "a-song".into(),
        artist: "the artist".into(),
        duration_secs: 186.0,
        ..Default::default()
    };
    assert_eq!(
        deduplicate_tracks([local.clone(), outside_tolerance]).len(),
        2
    );

    let identified_local = Track {
        video_id: Some("abcdefghijk".into()),
        ..local.clone()
    };
    let different_version = Track {
        path: "yt://lmnopqrstuv".into(),
        video_id: Some("lmnopqrstuv".into()),
        title: "A Song!".into(),
        artist: "The Artist".into(),
        duration_secs: 182.0,
        ..Default::default()
    };
    assert_eq!(
        deduplicate_tracks([identified_local, different_version]).len(),
        2
    );
}

#[test]
fn ambiguous_metadata_matches_are_not_collapsed() {
    let make = |path: &str, duration_secs| Track {
        path: path.into(),
        title: "Same song".into(),
        artist: "Same artist".into(),
        duration_secs,
        ..Default::default()
    };
    let local_a = make("C:/a.mp3", 180.0);
    let local_b = make("C:/b.mp3", 186.0);
    let web = make("yt://abcdefghijk", 183.0);
    assert_eq!(deduplicate_tracks([local_a, local_b, web]).len(), 3);
}

#[test]
fn history_uses_canonical_identity_and_keeps_feedback_counters() {
    let mut store = Store::default();
    let local = Track {
        path: "C:/music/song.mp3".into(),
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
    store.record(&local);
    store.record_completion(&local);
    store.record_skip(&local);
    store.record(&remote);
    assert_eq!(store.history.len(), 1);
    assert_eq!(store.history[0].play_count, 2);
    assert_eq!(store.history[0].completion_count, 1);
    assert_eq!(store.history[0].skip_count, 1);
    assert!(store
        .recommendations
        .track_weights
        .contains_key("yt://abcdefghijk"));
}

#[test]
fn migrate_identities_deduplicates_linked_history_and_hides_library_twins() {
    let unlinked_local = Track {
        path: "C:/music/song.flac".into(),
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
        duration_secs: 0.0,
        ..Default::default()
    };
    let mut store = Store {
        tracks: vec![
            Track {
                video_id: Some("abcdefghijk".into()),
                ..unlinked_local.clone()
            },
            remote.clone(),
        ],
        likes: BTreeSet::from([remote.path.clone()]),
        history: vec![
            History {
                track: unlinked_local,
                played_at: 100,
                play_count: 2,
                completion_count: 1,
                skip_count: 0,
            },
            History {
                track: remote,
                played_at: 200,
                play_count: 1,
                completion_count: 1,
                skip_count: 1,
            },
        ],
        ..Default::default()
    };
    store.migrate_identities();
    assert_eq!(store.history.len(), 1);
    assert_eq!(store.history[0].track.path, "C:/music/song.flac");
    assert_eq!(
        store.history[0].track.video_id.as_deref(),
        Some("abcdefghijk")
    );
    assert_eq!(store.history[0].played_at, 200);
    assert_eq!(store.history[0].play_count, 3);
    assert_eq!(store.history[0].completion_count, 2);
    assert_eq!(store.history[0].skip_count, 1);
    assert_eq!(store.library_tracks().len(), 1);
    assert_eq!(store.library_tracks()[0].path, "C:/music/song.flac");
}
