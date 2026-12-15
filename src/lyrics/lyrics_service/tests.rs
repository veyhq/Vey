use super::*;

#[test]
fn cached_kugou_supplement_respects_local_and_richer_lyrics() {
    let line = alternative("LRCLib", "[00:01.00]Line").unwrap();
    assert!(crate::vey_lrc_core::providers::should_supplement_kugou(&[
        line
    ]));
    let local = alternative("Власні слова", "[00:01.00]Mine").unwrap();
    assert!(!crate::vey_lrc_core::providers::should_supplement_kugou(&[
        local
    ]));
    let kugou = alternative("KuGou", "[00:01.00]Line").unwrap();
    assert!(!crate::vey_lrc_core::providers::should_supplement_kugou(&[
        kugou
    ]));
    let rich = alternative("qq", "[1000,2000]Hello(1000,1000)World(2000,1000)").unwrap();
    assert!(!crate::vey_lrc_core::providers::should_supplement_kugou(&[
        rich
    ]));
}

#[test]
fn query_for_track_extracts_metadata_and_video_id() {
    let track = Track {
        path: "yt://abcdefghijk".into(),
        title: " Song ".into(),
        artist: " Artist ".into(),
        album: " Album ".into(),
        duration_secs: 123.4,
        video_id: Some("abcdefghijk".into()),
        ..Default::default()
    };
    let query = query_for_track(&track);
    assert_eq!(query.title, "Song");
    assert_eq!(query.artist, "Artist");
    assert_eq!(query.album.as_deref(), Some("Album"));
    assert_eq!(query.duration_ms, Some(123_400));
    assert_eq!(query.video_id.as_deref(), Some("abcdefghijk"));
    assert!(query.full);
}

#[test]
fn vey_lrc_response_converts_preserves_provider_timing_and_metadata() {
    let ttml = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata"><body><div><p begin="1.000s" end="3.000s"><span begin="1.000s" end="2.000s">Hello</span> <span begin="2.000s" end="3.000s">world</span></p></div></body></tt>"#;
    let unison_alt = vey_lrc::one("unison", ttml, Some("Song"), Some("Artist"), None)
        .into_iter()
        .next()
        .unwrap();
    let lrclib_alt = vey_lrc::one(
        "lrclib",
        "[00:01.00]Hello world",
        Some("Song"),
        Some("Artist"),
        None,
    )
    .into_iter()
    .next()
    .unwrap();
    let mut providers = std::collections::BTreeMap::new();
    providers.insert("unison".into(), vec![unison_alt.clone()]);
    providers.insert("lrclib".into(), vec![lrclib_alt.clone()]);
    let response = vey_lrc::Response {
        query: vey_lrc::LyricsQuery::default(),
        meta: vey_lrc::TrackMeta {
            language: Some("en".into()),
            songwriters: vec!["Writer One".into()],
            ..Default::default()
        },
        priority_order: vec![
            vey_lrc::PriorityEntry {
                provider: "unison",
                sync_type: unison_alt.sync_type,
                priority: unison_alt.priority,
            },
            vey_lrc::PriorityEntry {
                provider: "lrclib",
                sync_type: lrclib_alt.sync_type,
                priority: lrclib_alt.priority,
            },
        ],
        providers,
        errors: vec![vey_lrc::ProviderError {
            provider: "kugou",
            message: "not found".into(),
        }],
    };

    let (found, errors) = convert_vey_lrc_response(&response, "auto");
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].provider, "Unison");
    assert_eq!(found[0].sync_type, LyricsSyncType::RichSync);
    assert_eq!(found[0].lyrics.language.as_deref(), Some("en"));
    assert_eq!(found[0].lyrics.songwriters, ["Writer One"]);
    assert_eq!(found[1].provider, "LRCLib");
    assert_eq!(found[1].sync_type, LyricsSyncType::Synced);
    assert_eq!(errors, ["KuGou: not found"]);

    let (only_lrclib, filtered_errors) = convert_vey_lrc_response(&response, "lrclib");
    assert_eq!(only_lrclib.len(), 1);
    assert_eq!(only_lrclib[0].provider, "LRCLib");
    assert!(filtered_errors.is_empty());
}

#[test]
fn partial_refresh_preserves_cached_sources_and_prefers_fresh_updates() {
    let old = alternative("qq", "[00:01.00]Original").unwrap();
    let lrclib = alternative("LRCLib", "[00:02.00]Fallback").unwrap();
    let merged = crate::vey_lrc_core::providers::merge_refreshed_alternatives(vec![lrclib], &[old]);
    assert!(merged
        .iter()
        .any(|alt| alt.provider == "qq" && alt.lyrics.lines[0].text == "Original"));
    assert!(merged.iter().any(|alt| alt.provider == "LRCLib"));
    let updated = alternative("qq", "[00:01.00]Updated").unwrap();
    let merged =
        crate::vey_lrc_core::providers::merge_refreshed_alternatives(vec![updated], &merged);
    let qq: Vec<_> = merged.iter().filter(|alt| alt.provider == "qq").collect();
    assert_eq!(qq.len(), 2);
    assert_eq!(qq[0].lyrics.lines[0].text, "Updated");
    assert_eq!(qq[1].lyrics.lines[0].text, "Original");
}

#[test]
fn parses_plain_and_timed_paste() {
    assert_eq!(parse("Hello\nWorld").lines.len(), 2);
    assert_eq!(parse("[00:02.00]Hello").lines[0].start_ms, 2000);
}

fn candidate(provider: &str, raw: &str, title: &str, artist: &str) -> LyricsAlternative {
    let mut alt = alternative(provider, raw).unwrap();
    alt.track_title = Some(title.into());
    alt.track_artist = Some(artist.into());
    alt
}

fn song_identity(has_video_id: bool) -> CandidateTrackIdentity {
    CandidateTrackIdentity {
        title: "Song".into(),
        artist: "Artist".into(),
        album: String::new(),
        has_video_id,
    }
}

const TEN_WORDS: &str = "[00:01.00]one two three four five six seven eight nine ten";

#[test]
fn integrate_ground_truth_priority() {
    let fresh = vec![
        candidate("KuGou", TEN_WORDS, "Song", "Artist"),
        candidate("YouTube Music", TEN_WORDS, "Song", "Artist"),
        candidate("LRCLib", TEN_WORDS, "Song", "Artist"),
    ];
    let out = integrate_candidates(&[], fresh, &song_identity(false));
    assert_eq!(out.len(), 3);
    assert!(out
        .iter()
        .all(|a| a.reference_provider.as_deref() == Some("YouTube Music")));
    let ground_truth = out.iter().find(|a| a.provider == "YouTube Music").unwrap();
    assert_eq!(ground_truth.word_accuracy, Some(100.0));
    assert_eq!(ground_truth.validation_grade.as_deref(), Some("excellent"));
}

#[test]
fn integrate_fallback_selection_without_ground_truth() {
    // KuGou (spec-named reliable fallback) outranks LRCLib.
    let fresh = vec![
        candidate("LRCLib", TEN_WORDS, "Song", "Artist"),
        candidate("KuGou", TEN_WORDS, "Song", "Artist"),
    ];
    let out = integrate_candidates(&[], fresh, &song_identity(false));
    assert!(out
        .iter()
        .all(|a| a.reference_provider.as_deref() == Some("KuGou")));

    // A Unison candidate for a video-id track is the YouTube proxy and
    // outranks KuGou, without being relabelled as YouTube Music.
    let fresh = vec![
        candidate("KuGou", TEN_WORDS, "Song", "Artist"),
        candidate("Unison", TEN_WORDS, "Song", "Artist"),
    ];
    let out = integrate_candidates(&[], fresh, &song_identity(true));
    assert!(out
        .iter()
        .all(|a| a.reference_provider.as_deref() == Some("Unison")));
}

#[test]
fn integrate_rejects_version_and_artist_mismatch() {
    let fresh = vec![
        candidate("YouTube Music", TEN_WORDS, "Song", "Artist"),
        candidate("KuGou", TEN_WORDS, "Song (Live)", "Artist"),
        candidate("LRCLib", TEN_WORDS, "Song", "Other Artist"),
        candidate("Binimum", TEN_WORDS, "Different Song", "Artist"),
        candidate("QQ Music", TEN_WORDS, "Song (Cover)", "Artist"),
    ];
    let out = integrate_candidates(&[], fresh, &song_identity(false));
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].provider, "YouTube Music");
}

#[test]
fn integrate_rejects_punctuation_only_candidate() {
    let fresh = vec![
        candidate("YouTube Music", TEN_WORDS, "Song", "Artist"),
        candidate("KuGou", "[00:01.00]!!! ??? ---", "Song", "Artist"),
        candidate("LRCLib", TEN_WORDS, "Song", "Artist"),
    ];
    let out = integrate_candidates(&[], fresh, &song_identity(false));
    let providers: Vec<_> = out.iter().map(|a| a.provider.as_str()).collect();
    assert_eq!(providers, ["YouTube Music", "LRCLib"]);
    // Wordless input alone never becomes a reference or passes through.
    let fresh = vec![candidate(
        "KuGou",
        "[00:01.00]!!! ??? ---",
        "Song",
        "Artist",
    )];
    assert!(integrate_candidates(&[], fresh, &song_identity(false)).is_empty());
}

#[test]
fn integrate_accepted_vs_rejected_and_timing_preserved() {
    let mut kugou = candidate(
        "KuGou",
        "[00:02.00]one two three four five six seven eight",
        "Song",
        "Artist",
    );
    kugou.source_url = Some("https://example.invalid/kugou".into());
    let fresh = vec![
        candidate("YouTube Music", TEN_WORDS, "Song", "Artist"),
        kugou,
        candidate(
            "LRCLib",
            "[00:01.00]alpha beta gamma delta epsilon zeta eta theta iota kappa",
            "Song",
            "Artist",
        ),
    ];
    let out = integrate_candidates(&[], fresh, &song_identity(false));
    let providers: Vec<_> = out.iter().map(|a| a.provider.as_str()).collect();
    assert_eq!(providers, ["YouTube Music", "KuGou"]);
    let accepted = &out[1];
    // 8/10 reference words reproduced: word accuracy exactly 80%.
    assert_eq!(accepted.word_accuracy, Some(80.0));
    assert_eq!(accepted.validation_grade.as_deref(), Some("acceptable"));
    assert_eq!(
        accepted.source_url.as_deref(),
        Some("https://example.invalid/kugou")
    );
    // Timing metadata is stored untouched; validation never reads it.
    assert_eq!(accepted.lyrics.lines[0].start_ms, 2000);
    assert_eq!(
        accepted.lyrics.lines[0].text,
        "one two three four five six seven eight"
    );
}

#[test]
fn integrate_duplicate_never_overwrites_existing() {
    let existing_alt = candidate(
        "KuGou",
        "[00:05.00]one two three four five",
        "Song",
        "Artist",
    );
    let existing = vec![existing_alt];
    let fresh = vec![
        candidate(
            "YouTube Music",
            "[00:01.00]one two three four five",
            "Song",
            "Artist",
        ),
        // Same provider + track identity + normalized text as existing.
        candidate(
            "KuGou",
            "[00:09.00]one two three four five",
            "Song",
            "Artist",
        ),
    ];
    let out = integrate_candidates(&existing, fresh, &song_identity(false));
    assert_eq!(out.len(), 2);
    // Existing entry first, unchanged (no fresh timing, no accuracy writes).
    assert_eq!(out[0].provider, "KuGou");
    assert_eq!(out[0].lyrics.lines[0].start_ms, 5000);
    assert_eq!(out[0].word_accuracy, None);
    assert_eq!(out[1].provider, "YouTube Music");
}

#[test]
fn integrate_dedups_existing_duplicates_keeping_richest() {
    // No suitable fresh reference (both mismatch identity), so the
    // no-reference path returns the existing list — but semantically
    // deduped: the synced KuGou twin beats its plain metadata-only twin.
    let plain_twin = candidate("KuGou", "one two three four five", "Song", "Artist");
    let synced_twin = candidate(
        "kugou",
        "[00:07.00]one two three four five",
        "Song",
        "Artist",
    );
    let existing = vec![plain_twin, synced_twin];
    let fresh = vec![
        candidate("Binimum", TEN_WORDS, "Song (Live)", "Artist"),
        candidate("QQ Music", TEN_WORDS, "Song", "Other Artist"),
    ];
    let out = integrate_candidates(&existing, fresh, &song_identity(false));
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].provider, "kugou");
    assert_eq!(out[0].lyrics.lines[0].start_ms, 7000);
    assert_eq!(out[0].word_accuracy, None);

    // With a reference: existing duplicates still collapse (richest kept)
    // and a fresh same-provider+text twin never overwrites the kept one.
    let existing = vec![
        candidate("KuGou", "one two three four five", "Song", "Artist"),
        candidate(
            "KuGou",
            "[00:07.00]one two three four five",
            "Song",
            "Artist",
        ),
    ];
    let fresh = vec![
        candidate(
            "YouTube Music",
            "[00:01.00]one two three four five",
            "Song",
            "Artist",
        ),
        candidate(
            "KuGou",
            "[00:09.00]one two three four five",
            "Song",
            "Artist",
        ),
    ];
    let out = integrate_candidates(&existing, fresh, &song_identity(false));
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].provider, "KuGou");
    assert_eq!(out[0].lyrics.lines[0].start_ms, 7000);
    assert_eq!(out[0].word_accuracy, None);
    assert_eq!(out[1].provider, "YouTube Music");
}

#[test]
fn integrate_all_fail_leaves_candidate_list_unchanged() {
    let existing = vec![candidate(
        "LRCLib",
        "[00:01.00]old words here",
        "Song",
        "Artist",
    )];
    let fresh = vec![
        candidate("KuGou", TEN_WORDS, "Song (Live)", "Artist"),
        candidate("Binimum", TEN_WORDS, "Song", "Other Artist"),
    ];
    let out = integrate_candidates(&existing, fresh, &song_identity(false));
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].provider, "LRCLib");
    assert_eq!(out[0].lyrics.lines[0].text, "old words here");
    assert_eq!(out[0].word_accuracy, None);
}

#[test]
fn integrate_no_reference_never_claims_verification() {
    let fresh = vec![
        candidate("KuGou", TEN_WORDS, "Song (Live)", "Artist"),
        candidate("LRCLib", TEN_WORDS, "Other", "Someone Else"),
    ];
    let out = integrate_candidates(&[], fresh, &song_identity(false));
    assert_eq!(out.len(), 2);
    assert!(out.iter().all(|a| a.word_accuracy.is_none()
        && a.sequence_similarity.is_none()
        && a.reference_provider.is_none()
        && a.validation_grade.as_deref() == Some("unverified")));
}

#[test]
fn extract_track_urls_distinguishes_urls_from_lyrics() {
    assert_eq!(extract_track_urls(""), None);
    assert_eq!(extract_track_urls("[00:01.00]Hello world"), None);
    assert_eq!(
        extract_track_urls("https://music.youtube.com/watch?v=KEfYI_jvk4s\nHello world"),
        None
    );
    assert_eq!(
        extract_track_urls(
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ\nhttps://youtu.be/lYBUbBu4W08\nhttps://music.youtube.com/watch?v=dQw4w9WgXcQ"
        ),
        Some(vec![
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ".to_owned(),
            "https://youtu.be/lYBUbBu4W08".to_owned(),
        ])
    );
    assert_eq!(
        extract_track_urls("https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT"),
        Some(vec![
            "https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT".to_owned()
        ])
    );
}

#[test]
fn integrate_isolates_malformed_candidate() {
    let mut broken = candidate("LRCLib", TEN_WORDS, "Song", "Artist");
    broken.lyrics.lines.clear();
    let fresh = vec![
        candidate("KuGou", TEN_WORDS, "Song", "Artist"),
        broken,
        candidate("YouTube Music", TEN_WORDS, "Song", "Artist"),
    ];
    let out = integrate_candidates(&[], fresh, &song_identity(false));
    let providers: Vec<_> = out.iter().map(|a| a.provider.as_str()).collect();
    assert_eq!(providers, ["KuGou", "YouTube Music"]);
}

#[test]
fn convert_carries_source_url_and_validation_provenance() {
    let mut item = vey_lrc::one(
        "kugou",
        "[00:01.00]Hello world",
        Some("Song"),
        Some("Artist"),
        None,
    )
    .into_iter()
    .next()
    .unwrap();
    item.source_url = "https://example.invalid/kugou/1".into();
    item.metadata
        .insert("word_accuracy".into(), serde_json::json!(88.5));
    item.metadata
        .insert("sequence_similarity".into(), serde_json::json!(91.25));
    item.metadata.insert(
        "reference_provider".into(),
        serde_json::Value::String("youtube music".into()),
    );
    item.metadata.insert(
        "validation_grade".into(),
        serde_json::Value::String("acceptable".into()),
    );
    let converted = convert_vey_lrc_alternative(&item, None).unwrap();
    assert_eq!(
        converted.source_url.as_deref(),
        Some("https://example.invalid/kugou/1")
    );
    assert_eq!(converted.word_accuracy, Some(88.5));
    assert_eq!(converted.sequence_similarity, Some(91.25));
    assert_eq!(
        converted.reference_provider.as_deref(),
        Some("youtube music")
    );
    assert_eq!(converted.validation_grade.as_deref(), Some("acceptable"));
    assert_eq!(converted.track_title.as_deref(), Some("Song"));
    assert_eq!(converted.track_artist.as_deref(), Some("Artist"));
}

#[test]
fn convert_unison_carries_submitter_and_song_page_links() {
    let mut item = vey_lrc::one(
        "unison",
        "[00:01.00]Hello world",
        Some("Song"),
        Some("Artist"),
        None,
    )
    .into_iter()
    .next()
    .unwrap();
    item.source_url = "https://unison.betterlyrics.org/lyrics?v=abc123XYZ-_".into();
    item.metadata.insert(
        "submitter".into(),
        serde_json::json!({"displayName": "boidu", "keyId": "deadbeef42"}),
    );
    item.metadata
        .insert("videoId".into(), serde_json::json!("abc123XYZ-_"));
    let converted = convert_vey_lrc_alternative(&item, None).unwrap();
    assert_eq!(converted.submitter.as_deref(), Some("boidu"));
    assert_eq!(
        converted.submitter_url.as_deref(),
        Some("https://unison.betterlyrics.org/curator/deadbeef42")
    );
    assert_eq!(
        converted.source_url.as_deref(),
        Some("https://unison.betterlyrics.org/song/abc123XYZ-_")
    );
}
