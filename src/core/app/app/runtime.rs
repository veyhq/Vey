use super::*;
pub fn run() -> Result<(), slint::PlatformError> {
    let startup_started = Instant::now();
    crate::player_debug::Recorder::start();
    let rt = Arc::new(Runtime::new().expect("Rust async runtime"));
    // Warm the SABR engine (Chromium minter, solver, script caches) in
    // the background so the first play click is near-instant. Started
    // before window construction so Chromium's cold start overlaps UI
    // setup instead of beginning after it. Opt out with VEY_NO_PREWARM=1
    // on low-memory machines.
    #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
    if std::env::var_os("VEY_NO_PREWARM").is_none() {
        rt.spawn(async {
            let client = crate::native::ytm_http_client();
            yt_rust::sabr::prewarm_engine_with_client(&client).await;
        });
    }
    let w = MainWindow::new()?;
    w.set_app_version(env!("CARGO_PKG_VERSION").into());
    #[cfg(target_os = "android")]
    w.set_android_platform(true);
    crate::i18n::install(&w);
    crate::player_themes::install(&w);
    crate::native_lyrics::install(&w);
    crate::navigation_fx::install(&w);
    let (tx, rx) = mpsc::channel();
    let _video_surface = crate::video::install(&w, rt.clone());
    let _ambient_surface = crate::ambient_native::install(&w);
    let widget_smoke = std::env::args().any(|a| a == "--widget-smoke");
    let widget_preview = std::env::args().any(|a| a == "--widget-preview");
    let snapshot = widget_smoke || widget_preview || std::env::args().any(|a| a == "--screenshots");
    let (store, load_error) = if snapshot {
        (Store::default(), None)
    } else {
        match storage::load() {
            Ok(s) => (s, None),
            Err(e) => (Store::default(), Some(e)),
        }
    };
    crate::player_debug::record_for_window(
        &w,
        "startup_storage_load",
        startup_started.elapsed().as_secs_f64() * 1000.,
    );
    w.set_native_file_tools(!cfg!(target_os = "android"));
    let audio = Arc::new(core::start_audio());
    let error_tx = tx.clone();
    let saver = storage::SaveWorker::new(move |error| {
        let _ = error_tx.send(Event::Message(error));
    });
    let a = Rc::new(RefCell::new(App {
        store,
        visible: vec![],
        page_results: std::collections::HashMap::new(),
        library: vec![],
        library_view: LibraryViewState {
            sort: LibrarySort::from_index(w.get_library_sort_index()),
            ..LibraryViewState::default()
        },
        collection_jobs: CollectionJobs::default(),
        collection_representatives: Vec::new(),
        local_paths: Default::default(),
        queue: Queue::default(),
        current: None,
        playlist: String::new(),
        alternatives: vec![],
        enrichment_attempts: RefCell::default(),
        kugou_supplement_attempts: Default::default(),
        audio,
        #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
        media_session: None,
        #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
        media_session_retry_at: None,
        rt,
        tx,
        loading: false,
        scanning: false,
        scan_generation: 0,
        scan_cancel: None,
        source_status: String::new(),
        #[cfg(target_os = "android")]
        permission_wait_started: None,
        search_generation: 0,
        home_recommendation_generation: 0,
        home_recommendation_loading: false,
        home_recommendation_loaded: false,
        home_recommendation_task: None,
        home_recommendations: vec![],
        liked_sidebar_art_keys: vec![],
        history_sidebar_art_keys: vec![],
        search_index: Default::default(),
        search_cache: Default::default(),
        search_task: None,
        pending_search: None,
        browse_loading: false,
        browse_failed: false,
        lyric_generation: 0,
        lyric_task: None,
        loaded_path: String::new(),
        ended: false,
        load_generation: Arc::new(std::sync::atomic::AtomicU64::new(0)),
        load_task: None,
        download_pending: Default::default(),
        download_serial: 0,
        download_generations: Default::default(),
        download_progress: Default::default(),
        download_tasks: Default::default(),
        load_gate: Arc::new(std::sync::Mutex::new(())),
        last_playing: None,
        pending_tag_path: None,
        pending_tag_video_id: None,
        art: Default::default(),
        art_order: Default::default(),
        art_pending: Default::default(),
        art_failed: Default::default(),
        art_attempts: Default::default(),
        art_queue: ArtworkQueue::default(),
        snapshot,
        store_revision: Cell::new(0),
        save_due: Cell::new(None),
        saver,
    }));
    {
        let a = a.borrow();
        w.set_volume(a.store.settings.volume);
        w.set_rate(a.store.settings.rate);
        w.set_shuffle(a.store.settings.shuffle);
        w.set_repeat_mode(a.store.settings.repeat.clone().into());
        w.set_art_mode(a.store.settings.art_mode.clone().into());
        w.set_video_quality(a.store.settings.video_quality.clone().into());
        w.set_lyrics_provider(a.store.settings.lyrics_provider.clone().into());
        w.set_lyrics_stage(a.store.settings.lyrics_stage);
        w.set_lyrics_reduced_motion(a.store.settings.lyrics_reduced_motion);
        w.set_lyrics_passive_scroll(a.store.settings.lyrics_passive_scroll);
        let _ = a.audio.volume(a.store.settings.volume);
        let _ = a.audio.rate(a.store.settings.rate);
    }
    #[cfg(not(target_os = "android"))]
    w.set_lyric_font_import_supported(true);
    #[cfg(not(target_os = "android"))]
    w.set_theme_file_supported(true);
    crate::native_lyric_fonts::restore();
    apply_settings(&w, &a.borrow());
    if let Some(e) = load_error {
        w.set_status(format!("Помилка читання даних: {e}. Оригінальний файл збережено.").into());
    }
    bind_library(&w, &a);
    bind_media(&w, &a);
    refresh(&w, &mut a.borrow_mut());
    let _timer = start_event_timer(&w, &a, rx);
    if snapshot {
        crate::snapshots::schedule(&w, a.clone());
    } else {
        scan(&a, &w);
    }
    let account_get = {
        let state = a.clone();
        Rc::new(move || crate::account::snapshot(&state.borrow().store))
    };
    let account_apply = {
        let state = a.clone();
        let weak = w.as_weak();
        Rc::new(move |cloud: Store| {
            if let Some(ui) = weak.upgrade() {
                let mut state = state.borrow_mut();
                state.store.tracks = cloud.tracks;
                state.store.likes = cloud.likes;
                state.store.playlists = cloud.playlists;
                state.store.history = cloud.history;
                let newer_recommendations =
                    cloud.recommendations.updated_at > state.store.recommendations.updated_at;
                let newer_model =
                    cloud.recommendations.model_version > state.store.recommendations.model_version;
                state.store.recommendations = cloud.recommendations;
                state.store.offsets = cloud.offsets;
                state.store.lyrics_choices = cloud.lyrics_choices;
                state.store.settings = cloud.settings;
                state.store.downloads = cloud.downloads;
                state.store.migrate_identities();
                state.library = state.store.library_tracks();
                if newer_recommendations || newer_model {
                    state.home_recommendation_generation =
                        state.home_recommendation_generation.wrapping_add(1);
                    if let Some(task) = state.home_recommendation_task.take() {
                        task.abort();
                    }
                    state.home_recommendation_loading = false;
                    if newer_model && !state.home_recommendations.is_empty() {
                        if state.store.recommendations.personalized {
                            let profile = crate::home::recommendation_profile(
                                &state.store,
                                state.current.as_ref(),
                            );
                            let ranked = crate::home::rank_recommendations(
                                vec![state.home_recommendations.clone()],
                                &profile,
                                12,
                            );
                            if !ranked.is_empty() {
                                state.store.recommendations.tracks = ranked;
                            }
                        } else {
                            let local = crate::home::local_recommendations(&state.store, 12);
                            if !local.is_empty() {
                                state.store.recommendations.tracks = local;
                            }
                        }
                    }
                    state.home_recommendation_loaded =
                        !state.store.recommendations.tracks.is_empty();
                    ui.set_home_recommendation_loading(false);
                }
                show_saved_recommendations(&ui, &mut state);
                crate::preferences::apply(&ui, &state.store.settings);
                ui.set_volume(state.store.settings.volume);
                ui.set_color_mode(state.store.settings.color_mode.as_str().into());
                ui.set_color_hue(state.store.settings.color_hue as f32);
                ui.set_art_mode(state.store.settings.art_mode.clone().into());
                ui.set_shuffle(state.store.settings.shuffle);
                ui.set_repeat_mode(state.store.settings.repeat.clone().into());
                ui.set_lyrics_provider(state.store.settings.lyrics_provider.clone().into());
                ui.set_lyrics_stage(state.store.settings.lyrics_stage);
                ui.set_lyrics_reduced_motion(state.store.settings.lyrics_reduced_motion);
                ui.set_lyrics_passive_scroll(state.store.settings.lyrics_passive_scroll);
                ui.invoke_artwork_theme();
                let _ = state.audio.volume(state.store.settings.volume);
                refresh(&ui, &mut state);
                persist(&ui, &state);
            }
        })
    };
    crate::home::install(&w, account_get.clone(), account_apply.clone());
    let discovery_get = {
        let state = a.clone();
        Rc::new(move || state.borrow().store.clone())
    };
    let discovery_apply = {
        let state = a.clone();
        let weak = w.as_weak();
        Rc::new(move |next: Store| {
            if let Some(ui) = weak.upgrade() {
                let mut app = state.borrow_mut();
                app.store.home_catalog = next.home_catalog;
                app.store.personalized_home_catalog = next.personalized_home_catalog;
                persist(&ui, &app);
                refresh(&ui, &mut app);
            }
        })
    };
    let discovery_connection_changed = {
        let state = a.clone();
        let weak = w.as_weak();
        Rc::new(move || {
            state.borrow_mut().store.personalized_home_catalog =
                crate::discovery::Catalog::default();
            if let Some(ui) = weak.upgrade() {
                ui.invoke_sync_home();
                ui.invoke_request_home_catalog();
            }
        })
    };
    let account_revision = {
        let state = a.clone();
        Rc::new(move || state.borrow().store_revision.get())
    };
    let _music_timer = crate::music_accounts::install(
        &w,
        account_get.clone(),
        account_apply.clone(),
        account_revision.clone(),
        a.borrow().rt.clone(),
        discovery_connection_changed,
    );
    crate::discovery::install(&w, discovery_get, discovery_apply);
    let _account_timer = crate::account::install(
        &w,
        account_get,
        account_apply,
        account_revision,
        a.borrow().rt.clone(),
    );
    let _search_timer = slint::Timer::default();
    let weak = w.as_weak();
    let state = a.clone();
    _search_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(80),
        move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let query = {
                let mut a = state.borrow_mut();
                if a.pending_search
                    .as_ref()
                    .is_some_and(|(at, _)| at.elapsed() >= Duration::from_millis(280))
                {
                    a.pending_search.take().map(|(_, q)| q)
                } else {
                    None
                }
            };
            if let Some(query) = query {
                if ui.get_active_view() == "search" {
                    browse(&state, &ui, Some(query), false);
                }
            }
        },
    );
    {
        let mut state = a.borrow_mut();
        show_saved_recommendations(&w, &mut state);
        state.home_recommendation_loaded = !state.home_recommendations.is_empty();
    }
    if a.borrow()
        .store
        .recommendations
        .updated_at
        .saturating_add(3_600_000)
        <= crate::services::now_ms()
        || a.borrow().home_recommendations.is_empty()
    {
        load_home_recommendations(&a, &w);
    }
    let recommendation_timer = slint::Timer::default();
    let recommendation_state = a.clone();
    let recommendation_window = w.as_weak();
    recommendation_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_secs(60),
        move || {
            if let Some(ui) = recommendation_window.upgrade() {
                if recommendation_state
                    .borrow()
                    .store
                    .recommendations
                    .updated_at
                    .saturating_add(3_600_000)
                    <= crate::services::now_ms()
                {
                    load_home_recommendations(&recommendation_state, &ui);
                }
            }
        },
    );
    let result = w.run();
    let app = a.borrow();
    if app.save_due.take().is_some() {
        app.saver.request(app.store.clone());
    }
    result
}
