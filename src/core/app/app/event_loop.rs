use super::*;
pub(super) fn start_event_timer(
    w: &MainWindow,
    a: &Shared,
    rx: mpsc::Receiver<Event>,
) -> slint::Timer {
    let weak = w.as_weak();
    let shared = a.clone();
    let timer = slint::Timer::default();
    let mut last_status = Instant::now();
    let mut last_seek_serial = 0;
    let mut last_time_secs: (u64, u64) = (u64::MAX, u64::MAX);
    let mut last_label_path = String::new();
    #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
    let mut media_events = Vec::new();
    #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
    let mut last_media_update = Instant::now();
    #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
    let mut last_media_playing = None;
    #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
    let mut last_media_seek_serial = 0;
    #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
    let mut media_window_ready_at: Option<Instant> = None;
    #[cfg(target_os = "android")]
    let mut last_permission_check = Instant::now();
    #[cfg(target_os = "android")]
    let mut last_android_media_update = Instant::now();
    #[cfg(target_os = "android")]
    let mut last_android_playing = None;
    #[cfg(target_os = "android")]
    let mut last_android_active = None;
    let ui_trace = crate::player_debug::Recorder::start();
    let mut last_ui_tick = Instant::now();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(16),
        move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            if let Some(trace) = &ui_trace {
                let now = Instant::now();
                trace.record(
                    &format!("{}/{}", w.get_active_view(), w.get_player_tab()),
                    "app_ui_timer_interval",
                    now.duration_since(last_ui_tick).as_secs_f64() * 1000.,
                );
                last_ui_tick = now;
            }
            let _ui_tick_span =
                crate::player_debug::begin_span(&w, "app_ui_timer_callback");
            #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
            {
                let now = Instant::now();
                let window_ready = if w.window().is_visible() {
                    now >= *media_window_ready_at.get_or_insert(now + Duration::from_millis(500))
                } else {
                    media_window_ready_at = None;
                    false
                };
                let need_session = {
                    let app = shared.borrow();
                    window_ready && app.media_session.is_none()
                        && app.media_session_retry_at.is_none_or(|retry| now >= retry)
                };
                if need_session {
                    match crate::media_session::MediaSession::new(&w) {
                        Ok(mut session) => {
                            #[cfg(debug_assertions)]
                            eprintln!("[media-session] connected");
                            if let Some(track) = shared.borrow().current.as_ref() {
                                session.set_track(track);
                            }
                            let mut app = shared.borrow_mut();
                            app.media_session = Some(session);
                            app.media_session_retry_at = None;
                        }
                        Err(error) => {
                            eprintln!("Vey system media controls unavailable: {error}");
                            shared.borrow_mut().media_session_retry_at =
                                Some(now + Duration::from_secs(5));
                        }
                    }
                }
                media_events.clear();
                if let Some(session) = shared.borrow().media_session.as_ref() {
                    media_events.extend(session.drain_events());
                }
                for event in media_events.drain(..) {
                    handle_media_event(&shared, &w, event);
                }
            }
            #[cfg(target_os = "android")]
            if last_permission_check.elapsed() >= Duration::from_millis(500) {
                last_permission_check = Instant::now();
                let waiting = shared.borrow().permission_wait_started;
                if let Some(started) = waiting {
                    if crate::android::has_audio_permission().unwrap_or(false) {
                        scan(&shared, &w);
                    } else if (started.elapsed() >= Duration::from_secs(2)
                        && crate::android::has_window_focus())
                        || started.elapsed() >= Duration::from_secs(120)
                    {
                        shared.borrow_mut().permission_wait_started = None;
                        crate::android::finish_permission_request();
                    }
                }
            }
            #[cfg(target_os = "windows")]
            {
                let expired = shared
                    .borrow()
                    .embedded_challenge
                    .as_ref()
                    .is_some_and(|challenge| Instant::now() >= challenge.deadline);
                if expired {
                    let mut app = shared.borrow_mut();
                    app.embedded_challenge.take();
                    let _ = app.tx.send(Event::ChallengeTimeout);
                } else if let Some(bounds) = challenge_bounds(&w) {
                    let mut app = shared.borrow_mut();
                    if let Some(challenge) = app.embedded_challenge.as_mut() {
                        if bounds != challenge.bounds {
                            let _span = crate::player_debug::begin_span(
                                &w,
                                "embedded_browser_set_bounds",
                            );
                            match challenge.webview.set_bounds(bounds) {
                                Ok(()) => challenge.bounds = bounds,
                                Err(_) => {
                                    app.embedded_challenge.take();
                                    let _ = app.tx.send(Event::ChallengeIpc(
                                        crate::challenge::ChallengeSignal::BrowserFallback,
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            let batch_start = Instant::now();
            let mut playlist_art_changed = false;
            for event in rx.try_iter().take(8) {
                let mut a = shared.borrow_mut();
                match event {
                    Event::Match(path, result) => match result {
                        Ok(tags) => {
                            a.pending_tag_path = Some(path);
                            a.pending_tag_video_id = tags.video_id.clone();
                            w.set_match_title(tags.title.into());
                            w.set_match_artist(tags.artist.into());
                            w.set_match_album(tags.album.into());
                            w.set_dialog("match".into());
                            w.set_status("".into());
                        }
                        Err(e) => w.set_status(e.into()),
                    },
                    Event::Scan(generation, tracks, status, missing) => {
                        if generation != a.scan_generation { continue; }
                        a.scanning = false;
                        a.scan_cancel = None;
                        a.source_status = status.clone();
                        for (key, path) in missing {
                            if a.store.downloads.get(&key) == Some(&path) { a.store.downloads.remove(&key); }
                        }
                        a.local_paths = tracks
                            .iter()
                            .filter(|t| !crate::services::key_is_remote(&t.path))
                            .map(|t| normalize_path(&t.path))
                            .collect();
                        // A tagged local file also proves that the saved
                        // `yt://` identity is playable here without streaming.
                        for track in &tracks {
                            if let Some(id) = track
                                .video_id
                                .as_deref()
                                .filter(|id| crate::services::video_id(id))
                            {
                                a.store
                                    .downloads
                                    .entry(format!("yt://{id}"))
                                    .or_insert_with(|| track.path.clone());
                            }
                        }
                        a.store.remember_all(tracks);
                        a.store.migrate_identities();
                        a.library = a.store.library_tracks();
                        w.set_status(status.into());
                        persist(&w, &a);
                        refresh(&w, &mut a);
                    }
                    #[cfg(target_os = "android")]
                    Event::ScanFailed(generation, error) => {
                        if generation != a.scan_generation { continue; }
                        a.scanning = false;
                        a.scan_cancel = None;
                        a.source_status = error.clone();
                        w.set_library_scanning(false);
                        w.set_library_source_status(error.clone().into());
                        w.set_status(error.into());
                    }
                    Event::LibraryCollections(generation, result) => {
                        let current = a.collection_jobs.finish(generation);
                        if current && w.get_active_view() == "library"
                            && matches!(a.library_view.category, LibraryCategory::Albums | LibraryCategory::Artists | LibraryCategory::Playlists)
                        {
                            w.set_library_collections_loading(false);
                            match result {
                                Ok(collections) => {
                                    a.collection_representatives = collections.iter()
                                        .map(|collection| collection.representative.clone()).collect();
                                    w.set_library_collections(model(collections.iter().map(|collection| LibraryCollectionRow {
                                        kind: collection.kind.clone().into(),
                                        key: collection.key.clone().into(),
                                        title: collection.title.clone().into(),
                                        subtitle: if collection.kind == "playlist" { String::new() } else { collection.subtitle.clone() }.into(),
                                        count: collection.track_count as i32,
                                        art: art_image(&a, &collection.representative),
                                    }).collect()));
                                    if !a.snapshot {
                                        for collection in &collections {
                                            load_art(&mut a, &collection.representative);
                                        }
                                    }
                                }
                                Err(error) => w.set_status(error.into()),
                            }
                        }
                        if let Some(next) = a.collection_jobs.start_pending() {
                            start_collection_job(&mut a, next);
                        }
                    }
                    Event::Collection(id, result) => {
                        if id == a.search_generation {
                            match result {
                                Ok(page) => {
                                    let catalog = page.catalog;
                                    if !page.name.is_empty() && w.get_catalog_kind() == "artist" {
                                        w.set_catalog_title(page.name.into());
                                    }
                                    if !page.subscribers.is_empty() && w.get_catalog_kind() == "artist" {
                                        w.set_catalog_subtitle(page.subscribers.into());
                                    }
                                    if w.get_catalog_kind() == "artist" {
                                        w.set_catalog_description(page.description.into());
                                        w.set_catalog_description_expanded(false);
                                    }
                                    if !page.thumbnail_url.is_empty() && w.get_catalog_kind() == "artist" {
                                        let key = w.get_catalog_current_id().to_string();
                                        let avatar_key = if key.is_empty() {
                                            format!("artist-avatar:{}", w.get_catalog_title())
                                        } else {
                                            format!("artist-avatar:{key}")
                                        };
                                        let avatar_track = Track {
                                            path: avatar_key,
                                            thumbnail_url: page.thumbnail_url,
                                            ..Default::default()
                                        };
                                        let existing = art_image(&a, &avatar_track);
                                        if existing.size().width > 0 {
                                            w.set_catalog_art(existing);
                                        } else {
                                            queue_art(&mut a, &avatar_track, true);
                                        }
                                    }
                                    a.visible = page.tracks;
                                    w.set_catalog_track_count(a.visible.len() as i32);
                                    a.store.artist_page_catalog = catalog.clone();
                                    crate::discovery::sync_artist_page(&w, &catalog);
                                    refresh(&w, &mut a);
                                    w.set_status("".into());
                                    drop(a);
                                    crate::discovery::request_artist_art(&w, &catalog);
                                }
                                Err(_) => w.set_status(
                                    "Не вдалося завантажити добірки. Спробуйте ще раз.".into(),
                                ),
                            }
                        }
                    }
                    Event::Search(id, key, result) => {
                        if id == a.search_generation {
                            match result {
                                Ok(tracks) => {
                                    if let Some(key) = key {
                                        a.search_cache.put(&key, tracks.clone());
                                    }
                                    let mut merged = if w.get_active_view() == "search" {
                                        a.visible.clone()
                                    } else {
                                        vec![]
                                    };
                                    merged.extend(tracks);
                                    a.visible = crate::services::deduplicate_tracks(merged);
                                    if a.visible.iter().any(|track| a.store.is_liked(track)) {
                                        a.library = a.store.library_tracks();
                                    }
                                    refresh(&w, &mut a);
                                    w.set_status("".into());
                                    a.browse_loading = false;
                                    a.browse_failed = false;
                                    w.set_explore_loading(false);
                                    w.set_explore_failed(false);
                                }
                                Err(e) => {
                                    a.browse_loading = false;
                                    a.browse_failed = true;
                                    w.set_explore_loading(false);
                                    w.set_explore_failed(true);
                                    w.set_status(e.into());
                                }
                            }
                        }
                    }
                    Event::HomeRecommendations(id, result) => {
                        if id == a.home_recommendation_generation {
                            a.home_recommendation_task.take();
                            a.home_recommendation_loading = false;
                            a.home_recommendation_loaded = true;
                            w.set_home_recommendation_loading(false);
                            match result {
                                Ok((tracks, personalized)) if !tracks.is_empty() => {
                                    a.store.recommendations.updated_at = crate::services::now_ms();
                                    a.store.recommendations.personalized = personalized;
                                    a.store.recommendations.tracks = tracks.clone();
                                    persist(&w, &a);
                                    a.home_recommendations = tracks;
                                    w.set_home_recommendation_failed(false);
                                    w.set_home_recommendation_personalized(personalized);
                                    let mut local_paths = a.local_paths.clone();
                                    local_paths.extend(
                                        a.store.downloads.values().map(|p| normalize_path(p)),
                                    );
                                    crate::track_model::set_home_recommendations(
                                        &w,
                                        a.home_recommendations
                                            .iter()
                                            .map(|track| row(&a, track, &local_paths))
                                            .collect(),
                                    );
                                    for track in a.home_recommendations.clone().into_iter().rev() {
                                        queue_art(&mut a, &track, true);
                                    }
                                    if let Some(track) = a.current.clone() {
                                        queue_art(&mut a, &track, true);
                                    }
                                }
                                Ok(_) | Err(_) => {
                                    if a.home_recommendations.is_empty() {
                                        a.home_recommendations = crate::home::local_recommendations(&a.store, 12);
                                        if !a.home_recommendations.is_empty() {
                                            a.store.recommendations.updated_at = crate::services::now_ms();
                                            a.store.recommendations.personalized = false;
                                            a.store.recommendations.tracks = a.home_recommendations.clone();
                                            persist(&w, &a);
                                            let mut local_paths = a.local_paths.clone();
                                            local_paths.extend(a.store.downloads.values().map(|p| normalize_path(p)));
                                            crate::track_model::set_home_recommendations(
                                                &w,
                                                a.home_recommendations.iter().map(|track| row(&a, track, &local_paths)).collect(),
                                            );
                                            for track in a.home_recommendations.clone() { queue_art(&mut a, &track, false); }
                                            w.set_home_recommendation_personalized(false);
                                            w.set_home_recommendation_failed(false);
                                        } else {
                                            w.set_home_recommendation_failed(true);
                                        }
                                    } else {
                                        w.set_home_recommendation_failed(false);
                                    }
                                }
                            }
                        }
                    }
                    Event::DownloadProgress(path, serial, current, total) => {
                        if a.download_generations.get(&path) == Some(&serial) {
                            let progress = total
                                .filter(|total| *total > 0)
                                .map(|total| ((current as f64 / total as f64) * 95.0).floor() as i32)
                                .unwrap_or(-1);
                            a.download_progress
                                .insert(path.clone(), progress.clamp(-1, 95));
                            refresh_media_row(&w, &a, &path);
                        }
                    }
                    Event::Downloaded(track, serial, result) => {
                        if a.download_generations.get(&track.path) != Some(&serial) { continue; }
                        a.download_generations.remove(&track.path);
                        a.download_pending.remove(&track.path);
                        a.download_progress.remove(&track.path);
                        a.download_tasks.remove(&track.path);
                        match result {
                            Ok(Some(path)) => {
                                a.store.downloads.insert(track.path.clone(), path.clone());
                                a.store.remember(track.clone());
                                let mut local = track.clone();
                                local.path = path.clone();
                                local.video_id = track.video_id.clone();
                                a.local_paths.insert(normalize_path(&path));
                                a.store.remember(local.clone());
                                a.store.migrate_identities();
                                a.library = a.store.library_tracks();
                                let source_id =
                                    format!("download-{}", track.video_id.as_deref().unwrap_or(""));
                                a.store.sources.retain(|s| s.id != source_id);
                                a.store.sources.push(Source {
                                    id: source_id,
                                    kind: "file".into(),
                                    path: normalize_path(&path),
                                });
                                load_art(&mut a, &local);
                                persist(&w, &a);
                                refresh(&w, &mut a);
                                w.set_status(format!("Збережено з обкладинкою: {path}").into());
                            }
                            Ok(None) => w.set_status("Завантаження недоступне".into()),
                            Err(error) => w.set_status(error.into()),
                        }
                        refresh_media_row(&w, &a, &track.path);
                        if let Some(local) = a.store.downloads.get(&track.path) {
                            refresh_media_row(&w, &a, local);
                        }
                    }
                    Event::DownloadLocal(key, serial, path) => {
                        if a.download_generations.get(&key) == Some(&serial) && a.download_pending.remove(&key) {
                            a.download_generations.remove(&key);
                            a.download_progress.remove(&key); a.download_tasks.remove(&key);
                            refresh_media_row(&w, &a, &key);
                            w.set_status(format!("Файл доступний локально: {path}").into());
                        }
                    }
                    Event::Relink(old_path, result) => match result {
                        Ok(replacement) => {
                            let old_normalized = normalize_path(&old_path);
                            let new_normalized = normalize_path(&replacement.path);
                            let old_key = a.store.tracks.iter()
                                .find(|track| track.path == old_path)
                                .map(|track| a.store.identity_key(track));
                            if a.store.relink_local_path(&old_path, replacement.clone()) {
                                let new_key = a.store.identity_key(&replacement);
                                if old_key.as_ref().is_some_and(|key| a.library_view.selected.remove(key)) {
                                    a.library_view.selected.insert(new_key);
                                }
                                for queued in &mut a.queue.tracks {
                                    if queued.path == old_path { *queued = replacement.clone(); }
                                }
                                a.local_paths.remove(&old_normalized);
                                a.local_paths.insert(new_normalized);
                                a.library = a.store.library_tracks();
                                persist(&w, &a);
                                w.set_status("Файл повторно прив’язано; збережені списки й уподобання залишилися".into());
                                refresh(&w, &mut a);
                            } else {
                                w.set_status("Не вдалося знайти цей запис у бібліотеці".into());
                            }
                        }
                        Err(error) if error == "Файл не вибрано" => {}
                        Err(error) => w.set_status(error.into()),
                    },
                    Event::Loaded(serial, path, result) => {
                        if a.load_generation.load(std::sync::atomic::Ordering::SeqCst) == serial
                            && a.current.as_ref().is_some_and(|t| t.path == path)
                        {
                            a.load_task.take();
                            a.loading = false;
                            match result {
                                Ok(p) => {
                                    a.loaded_path = p.clone();
                                    a.ended = false;
                                    let t = a.current.clone().unwrap();
                                    a.last_playing = Some((t.clone(), p));
                                    a.store.record(&t);
                                    persist(&w, &a);
                                    w.set_status("".into());
                                    if w.get_active_view() == "library"
                                        && a.library_view.sort == LibrarySort::RecentlyPlayed
                                        && matches!(a.library_view.category, LibraryCategory::Albums | LibraryCategory::Artists | LibraryCategory::Playlists)
                                    {
                                        refresh(&w, &mut a);
                                    } else {
                                        refresh_history_sidebar_art(&w, &mut a, &t);
                                    }
                                    drop(a);
                                    // Lyrics already start independently of audio loading.
                                }
                                Err(e) => {
                                    w.set_status(e.into());
                                    if let Some((t, p)) = a.last_playing.clone() {
                                        a.current = Some(t.clone());
                                        a.loaded_path = p;
                                        w.set_current_track_key(t.path.clone().into());
                                        w.set_current_title(t.title.clone().into());
                                        w.set_current_artist(t.artist.clone().into());
                                        w.set_current_album(t.album.clone().into());
                                        w.set_current_art(art_image(&a, &t));
                                        w.set_current_liked(a.store.is_liked(&t));
                                        w.set_current_disliked(a.store.is_disliked(&t));
                                        w.set_current_video_id(
                                            t.video_id.clone().unwrap_or_default().into(),
                                        );
                                        w.set_current_clip_video_id(
                                            t.clip_video_id.clone().unwrap_or_default().into(),
                                        );
                                        w.set_lyrics_offset(a.store.offset_for(&t) as i32);
                                        if let Some(task) = a.lyric_task.take() {
                                            task.abort();
                                        }
                                        a.alternatives.clear();
                                        w.set_lyric_lines(model(vec![]));
                                        w.set_lyrics_document("".into());
                                        drop(a);
                                        lyrics_request(&shared, &w, false);
                                    } else {
                                        w.set_player_state("stopped".into());
                                    }
                                }
                            }
                        }
                    }
                    Event::LyricsSupplement(path, generation, result) => {
                        if generation == a.lyric_generation
                            && a.current.as_ref().is_some_and(|track| track.path == path)
                        {
                            a.lyric_task.take();
                            if let Ok(alts) = result {
                                if let Some(track) = a.current.clone() {
                                    let identity = a.store.identity_key(&track);
                                    a.kugou_supplement_attempts.insert(identity);
                                }
                                let alts = crate::braccato::providers::merge_refreshed_alternatives(alts, &a.alternatives);
                                a.store.cache_lyrics(path, alts.clone());
                                a.alternatives = alts;
                                persist(&w, &a);
                                show_preferred_lyrics(&w, &a);
                            }
                        }
                    }
                    Event::LyricsPreview(path, generation, alts) => {
                        if generation == a.lyric_generation
                            && a.current.as_ref().is_some_and(|t| t.path == path)
                        {
                            a.alternatives = crate::braccato::providers::merge_refreshed_alternatives(alts, &a.alternatives);
                            let saved = a.alternatives.clone();
                            a.store.cache_lyrics(path, saved);
                            persist(&w, &a);
                            show_preferred_lyrics(&w, &a);
                        }
                    }
                    Event::Lyrics(path, generation, result, jwt) => {
                        a.jwt = jwt;
                        w.set_jwt_status(if a.jwt.token().is_some() { "JWT збережено · не прострочено" } else { "Потрібна перевірка" }.into());
                        if a.current.as_ref().is_some_and(|t| t.path == path)
                            && generation == a.lyric_generation
                        {
                            a.lyric_task.take();
                            match result {
                                Ok(alts) => {
                                    let alts = crate::braccato::providers::merge_refreshed_alternatives(alts, &a.alternatives);
                                    a.store.cache_lyrics(path, alts.clone());
                                    a.alternatives = alts;
                                    persist(&w, &a);
                                    show_preferred_lyrics(&w, &a);
                                }
                                Err(e) => w.set_lyrics_status(e.into()),
                            }
                        }
                    }
                    Event::Enriched(key, result) => {
                        let index = w.get_provider_index().max(0) as usize;
                        let current_key = a.alternatives.get(index).and_then(|alt| {
                            crate::lyrics_translation::Request::for_song(
                                alt,
                                &a.store.settings,
                                a.current.as_ref().and_then(|t| t.video_id.clone()),
                            )
                            .map(|r| r.key())
                        });
                        match result {
                            Ok(value) => {
                                while a.store.lyrics_enrichment.len() >= 128 {
                                    if let Some(key) =
                                        a.store.lyrics_enrichment.keys().next().cloned()
                                    {
                                        a.store.lyrics_enrichment.remove(&key);
                                    }
                                }
                                a.store.lyrics_enrichment.insert(key.clone(), value);
                                a.enrichment_attempts.borrow_mut().remove(&key);
                                persist(&w, &a);
                                if current_key.as_ref() == Some(&key) {
                                    show_lyrics(&w, &a, index);
                                }
                            }
                            Err(error) => {
                                if current_key.as_ref() == Some(&key) {
                                    w.set_lyrics_enrichment_status(error.into());
                                }
                            }
                        }
                    }
                    Event::RetryArt(path) => {
                        let track = a
                            .visible
                            .iter()
                            .find(|track| track.path == path)
                            .cloned()
                            .or_else(|| a.current.as_ref().filter(|track| track.path == path).cloned());
                        if let Some(track) = track {
                            queue_art(&mut a, &track, true);
                        } else {
                            a.art_attempts.remove(&path);
                        }
                    }
                    Event::ArtCached(path) => {
                        refresh_media_art_row(&w, &a, &path);
                        playlist_art_changed |= w.get_active_view() == "playlist"
                            && a.visible.iter().any(|track| track.path == path);
                        refresh_playlist_artwork(&w, &a);
                        if a.current.as_ref().is_some_and(|track| track.path == path) {
                            if let Some(art) = a.art.get(&path) {
                                w.set_current_art(art.clone());
                            }
                        }
                        let collection_rows = w.get_library_collections();
                        if let Some(rows) = collection_rows.as_any().downcast_ref::<VecModel<LibraryCollectionRow>>() {
                            for (index, track) in a.collection_representatives.iter().enumerate() {
                                if art_keys(&a, track).iter().any(|key| key == &path) {
                                    if let Some(mut row) = rows.row_data(index) {
                                        row.art = art_image(&a, track);
                                        rows.set_row_data(index, row);
                                    }
                                }
                            }
                        }
                    }
                    Event::Art(path, result) => {
                        a.art_pending.remove(&path);
                        let no_artwork_match =
                            matches!(&result, Err(error) if error == ART_NO_MATCH);
                        if let Ok(img) = result {
                            a.art_failed.remove(&path);
                            a.art_attempts.remove(&path);
                            let art = slint::Image::from_rgba8(
                                slint::SharedPixelBuffer::clone_from_slice(
                                    img.as_raw(),
                                    img.width(),
                                    img.height(),
                                ),
                            );
                            let mut related = vec![path.clone()];
                            if let Some(track) = a.store.tracks.iter().find(|t| t.path == path) {
                                for key in art_keys(&a, track) {
                                    if !related.contains(&key) {
                                        related.push(key);
                                    }
                                }
                            } else if let Some(local) = a.store.downloads.get(&path) {
                                if !related.contains(local) {
                                    related.push(local.clone());
                                }
                            }
                            for key in &related {
                                a.art_failed.remove(key);
                                if !a.art.contains_key(key) {
                                    // Bounded cache: a 768px RGBA cover is ~2.36 MB, so
                                    // an unbounded map grows without limit on a large
                                    // library. Evict the oldest decoded cover.
                                    const ART_CACHE_LIMIT: usize = 96;
                                    while a.art_order.len() >= ART_CACHE_LIMIT {
                                        if let Some(oldest) = a.art_order.pop_front() {
                                            a.art.remove(&oldest);
                                        }
                                    }
                                    a.art_order.push_back(key.clone());
                                }
                                a.art.insert(key.clone(), art.clone());
                                crate::discovery::update_art(&w, key, &art);
                                refresh_media_art_row(&w, &a, key);
                            }
                            playlist_art_changed |= w.get_active_view() == "playlist"
                                && a.visible.iter().any(|track| related.contains(&track.path));
                            refresh_playlist_artwork(&w, &a);
                            if a.current
                                .as_ref()
                                .is_some_and(|t| related.contains(&t.path))
                            {
                                w.set_current_art(art.clone());
                            }
                            if w.get_active_view() == "explore" && w.get_catalog_kind() != "" {
                                let cur_id = w.get_catalog_current_id().to_string();
                                let avatar_key = if cur_id.is_empty() {
                                    format!("artist-avatar:{}", w.get_catalog_title())
                                } else {
                                    format!("artist-avatar:{cur_id}")
                                };
                                let matches_avatar = related.contains(&avatar_key);
                                let matches_first = w.get_catalog_art().size().width == 0
                                    && a.visible.first().is_some_and(|track| related.contains(&track.path));
                                if matches_avatar || matches_first {
                                    w.set_catalog_art(art.clone());
                                }
                            }
                            let collection_rows = w.get_library_collections();
                            if let Some(rows) = collection_rows.as_any().downcast_ref::<VecModel<LibraryCollectionRow>>() {
                                for (index, track) in a.collection_representatives.iter().enumerate() {
                                    if art_keys(&a, track).iter().any(|key| related.contains(key)) {
                                        if let Some(mut row) = rows.row_data(index) {
                                            let next = art_image(&a, track);
                                            if row.art != next {
                                                row.art = next;
                                                rows.set_row_data(index, row);
                                            }
                                        }
                                    }
                                }
                            }
                        } else {
                            let attempts = a.art_attempts.get(&path).copied().unwrap_or(1);
                            let track = a
                                .visible
                                .iter()
                                .find(|track| track.path == path)
                                .cloned()
                                .or_else(|| a.current.as_ref().filter(|track| track.path == path).cloned());
                            let can_retry = !no_artwork_match
                                && attempts < MAX_ART_ATTEMPTS
                                && track.as_ref().is_some_and(|track| {
                                    !crate::artwork::remote_urls(track).is_empty()
                                        || local_file(&a, track).is_some()
                                });
                            if can_retry {
                                let tx = a.tx.clone();
                                let delay = ART_RETRY_DELAY;
                                a.rt.spawn(async move {
                                    tokio::time::sleep(delay).await;
                                    let _ = tx.send(Event::RetryArt(path));
                                });
                            } else {
                                a.art_failed.retain(|_, failed| failed.elapsed() < ART_FAILURE_COOLDOWN);
                                if a.art_failed.len() >= 256 {
                                    a.art_failed.clear();
                                }
                                a.art_failed.insert(path, Instant::now());
                            }
                        }
                        pump_art(&mut a);
                    }
                    Event::Message(msg) => w.set_status(msg.into()),
                    Event::TagsApplied(path, tags, result) => match result {
                        Ok(()) => {
                            let target = normalize_path(&path);
                            let patch = |track: &mut Track| {
                                if !tags.title.trim().is_empty() {
                                    track.title = tags.title.clone();
                                }
                                if !tags.artist.trim().is_empty() {
                                    track.artist = tags.artist.clone();
                                }
                                if !tags.album.trim().is_empty() {
                                    track.album = tags.album.clone();
                                }
                                if let Some(id) = tags.video_id.as_deref().filter(|id| crate::services::video_id(id)) {
                                    track.video_id = Some(id.to_owned());
                                }
                            };
                            for track in &mut a.store.tracks {
                                if normalize_path(&track.path) == target {
                                    patch(track);
                                }
                            }
                            for entry in &mut a.store.history {
                                if normalize_path(&entry.track.path) == target {
                                    patch(&mut entry.track);
                                }
                            }
                            if let Some(current) = a.current.as_mut().filter(|t| normalize_path(&t.path) == target) {
                                patch(current);
                                w.set_current_title(current.title.clone().into());
                                w.set_current_artist(current.artist.clone().into());
                                w.set_current_album(current.album.clone().into());
                                w.set_current_video_id(current.video_id.clone().unwrap_or_default().into());
                            }
                            if let Some(id) = tags.video_id.as_deref().filter(|id| crate::services::video_id(id)) {
                                a.store.downloads.insert(format!("yt://{id}"), path);
                            }
                            a.store.migrate_identities();
                            a.library = a.store.library_tracks();
                            persist(&w, &a);
                            refresh(&w, &mut a);
                            w.set_status("Теги збережено й синхронізовано з онлайн-записом.".into());
                        }
                        Err(error) => w.set_status(error.into()),
                    },
                    Event::MissingDownload(key, path) => {
                        if a.store.downloads.get(&key) == Some(&path) {
                            a.store.downloads.remove(&key); refresh_media_row(&w, &a, &key); persist(&w, &a);
                        }
                    }
                    Event::Migration(revision, result) => match result {
                        Ok((store, count)) if a.store_revision.get() == revision => {
                            a.store = store;
                            // Migration can change settings-backed state (art mode,
                            // lyric provider); re-apply so the UI matches the store.
                            apply_settings(&w, &a);
                            persist(&w, &a);
                            refresh(&w, &mut a);
                            w.set_status(format!("Перенесено {count} записів").into());
                        }
                        Ok(_) => w.set_status("Бібліотека змінилася під час перенесення. Спробуйте ще раз.".into()),
                        Err(error) => w.set_status(error.into()),
                    },
                    Event::Restore(revision, result) => match result {
                        Ok(_) if a.store_revision.get() != revision => w.set_status("Бібліотека змінилася під час відновлення. Спробуйте ще раз.".into()),
                        Ok(store) if store.version == 1 => {
                            a.store = store; apply_settings(&w, &a); persist(&w, &a); refresh(&w, &mut a);
                            w.set_status("Резервну копію відновлено".into());
                        }
                        Ok(_) => w.set_status("Непідтримувана версія копії".into()),
                        Err(error) => w.set_status(error.into()),
                    },
                    #[cfg(target_os = "windows")]
                    Event::OpenEmbeddedChallenge => {
                        if let Err(error) = open_embedded_challenge(&w, &mut a) {
                            eprintln!("[lyrics-auth] embedded WebView unavailable; using system browser: {error}");
                            w.set_lyrics_auth_active(false);
                            w.set_lyrics_auth_loading(false);
                            w.set_jwt_status("Вбудована перевірка не запустилась; відкриваємо браузер".into());
                            w.set_lyrics_status("Завершіть перевірку у браузері й поверніться до Vey".into());
                            start_system_challenge(a.rt.clone(), a.tx.clone());
                        }
                    }
                    #[cfg(target_os = "windows")]
                    Event::ChallengeIpc(signal) => match signal {
                        crate::challenge::ChallengeSignal::Token(token) => {
                            a.embedded_challenge.take();
                            w.set_lyrics_auth_active(false);
                            w.set_lyrics_auth_loading(false);
                            w.set_jwt_status("Обмінюємо токен перевірки…".into());
                            let tx = a.tx.clone();
                            a.rt.spawn(async move {
                                let mut jwt = ls::JwtCache::load();
                                let result = jwt.exchange(token).await.map(|_| jwt);
                                let _ = tx.send(Event::Jwt(result));
                            });
                        }
                        crate::challenge::ChallengeSignal::Cancel => {
                            a.embedded_challenge.take();
                            a.challenge_in_flight = false;
                            w.set_lyrics_auth_active(false);
                            w.set_lyrics_auth_loading(false);
                            w.set_jwt_status("Перевірку скасовано".into());
                            w.set_lyrics_status("Перевірку скасовано. Натисніть «Оновити слова», щоб повторити".into());
                        }
                        crate::challenge::ChallengeSignal::BrowserFallback => {
                            a.embedded_challenge.take();
                            w.set_lyrics_auth_active(false);
                            w.set_lyrics_auth_loading(false);
                            w.set_jwt_status("Перевірка у браузері — запасний варіант".into());
                            w.set_lyrics_status("Завершіть перевірку у браузері й поверніться до Vey".into());
                            start_system_challenge(a.rt.clone(), a.tx.clone());
                        }
                        crate::challenge::ChallengeSignal::FrameLoaded => {
                            w.set_jwt_status("Перевірка завантажена".into());
                        }
                    },
                    #[cfg(target_os = "windows")]
                    Event::ChallengeTimeout => {
                        a.embedded_challenge.take();
                        a.challenge_in_flight = false;
                        w.set_lyrics_auth_active(false);
                        w.set_lyrics_auth_loading(false);
                        w.set_jwt_status("Час перевірки вичерпано".into());
                        w.set_lyrics_status("Час минув. Натисніть «Оновити слова», щоб спробувати знову".into());
                    }
                    Event::Jwt(result) => {
                        a.challenge_in_flight = false;
                        #[cfg(target_os = "windows")]
                        {
                            a.embedded_challenge.take();
                            w.set_lyrics_auth_active(false);
                            w.set_lyrics_auth_loading(false);
                        }
                        match result {
                            Ok(jwt) => {
                                a.jwt = jwt;
                                w.set_jwt_status("JWT збережено · не прострочено".into());
                                drop(a);
                                lyrics_request(&shared, &w, true);
                            }
                            Err(e) => {
                                w.set_jwt_status(e.into());
                                w.set_lyrics_status("Доступ не отримано. Натисніть «Оновити слова», щоб повторити перевірку".into());
                            }
                        }
                    }
                }
                // Yield to painting/input even when workers finish together.
                if batch_start.elapsed() >= Duration::from_millis(3) {
                    break;
                }
            }
            if playlist_art_changed && w.get_active_view() == "playlist" {
                crate::track_model::rebind_playlist(&w);
            }
            #[cfg(target_os = "android")]
            if last_status.elapsed() >= Duration::from_millis(100) {
                if let Ok(event) = crate::android::media_poll() {
                    if !event.is_empty() {
                        handle_android_media_event(&shared, &w, &event);
                    }
                }
            }
            let mut a = shared.borrow_mut();
            if a.save_due.get().is_some_and(|due| Instant::now() >= due) {
                a.save_due.set(None);
                a.saver.request(a.store.clone());
            }
            // Deliver results at frame cadence; poll the clock independently.
            if last_status.elapsed() < Duration::from_millis(100) {
                return;
            }
            last_status = Instant::now();
            if !a.loading && !a.loaded_path.is_empty() {
                let status_started = Instant::now();
                let status = core::player_status(&a.audio);
                crate::player_debug::record_for_window(
                    &w,
                    "player_status_poll",
                    status_started.elapsed().as_secs_f64() * 1000.,
                );
                if let Ok(s) = status {
                    if s.current_path.as_deref() != Some(a.loaded_path.as_str()) {
                        return;
                    }
                    if s.seek_serial != last_seek_serial {
                        last_seek_serial = s.seek_serial;
                        w.set_native_seek_revision(w.get_native_seek_revision().wrapping_add(1));
                    }
                    let pos_f32 = s.position_secs as f32;
                    if w.get_position() != pos_f32 {
                        w.set_position(pos_f32);
                    }
                    let dur_f32 = s.duration_secs as f32;
                    if w.get_duration() != dur_f32 {
                        w.set_duration(dur_f32);
                    }
                    let pos_sec = s.position_secs.max(0.0).floor() as u64;
                    let dur_sec = s.duration_secs.max(0.0).floor() as u64;
                    if (pos_sec, dur_sec) != last_time_secs || last_label_path != a.loaded_path {
                        last_time_secs = (pos_sec, dur_sec);
                        last_label_path.clone_from(&a.loaded_path);
                        w.set_time_label(
                            format!(
                                "{} / {}",
                                fmt_time(s.position_secs),
                                fmt_time(s.duration_secs)
                            )
                            .into(),
                        );
                    }
                    let state_str = match s.state {
                        core::PlaybackState::Playing => "playing",
                        core::PlaybackState::Paused => "paused",
                        _ => "stopped",
                    };
                    if w.get_player_state() != state_str {
                        w.set_player_state(state_str.into());
                    }
                    #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
                    if let Some(session) = a.media_session.as_mut() {
                        let playing = s.state == core::PlaybackState::Playing;
                        if last_media_playing != Some(playing)
                            || last_media_seek_serial != s.seek_serial
                            || last_media_update.elapsed() >= Duration::from_secs(1)
                        {
                            let _span = crate::player_debug::begin_span(
                                &w,
                                "media_session_set_playback",
                            );
                            session.set_playback(playing, s.position_secs);
                            last_media_playing = Some(playing);
                            last_media_seek_serial = s.seek_serial;
                            last_media_update = Instant::now();
                        }
                    }
                    #[cfg(target_os = "android")]
                    if let Some(track) = a.current.as_ref().filter(|_| {
                        last_android_media_update.elapsed() >= Duration::from_secs(1)
                            || last_android_playing
                                != Some(s.state == core::PlaybackState::Playing)
                            || last_android_active != Some(s.state != core::PlaybackState::Stopped)
                    }) {
                        last_android_media_update = Instant::now();
                        last_android_playing = Some(s.state == core::PlaybackState::Playing);
                        last_android_active = Some(s.state != core::PlaybackState::Stopped);
                        let active = s.state != core::PlaybackState::Stopped;
                        let _ = crate::android::media_update(
                            &serde_json::json!({
                                "title": track.title, "artist": track.artist, "album": track.album,
                                "duration": s.duration_secs, "position": s.position_secs,
                                "playing": s.state == core::PlaybackState::Playing,
                                "active": active,
                                "art": android_art_path(&a, track), "action": "android.intent.action.MAIN"
                            }).to_string(),
                        );
                    }
                    if s.ended && !a.ended {
                        a.ended = true;
                        if let Some(track) = a.current.clone() {
                            a.store.record_completion(&track);
                            persist(&w, &a);
                        }
                        let next = a.queue.advance(false, true);
                        drop(a);
                        if let Some(t) = next {
                            start(&shared, &w, t);
                        }
                    }
                }
            }
        },
    );
    timer
}
