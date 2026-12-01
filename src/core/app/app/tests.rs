
use super::*;

#[test]
fn local_download_check_preserves_valid_files_and_reports_missing_mapping() {
    let path = std::env::temp_dir().join(format!(
        "vey-local-check-{}-{}.tmp",
        std::process::id(),
        crate::services::now_ms()
    ));
    std::fs::write(&path, b"fixture").unwrap();
    let valid = path.to_string_lossy().into_owned();
    let missing = format!("{valid}.missing");
    assert_eq!(
        inspect_local_download(Some(valid.clone()), Some(valid.clone())),
        (Some(valid.clone()), None)
    );
    assert_eq!(
        inspect_local_download(Some(missing.clone()), Some(missing.clone())),
        (None, Some(missing.clone()))
    );
    assert_eq!(
        inspect_local_download(Some(valid.clone()), Some(missing.clone())),
        (Some(valid), Some(missing))
    );
    std::fs::remove_file(path).unwrap();
}

fn track(path: &str) -> Track {
    Track {
        path: path.into(),
        ..Default::default()
    }
}

#[test]
fn priority_deduplication_and_reset_preserve_order() {
    let mut queue = ArtworkQueue::default();
    queue.push(&track("a"), false);
    queue.push(&track("b"), false);
    queue.push(&track("c"), false);
    queue.push(&track("c"), true);
    queue.push(&track("a"), false);
    assert_eq!(queue.pop().unwrap().path, "c");
    assert_eq!(queue.pop().unwrap().path, "a");
    queue.retain_paths(&Default::default());
    queue.push(&track("b"), true);
    assert_eq!(queue.pop().unwrap().path, "b");
    assert!(queue.pop().is_none());
}

#[test]
fn selected_cover_has_one_reserved_slot() {
    assert!(can_start_art(MAX_ART_IN_FLIGHT - 1, false));
    assert!(!can_start_art(MAX_ART_IN_FLIGHT, false));
    assert!(can_start_art(MAX_ART_IN_FLIGHT, true));
    assert!(!can_start_art(MAX_ART_IN_FLIGHT + 1, true));
}

#[test]
fn collection_jobs_coalesce_and_reject_stale_results() {
    let mut jobs = CollectionJobs::default();
    let first = jobs.request().unwrap();
    assert!(jobs.request().is_none());
    assert!(jobs.request().is_none());
    assert!(!jobs.finish(first));
    let latest = jobs.start_pending().unwrap();
    assert_eq!(latest, 3);
    assert!(jobs.finish(latest));
    assert!(jobs.start_pending().is_none());

    let before_navigation = jobs.request().unwrap();
    jobs.cancel();
    assert!(!jobs.finish(before_navigation));
    assert!(jobs.start_pending().is_none());
    let current = jobs.request().unwrap();
    assert!(jobs.finish(current));
}

#[test]
fn collection_projection_runs_on_worker_with_download_filter() {
    let tracks = vec![
        Track {
            path: "C:/music/one.flac".into(),
            title: "One".into(),
            artist: "Artist".into(),
            album: "Album A".into(),
            ..Default::default()
        },
        Track {
            path: "C:/music/two.flac".into(),
            title: "Two".into(),
            artist: "Artist".into(),
            album: "Album B".into(),
            ..Default::default()
        },
    ];
    let store = Store {
        downloads: [("yt://abcdefghijk".into(), "C:/music/one.flac".into())]
            .into_iter()
            .collect(),
        ..Default::default()
    };
    let view = LibraryViewState {
        category: LibraryCategory::Albums,
        filter: LibraryFilter::Downloaded,
        ..Default::default()
    };
    let rows = std::thread::spawn(move || {
        build_library_collections(view, store, tracks, Default::default())
    })
    .join()
    .expect("collection worker");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].title, "Album A");
}
