
use super::*;
#[test]
fn connected_home_is_ephemeral_and_supplements_public_catalog() {
    let personal = Section {
        key: "youtube-personal".into(),
        title: "Personal".into(),
        kind: "song".into(),
        items: vec![Item::song(&Track {
            path: "yt://abcdefghijk".into(),
            title: "Private feed".into(),
            ..Default::default()
        })],
        ..Default::default()
    };
    let public = Section {
        key: "public-feed".into(),
        title: "Public".into(),
        kind: "song".into(),
        items: vec![Item::song(&Track {
            path: "yt://12345678901".into(),
            title: "Public song".into(),
            ..Default::default()
        })],
        ..Default::default()
    };
    let store = Store {
        personalized_home_catalog: Catalog {
            updated_at: 1,
            sections: vec![personal],
        },
        home_catalog: Catalog {
            updated_at: 1,
            sections: vec![public],
        },
        ..Default::default()
    };
    let sections = compose(&store);
    let personal_index = sections
        .iter()
        .position(|section| section.key == "youtube-personal")
        .unwrap();
    let public_index = sections
        .iter()
        .position(|section| section.key == "public-feed")
        .unwrap();
    assert!(public_index < personal_index);
    let encoded = serde_json::to_string(&store).unwrap();
    assert!(!encoded.contains("Private feed"));
    assert!(encoded.contains("Public song"));
    let restored: Store = serde_json::from_str(&encoded).unwrap();
    assert!(restored.personalized_home_catalog.sections.is_empty());
}
#[test]
fn local_album_fallback_opens_only_its_tracks_and_keeps_existing_metadata() {
    let mut store = Store::default();
    store.tracks = vec![
        Track {
            path: "a.mp3".into(),
            title: "First".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            ..Default::default()
        },
        Track {
            path: "b.mp3".into(),
            title: "Second".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            ..Default::default()
        },
        Track {
            path: "c.mp3".into(),
            title: "Other".into(),
            artist: "Other artist".into(),
            album: "Other album".into(),
            ..Default::default()
        },
    ];
    let sections = compose(&store);
    let album = sections.iter().find(|s| s.kind == "album").unwrap().items[0].clone();
    assert_eq!(
        album
            .local_collection(&store)
            .unwrap()
            .iter()
            .map(|t| t.path.as_str())
            .collect::<Vec<_>>(),
        ["a.mp3", "b.mp3"]
    );
    let tracks = album.collection_tracks(vec![Track::default(), store.tracks[2].clone()]);
    assert_eq!(tracks[0].album, "Album");
    assert_eq!(tracks[0].artist, "Artist");
    assert_eq!(tracks[1].album, "Other album");
    assert_eq!(tracks[1].artist, "Other artist");
}
#[test]
fn mixed_home_preserves_album_artist_playlist_and_wide_video_targets() {
    let tile = |id: &str| serde_json::json!({"musicTwoRowItemRenderer":{"title":{"runs":[{"text":id}]},"subtitle":{"runs":[{"text":"Artist"}]},"navigationEndpoint":{"browseEndpoint":{"browseId":id}},"thumbnailRenderer":{"musicThumbnailRenderer":{"thumbnail":{"thumbnails":[{"url":"https://example.test/cover.jpg","width":200,"height":200}]}}}}});
    let video = serde_json::json!({"musicTwoRowItemRenderer":{"title":{"runs":[{"text":"Video"}]},"navigationEndpoint":{"watchEndpoint":{"videoId":"abcdefghijk"}},"thumbnailRenderer":{"musicThumbnailRenderer":{"thumbnail":{"thumbnails":[{"url":"https://example.test/video.jpg","width":480,"height":270}]}}}}});
    let catalog = parse(
        &serde_json::json!({"musicCarouselShelfRenderer":{"header":{"musicCarouselShelfBasicHeaderRenderer":{"title":{"runs":[{"text":"For you"}]}}},"contents":[tile("MPREalbum"),tile("UCartist"),tile("VLplaylist"),video]}}),
    );
    assert_eq!(
        catalog
            .sections
            .iter()
            .map(|s| s.kind.as_str())
            .collect::<Vec<_>>(),
        ["album", "artist", "playlist", "video"]
    );
    assert_eq!(catalog.sections[0].items[0].browse_id, "MPREalbum");
    assert!(catalog.sections[0].items[0].track().is_none());
    assert_eq!(
        catalog.sections[3].items[0]
            .track()
            .unwrap()
            .clip_video_id
            .as_deref(),
        Some("abcdefghijk")
    );
}
#[test]
fn empty_catalog_never_creates_empty_shelves() {
    assert!(parse(&serde_json::json!({"contents":[]}))
        .sections
        .is_empty());
    assert!(compose(&Store::default()).is_empty());
}

#[test]
fn home_deduplicates_incomplete_local_tracks_without_merging_distinct_versions() {
    let local = Track {
        path: "local.mp3".into(),
        title: "Same song".into(),
        duration_secs: 104.0,
        ..Default::default()
    };
    let remote = Track {
        path: "yt://abcdefghijk".into(),
        title: "Same song".into(),
        artist: "Artist".into(),
        duration_secs: 104.0,
        ..Default::default()
    };
    let result = home_tracks(&Store::default(), [local.clone(), remote.clone()]);
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].path, "local.mp3");
    assert_eq!(result[0].artist, "Artist");
    assert_eq!(result[0].video_id.as_deref(), Some("abcdefghijk"));
    let local_full = Track {
        artist: "Artist".into(),
        ..local.clone()
    };
    let remote_incomplete = Track {
        artist: "".into(),
        thumbnail_url: "https://example.test/art".into(),
        ..remote.clone()
    };
    let result = home_tracks(&Store::default(), [remote_incomplete, local_full]);
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].path, "local.mp3");
    assert_eq!(result[0].video_id.as_deref(), Some("abcdefghijk"));
    assert_eq!(result[0].thumbnail_url, "https://example.test/art");
    let another = Track {
        path: "yt://lmnopqrstuv".into(),
        artist: "Other artist".into(),
        ..remote.clone()
    };
    assert_eq!(
        home_tracks(&Store::default(), [local.clone(), remote.clone(), another]).len(),
        3
    );
    let different_id = Track {
        path: "yt://lmnopqrstuv".into(),
        video_id: Some("lmnopqrstuv".into()),
        artist: "".into(),
        ..local
    };
    assert_eq!(
        home_tracks(&Store::default(), [different_id, remote]).len(),
        2
    );
}
