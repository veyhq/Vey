use super::*;
#[cfg(target_os = "windows")]
pub(super) fn challenge_bounds(ui: &MainWindow) -> Option<wry::Rect> {
    use wry::dpi::{LogicalPosition, LogicalSize};

    let x = ui.get_lyrics_auth_x();
    let y = ui.get_lyrics_auth_y();
    let width = ui.get_lyrics_auth_width();
    let height = ui.get_lyrics_auth_height();
    if ![x, y, width, height].into_iter().all(f32::is_finite) || width < 300.0 || height < 280.0 {
        return None;
    }
    Some(wry::Rect {
        position: LogicalPosition::new(x.max(0.0) as f64, y.max(0.0) as f64).into(),
        size: LogicalSize::new(width as f64, height as f64).into(),
    })
}

#[cfg(target_os = "windows")]
pub(super) fn open_embedded_challenge(ui: &MainWindow, app: &mut App) -> Result<(), String> {
    use wry::WebViewBuilder;

    let bounds = challenge_bounds(ui).ok_or("Не вдалося визначити область слів пісні")?;
    let page = crate::challenge::start_embedded_page()?;
    let url = page.url().to_owned();
    let allowed_url = url.clone();
    let tx = app.tx.clone();
    let builder = WebViewBuilder::new()
        .with_url(&url)
        .with_bounds(bounds)
        .with_background_color((8, 8, 12, 255))
        .with_focused(true)
        .with_navigation_handler(move |target| target == allowed_url)
        .with_ipc_handler(move |request| {
            if request.uri().to_string() != url {
                return;
            }
            if let Some(signal) = crate::challenge::parse_embedded_message(request.body()) {
                let _ = tx.send(Event::ChallengeIpc(signal));
            }
        });
    let host = ui.window().window_handle();
    let webview = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        builder.build_as_child(&host)
    }))
    .map_err(|_| "Вбудоване вікно WebView не запустилося".to_string())?
    .map_err(|error| error.to_string())?;

    app.embedded_challenge = Some(EmbeddedChallenge {
        webview,
        _page: page,
        bounds,
        deadline: Instant::now() + Duration::from_secs(120),
    });
    ui.set_lyrics_auth_loading(false);
    ui.set_jwt_status("Пройдіть перевірку у вікні над текстом пісні".into());
    Ok(())
}

pub(super) fn start_system_challenge(rt: Arc<Runtime>, tx: mpsc::Sender<Event>) {
    rt.spawn(async move {
        let result = match crate::challenge::acquire().await {
            Ok(token) => {
                let mut jwt = ls::JwtCache::load();
                jwt.exchange(token).await.map(|_| jwt)
            }
            Err(error) => Err(error),
        };
        let _ = tx.send(Event::Jwt(result));
    });
}
pub(super) fn model<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(rows)))
}
pub(super) fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}
pub(super) fn apply_settings(w: &MainWindow, a: &App) {
    let s = &a.store.settings;
    crate::preferences::apply(w, s);
    w.set_volume(s.volume);
    w.set_color_mode(s.color_mode.as_str().into());
    w.set_color_hue(s.color_hue as f32);
    w.set_rate(s.rate);
    w.set_shuffle(s.shuffle);
    w.set_repeat_mode(s.repeat.clone().into());
    w.set_art_mode(s.art_mode.clone().into());
    w.set_lyrics_provider(s.lyrics_provider.clone().into());
    w.set_lyrics_stage(s.lyrics_stage);
    let _ = a.audio.volume(s.volume);
    let _ = a.audio.rate(s.rate);
}
pub(super) fn persist(_w: &MainWindow, a: &App) {
    a.store_revision.set(a.store_revision.get().wrapping_add(1));
    if !a.snapshot && a.save_due.get().is_none() {
        // Coalesce settings bursts before cloning the store, without disk IO.
        a.save_due
            .set(Some(Instant::now() + Duration::from_millis(200)));
    }
}

pub(super) fn art_keys(a: &App, t: &Track) -> Vec<String> {
    let mut keys = vec![t.path.clone()];
    let identity = a.store.identity_key(t);
    if !keys.contains(&identity) {
        keys.push(identity.clone());
    }
    if let Some(local) = local_file(a, t) {
        if !keys.contains(&local) {
            keys.push(local);
        }
    }
    keys
}
pub(super) fn art_image(a: &App, t: &Track) -> slint::Image {
    art_keys(a, t)
        .into_iter()
        .find_map(|key| a.art.get(&key).cloned())
        .unwrap_or_default()
}
/// Path to a cached cover for the Android media notification. Empty when the
/// artwork is still remote, which simply leaves the notification text-only.
#[cfg(target_os = "android")]
pub(super) fn android_art_path(a: &App, t: &Track) -> String {
    for key in art_keys(a, t) {
        let primary = crate::artwork::cache_path(&key);
        let downloaded = primary.with_extension("cache.png");
        for path in [primary, downloaded] {
            if path.is_file() {
                return path.to_string_lossy().to_string();
            }
        }
    }
    String::new()
}
pub(super) fn row_art_image(a: &App, track: &Track) -> slint::Image {
    a.art
        .get(&track.path)
        .cloned()
        .or_else(|| track_video_id(track).and_then(|id| a.art.get(&format!("yt://{id}")).cloned()))
        .unwrap_or_default()
}
pub(super) fn row(a: &App, t: &Track, local_paths: &std::collections::HashSet<String>) -> TrackRow {
    let local_key = normalize_path(&t.path);
    let local = !crate::services::key_is_remote(&t.path);
    let downloaded = a.store.downloads.contains_key(&t.path) || local_paths.contains(&local_key);
    TrackRow {
        title: t.title.clone().into(),
        artist: t.artist.clone().into(),
        album: t.album.clone().into(),
        duration: fmt_time(t.duration_secs).into(),
        path: t.path.clone().into(),
        art: row_art_image(a, t),
        liked: a.store.is_liked(t),
        downloaded,
        downloading: a.download_pending.contains(&t.path),
        download_progress: a.download_progress.get(&t.path).copied().unwrap_or(-1),
        selected: !a.library_view.selected.is_empty()
            && a.library_view.selected.contains(&a.store.identity_key(t)),
        missing: local && !downloaded,
    }
}
pub(super) fn is_downloaded(a: &App, path: &str) -> bool {
    a.local_paths.contains(&normalize_path(path))
        || a.store.downloads.contains_key(path)
        || a.store
            .downloads
            .values()
            .any(|p| normalize_path(p) == normalize_path(path))
}
pub(super) fn is_downloaded_in(
    a: &App,
    local_paths: &std::collections::HashSet<String>,
    path: &str,
) -> bool {
    a.store.downloads.contains_key(path) || local_paths.contains(&normalize_path(path))
}
pub(super) fn local_file(a: &App, track: &Track) -> Option<String> {
    let key = a.store.identity_key(track);
    a.store
        .downloads
        .get(&track.path)
        .or_else(|| a.store.downloads.get(&key))
        .cloned()
        .or_else(|| (!crate::services::key_is_remote(&track.path)).then(|| track.path.clone()))
}
/// Deliver one completed cover to its retained rows without rebuilding pages.
pub(super) fn refresh_media_art_row(w: &MainWindow, a: &App, path: &str) {
    if let Some(art) = a.art.get(path) {
        crate::track_model::update_path(w, path, |row| row.art = art.clone());
    }
}

/// Update one retained row after a cover or download event. Background work
/// can produce many small events; never rescan every mounted page for each one.
pub(super) fn refresh_media_row(w: &MainWindow, a: &App, path: &str) {
    let downloaded = is_downloaded(a, path);
    let downloading = a.download_pending.contains(path);
    let progress = a.download_progress.get(path).copied().unwrap_or(-1);
    let art = a.art.get(path).cloned();
    crate::track_model::update_path(w, path, |row| {
        row.downloaded = downloaded;
        row.downloading = downloading;
        row.download_progress = progress;
        if let Some(art) = &art {
            row.art = art.clone();
        }
    });
    if a.current.as_ref().is_some_and(|track| track.path == path) {
        w.set_current_downloaded(downloaded);
        w.set_current_downloading(downloading);
        w.set_current_download_progress(progress);
        if let Some(track) = a.current.as_ref() {
            w.set_current_local(local_file(a, track).is_some());
        }
    }
}

pub(super) fn build_library_collections(
    view: LibraryViewState,
    store: Store,
    library: Vec<Track>,
    local_paths: std::collections::HashSet<String>,
) -> Vec<LibraryCollection> {
    let source = if view.filter == LibraryFilter::Excluded {
        store.excluded_library_tracks()
    } else {
        library
    };
    let downloaded_paths: std::collections::HashSet<_> = store
        .downloads
        .values()
        .map(|path| normalize_path(path))
        .collect();
    view.collections(&store, &source, |track| {
        let path = normalize_path(&track.path);
        local_paths.contains(&path)
            || store.downloads.contains_key(&track.path)
            || downloaded_paths.contains(&path)
    })
}

pub(super) fn start_collection_job(a: &mut App, generation: u64) {
    let view = LibraryViewState {
        query: a.library_view.query.clone(),
        filter: a.library_view.filter,
        sort: a.library_view.sort,
        category: a.library_view.category,
        selected: Default::default(),
    };
    let needs_catalog =
        view.filter == LibraryFilter::Excluded || view.category == LibraryCategory::Playlists;
    // Snapshot only the data used by collection projection. No Slint object
    // crosses the worker boundary, and lyrics/art caches are not cloned.
    let store = Store {
        tracks: if needs_catalog {
            a.store.tracks.clone()
        } else {
            Vec::new()
        },
        likes: a.store.likes.clone(),
        playlists: a.store.playlists.clone(),
        history: a.store.history.clone(),
        downloads: a.store.downloads.clone(),
        library_excluded: a.store.library_excluded.clone(),
        ..Store::default()
    };
    let library = if view.filter == LibraryFilter::Excluded {
        Vec::new()
    } else {
        a.library.clone()
    };
    let local_paths = a.local_paths.clone();
    let tx = a.tx.clone();
    a.rt.spawn_blocking(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            build_library_collections(view, store, library, local_paths)
        }))
        .map_err(|_| "Не вдалося підготувати колекції медіатеки.".to_string());
        let _ = tx.send(Event::LibraryCollections(generation, result));
    });
}

pub(super) fn refresh(w: &MainWindow, a: &mut App) {
    w.set_home_revision(w.get_home_revision().wrapping_add(1));
    // Build the local-file reverse lookup once, rather than once per row.
    let mut local_paths = a.local_paths.clone();
    local_paths.extend(a.store.downloads.values().map(|p| normalize_path(p)));
    let view = w.get_active_view().to_string();
    a.visible = match view.as_str() {
        "home" => {
            if a.store.history.is_empty() {
                a.library.clone()
            } else {
                a.store.history.iter().map(|h| h.track.clone()).collect()
            }
        }
        "library" => {
            if matches!(
                a.library_view.category,
                LibraryCategory::Albums | LibraryCategory::Artists | LibraryCategory::Playlists
            ) {
                Vec::new()
            } else {
                let source = if a.library_view.filter == LibraryFilter::Excluded {
                    a.store.excluded_library_tracks()
                } else {
                    a.library.clone()
                };
                a.library_view.apply(&a.store, &source, |track| {
                    is_downloaded_in(a, &local_paths, &track.path)
                })
            }
        }
        "liked" => a
            .store
            .library_tracks()
            .into_iter()
            .filter(|t| a.store.is_liked(t))
            .collect(),
        "playlists" => Vec::new(),
        "playlist" => a.store.playlist_tracks(&a.playlist),
        "queue" => a.queue.tracks.clone(),
        _ => a.visible.clone(),
    };
    if !a.snapshot {
        // Keep queued covers for this page. Repeated refreshes (likes,
        // downloads, sorting) must not restart the visible artwork backlog.
        // Drop queued work for tracks that are no longer part of the view.
        let mut artwork_paths: std::collections::HashSet<String> =
            a.visible.iter().map(|track| track.path.clone()).collect();
        if view == "home" {
            artwork_paths.extend(
                a.home_recommendations
                    .iter()
                    .map(|track| track.path.clone()),
            );
        }
        if let Some(track) = &a.current {
            artwork_paths.insert(track.path.clone());
        }
        a.art_queue.retain_paths(&artwork_paths);
        if let Some(track) = a.current.clone() {
            queue_art(a, &track, true);
        }
        if view == "home" {
            for track in a.home_recommendations.clone() {
                load_art(a, &track);
            }
        }
        let visible = std::mem::take(&mut a.visible);
        for track in &visible {
            load_art(a, track);
        }
        a.visible = visible;
        let playlist_covers: Vec<Track> = a
            .store
            .playlists
            .iter()
            .filter_map(|p| {
                let first = p.tracks.first()?;
                a.store
                    .tracks
                    .iter()
                    .find(|t| &t.path == first || a.store.identity_key(t) == *first)
                    .cloned()
                    .or_else(|| {
                        first.strip_prefix("yt://").map(|id| Track {
                            path: first.clone(),
                            video_id: Some(id.to_string()),
                            ..Default::default()
                        })
                    })
            })
            .collect();
        for track in playlist_covers {
            load_art(a, &track);
        }
    }
    if matches!(view.as_str(), "search" | "explore") {
        a.page_results.insert(view.clone(), a.visible.clone());
    }
    let library_count = if a.library_view.filter == LibraryFilter::Excluded {
        a.store.excluded_library_tracks().len()
    } else {
        a.library.len()
    };
    w.set_library_category_index(match a.library_view.category {
        LibraryCategory::Songs => 0,
        LibraryCategory::Albums => 1,
        LibraryCategory::Artists => 2,
        LibraryCategory::Playlists => 3,
        LibraryCategory::Downloads => 4,
    });
    w.set_library_total_count(library_count as i32);
    w.set_library_selected_count(a.library_view.selected.len() as i32);
    w.set_library_scanning(a.scanning);
    w.set_library_source_status(a.source_status.clone().into());
    refresh_queue_view(w, a);
    let selected_tracks: Vec<_> = if a.library_view.selected.is_empty() {
        Vec::new()
    } else {
        a.library
            .iter()
            .filter(|track| {
                a.library_view
                    .selected
                    .contains(&a.store.identity_key(track))
            })
            .collect()
    };
    w.set_library_selection_all_liked(
        !selected_tracks.is_empty() && selected_tracks.iter().all(|track| a.store.is_liked(track)),
    );
    if view == "library"
        && matches!(
            a.library_view.category,
            LibraryCategory::Albums | LibraryCategory::Artists | LibraryCategory::Playlists
        )
    {
        w.set_library_collections_loading(true);
        if let Some(generation) = a.collection_jobs.request() {
            start_collection_job(a, generation);
        }
    } else {
        a.collection_jobs.cancel();
        w.set_library_collections_loading(false);
        if view == "library" {
            a.collection_representatives.clear();
            w.set_library_collections(model(Vec::new()));
        }
    }
    // Seed all local page objects without navigating or starting network work.
    // Only bind the page being shown. Navigation refreshes the destination
    // before travel starts, so eagerly constructing every hidden page here
    // only duplicates large row conversions during startup/library scans.
    crate::track_model::set_tracks(
        w,
        a.visible.iter().map(|t| row(a, t, &local_paths)).collect(),
    );
    refresh_playlists(w, a);
    if let Some(t) = &a.current {
        w.set_current_liked(a.store.is_liked(t));
        w.set_current_disliked(a.store.is_disliked(t));
        w.set_current_downloaded(is_downloaded(a, &t.path));
        w.set_current_downloading(a.download_pending.contains(&t.path));
        w.set_current_download_progress(a.download_progress.get(&t.path).copied().unwrap_or(-1));
        w.set_current_local(local_file(a, t).is_some());
        w.set_current_art(art_image(a, t));
        w.set_current_album(t.album.clone().into());
    }
}
pub(super) fn playlist_track_lookup(a: &App) -> std::collections::HashMap<String, usize> {
    let mut by_key = std::collections::HashMap::with_capacity(
        a.store.tracks.len().saturating_add(a.store.downloads.len()),
    );
    for (index, track) in a.store.tracks.iter().enumerate() {
        by_key.entry(track.path.clone()).or_insert(index);
        if let Some(id) = track_video_id(track) {
            by_key.entry(format!("yt://{id}")).or_insert(index);
        }
    }
    for (key, path) in &a.store.downloads {
        if let Some(index) = by_key.get(path).copied() {
            by_key.entry(key.clone()).or_insert(index);
        }
    }
    by_key
}

pub(super) fn playlist_cover(
    a: &App,
    playlist: &Playlist,
    by_key: &std::collections::HashMap<String, usize>,
) -> slint::Image {
    let Some(first) = playlist.tracks.first() else {
        return slint::Image::default();
    };
    if let Some(art) = a.art.get(first).cloned() {
        return art;
    }
    let Some(track) = by_key
        .get(first)
        .and_then(|index| a.store.tracks.get(*index))
    else {
        return slint::Image::default();
    };
    a.art
        .get(&track.path)
        .cloned()
        .or_else(|| track_video_id(track).and_then(|id| a.art.get(&format!("yt://{id}")).cloned()))
        .unwrap_or_default()
}

pub(super) fn refresh_playlist_artwork(w: &MainWindow, a: &App) {
    let playlists_model = w.get_playlists();
    let destinations_model = w.get_playlist_destinations();

    for (index, keys) in [
        (0, &a.liked_sidebar_art_keys),
        (1, &a.history_sidebar_art_keys),
    ] {
        if let Some(art) = keys.iter().find_map(|key| a.art.get(key)) {
            set_playlist_row_art(&playlists_model, index, art);
        }
    }
    for (index, playlist) in a.store.playlists.iter().enumerate() {
        let Some(art) = playlist.tracks.first().and_then(|key| a.art.get(key)) else {
            continue;
        };
        set_playlist_row_art(&playlists_model, index + 2, art);
        set_playlist_row_art(&destinations_model, index, art);
        if playlist.id == a.playlist {
            w.set_playlist_art(art.clone());
        }
    }
}

pub(super) fn set_playlist_row_art(model: &ModelRc<PlaylistRow>, index: usize, art: &slint::Image) {
    if let Some(rows) = model.as_any().downcast_ref::<VecModel<PlaylistRow>>() {
        if let Some(mut row) = rows.row_data(index) {
            if row.art != *art {
                row.art = art.clone();
                rows.set_row_data(index, row);
            }
        }
    }
}

pub(super) fn refresh_history_sidebar_art(w: &MainWindow, a: &mut App, track: &Track) {
    a.history_sidebar_art_keys = art_keys(a, track);
    let art = art_image(a, track);
    set_playlist_row_art(&w.get_playlists(), 1, &art);
}

pub(super) fn refresh_playlists(w: &MainWindow, a: &mut App) {
    let by_key = playlist_track_lookup(a);
    if let Some(p) = a.store.playlists.iter().find(|p| p.id == a.playlist) {
        let cover = playlist_cover(a, p, &by_key);
        w.set_playlist_title(p.name.clone().into());
        w.set_playlist_detail(playlist_detail(p).into());
        w.set_playlist_art(cover);
        w.set_playlist_public(p.is_public);
    } else {
        w.set_playlist_detail("".into());
        w.set_playlist_art(slint::Image::default());
        w.set_playlist_public(false);
    }
    let liked = a.library.iter().find(|track| a.store.is_liked(track));
    let liked_cover = liked.map(|track| art_image(a, track)).unwrap_or_default();
    let liked_art_keys = liked.map(|track| art_keys(a, track)).unwrap_or_default();
    let history_track = a.store.history.first().map(|entry| &entry.track);
    let history_cover = history_track
        .map(|track| art_image(a, track))
        .unwrap_or_default();
    let history_art_keys = history_track
        .map(|track| art_keys(a, track))
        .unwrap_or_default();
    let liked_count = a
        .library
        .iter()
        .filter(|track| a.store.is_liked(track))
        .count();
    a.liked_sidebar_art_keys = liked_art_keys;
    a.history_sidebar_art_keys = history_art_keys;
    let mut playlists = vec![
        PlaylistRow {
            id: "liked".into(),
            name: crate::i18n::translate(&a.store.settings.language, "Музика, яка сподобалась")
                .into(),
            detail: format!(
                "{} · {}",
                crate::i18n::plural(
                    &a.store.settings.language,
                    liked_count as i32,
                    "композиція",
                    "композиції",
                    "композицій"
                ),
                crate::i18n::translate(&a.store.settings.language, "локально")
            )
            .into(),
            art: liked_cover,
        },
        PlaylistRow {
            id: "history".into(),
            name: crate::i18n::translate(&a.store.settings.language, "Послухати пізніше").into(),
            detail: crate::i18n::translate(
                &a.store.settings.language,
                "Локальні списки відтворення",
            )
            .into(),
            art: history_cover,
        },
    ];
    playlists.extend(a.store.playlists.iter().map(|p| PlaylistRow {
        id: p.id.clone().into(),
        name: p.name.clone().into(),
        detail: playlist_detail(p).into(),
        art: playlist_cover(a, p, &by_key),
    }));
    w.set_playlist_destinations(model(playlists.iter().skip(2).cloned().collect()));
    w.set_playlists(model(playlists));
    w.set_sources(model(
        a.store
            .sources
            .iter()
            .map(|s| s.path.clone().into())
            .collect(),
    ));
}
pub(super) fn refresh_queue_view(w: &MainWindow, a: &App) {
    let mut local_paths = a.local_paths.clone();
    local_paths.extend(a.store.downloads.values().map(|path| normalize_path(path)));
    w.set_queue_tracks(
        Rc::new(crate::track_model::TrackModel::new(
            a.queue
                .tracks
                .iter()
                .map(|track| row(a, track, &local_paths))
                .collect(),
        ))
        .into(),
    );
    w.set_queue_current_index(a.queue.index.map_or(-1, |index| index as i32));
}
pub(super) fn playlist_detail(p: &Playlist) -> String {
    let author = if p.author.trim().is_empty() {
        "Ви"
    } else {
        p.author.trim()
    };
    let days = crate::services::now_ms().saturating_sub(p.updated_at) / 86_400_000;
    let modified = if p.updated_at == 0 {
        "ще не змінювався".to_string()
    } else {
        match days {
            0 => "змінено сьогодні".to_string(),
            1 => "змінено учора".to_string(),
            n => format!("змінено {n} дн. тому"),
        }
    };
    format!(
        "{} · {} · {}",
        crate::i18n::plural(
            crate::i18n::current(),
            p.tracks.len() as i32,
            "композиція",
            "композиції",
            "композицій"
        ),
        author,
        modified
    )
}
