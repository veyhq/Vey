use super::*;
#[wasm_bindgen(start)]
pub fn run() -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    let w = MainWindow::new().map_err(|e| JsValue::from_str(&e.to_string()))?;
    w.set_app_version(env!("CARGO_PKG_VERSION").into());
    crate::i18n::install(&w);
    crate::player_themes::install(&w);
    crate::renderer::install(&w);
    crate::navigation_fx::install(&w);
    let video_surface = crate::video::install(&w);
    std::mem::forget(video_surface);
    apply_viewport_insets(&w);
    apply_keyboard_insets(&w);
    if let Some(browser) = web_sys::window() {
        let width = browser.inner_width()?.as_f64().unwrap_or(1024.);
        let height = browser.inner_height()?.as_f64().unwrap_or(768.);
        w.window()
            .set_size(slint::LogicalSize::new(width as f32, height as f32));
        w.set_mobile(width < 800. || height < 500.);
    }

    // A stored state that exists but cannot be parsed is data loss; say so instead
    // of silently starting from an empty store.
    let stored_state = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item("vey.rust.v1").ok().flatten());
    let mut store = match stored_state {
        Some(json) => match serde_json::from_str::<Store>(&json) {
            Ok(store) => store,
            Err(_) => {
                w.set_status(
                    "Не вдалося прочитати збережений стан; починаємо з чистого аркуша".into(),
                );
                Store::default()
            }
        },
        None => Store::default(),
    };
    strip_session_urls(&mut store);
    let saved_recommendations = store.recommendations.tracks.clone();
    let saved_library = store.library_tracks();
    let a = Rc::new(RefCell::new(WebApp {
        library: saved_library,
        store,
        library_view: LibraryViewState::default(),
        page_results: HashMap::new(),
        visible: vec![],
        queue: Queue::default(),
        download_pending: HashSet::new(),
        download_progress: HashMap::new(),
        download_ids: HashMap::new(),
        download_callbacks: HashMap::new(),
        current: None,
        playlist: String::new(),
        audio: web_sys::HtmlAudioElement::new()?,
        alternatives: vec![],
        enrichment_attempts: RefCell::default(),
        kugou_supplement_attempts: HashSet::new(),
        self_ref: Default::default(),
        artwork: HashMap::new(),
        artwork_pending: HashSet::new(),
        artwork_queue: VecDeque::new(),
        artwork_failed: HashMap::new(),
        generation: 0,
        home_recommendation_generation: 0,
        home_recommendation_loading: false,
        home_recommendation_loaded: false,
        home_recommendations: saved_recommendations,
        search_index: Default::default(),
        search_cache: Default::default(),
        pending_search: None,
        lyric_generation: 0,
        playback_generation: 0,
        playback_recorded: false,
        ended: false,
        save_due: Cell::new(None),
        media_handler: None,
    }));
    a.borrow_mut().self_ref = Rc::downgrade(&a);
    let media_state = Rc::downgrade(&a);
    let media_window = w.as_weak();
    let media_handler =
        Closure::<dyn FnMut(String, f64)>::new(move |action: String, value: f64| {
            let (Some(state), Some(ui)) = (media_state.upgrade(), media_window.upgrade()) else {
                return;
            };
            match action.as_str() {
                "play" => {
                    if state.borrow().current.is_none() {
                        ui.invoke_select_track(0);
                    } else {
                        let _ = state.borrow().audio.play();
                    }
                }
                "pause" => {
                    let _ = state.borrow().audio.pause();
                }
                "nexttrack" | "previoustrack" => {
                    let next = {
                        let mut app = state.borrow_mut();
                        let previous = action == "previoustrack";
                        let next = app.queue.advance(previous, false);
                        if !previous && next.is_some() {
                            if let Some(current) = app.current.clone() {
                                let position = app.audio.current_time();
                                let duration = app.audio.duration();
                                app.store.record_skip_if_early(&current, position, duration);
                                save(&app);
                            }
                        }
                        next
                    };
                    if let Some(track) = next {
                        start(&ui, &state, track);
                    }
                }
                "seekto" => state.borrow().audio.set_current_time(value.max(0.)),
                "seekbackward" | "seekforward" => {
                    let audio = state.borrow().audio.clone();
                    audio.set_current_time(
                        (audio.current_time()
                            + if action == "seekforward" {
                                value.max(10.)
                            } else {
                                -value.max(10.)
                            })
                        .max(0.),
                    );
                }
                _ => {}
            }
        });
    install_media_session(media_handler.as_ref().unchecked_ref());
    a.borrow_mut().media_handler = Some(media_handler);
    let flush_state = Rc::downgrade(&a);
    let flush = Closure::<dyn FnMut()>::new(move || {
        if let Some(state) = flush_state.upgrade() {
            flush_save(&state.borrow());
        }
    });
    on_store_flush(flush.as_ref().unchecked_ref());
    flush.forget();
    {
        let a = a.borrow();
        crate::preferences::apply(&w, &a.store.settings);
        w.set_volume(a.store.settings.volume);
        w.set_color_mode(a.store.settings.color_mode.as_str().into());
        w.set_color_hue(a.store.settings.color_hue as f32);
        w.set_art_mode(a.store.settings.art_mode.clone().into());
        w.set_rate(a.store.settings.rate);
        w.set_lyrics_provider(a.store.settings.lyrics_provider.clone().into());
        w.set_lyrics_stage(a.store.settings.lyrics_stage);
    }
    bind_nav(&w, &a);
    bind_media(&w, &a);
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
                if newer_recommendations || newer_model {
                    state.home_recommendation_generation =
                        state.home_recommendation_generation.wrapping_add(1);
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
                    state.home_recommendation_loading = false;
                    state.home_recommendation_loaded =
                        !state.store.recommendations.tracks.is_empty();
                    ui.set_home_recommendation_loading(false);
                }
                state.home_recommendations = state.store.recommendations.tracks.clone();
                ui.set_home_recommendation_personalized(state.store.recommendations.personalized);
                state.store.offsets = cloud.offsets;
                state.store.lyrics_choices = cloud.lyrics_choices;
                state.store.settings = cloud.settings;
                state.store.downloads = cloud.downloads;
                state.store.migrate_identities();
                state.library = state.store.library_tracks();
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
                state.audio.set_volume(state.store.settings.volume as f64);
                refresh(&ui, &mut state);
                save(&state);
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
                save(&app);
                refresh(&ui, &mut app);
            }
        })
    };
    crate::discovery::install(&w, discovery_get, discovery_apply);
    let account_timer = crate::account::install(&w, account_get, account_apply);
    std::mem::forget(account_timer);
    let search_timer = slint::Timer::default();
    let weak_search = w.as_weak();
    let search_state = a.clone();
    search_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(80),
        move || {
            let Some(ui) = weak_search.upgrade() else {
                return;
            };
            let query = {
                let mut a = search_state.borrow_mut();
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
                    search(&ui, &search_state, Some(query), false);
                }
            }
        },
    );
    std::mem::forget(search_timer);
    refresh(&w, &mut a.borrow_mut());
    let saved = a.borrow().home_recommendations.clone();
    w.set_home_recommendation_personalized(a.borrow().store.recommendations.personalized);
    for track in &saved {
        load_artwork(&w, &a, track);
    }
    a.borrow_mut().home_recommendation_loaded = !saved.is_empty();
    if a.borrow()
        .store
        .recommendations
        .updated_at
        .saturating_add(3_600_000)
        <= crate::services::now_ms()
        || saved.is_empty()
    {
        request_home_recommendations(&w, &a);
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
                    request_home_recommendations(&ui, &recommendation_state);
                }
            }
        },
    );
    std::mem::forget(recommendation_timer);
    let weak = w.as_weak();
    let shared = a.clone();
    let timer = slint::Timer::default();
    let mut last_audio_error: Option<(u64, String)> = None;
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(100),
        move || {
            if let Some(w) = weak.upgrade() {
                apply_keyboard_insets(&w);
                if let Some(browser) = web_sys::window() {
                    let width = browser
                        .inner_width()
                        .ok()
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1024.);
                    let height = browser
                        .inner_height()
                        .ok()
                        .and_then(|v| v.as_f64())
                        .unwrap_or(768.);
                    let size = w.window().size().to_logical(w.window().scale_factor());
                    if (size.width as f64 - width).abs() > 1.
                        || (size.height as f64 - height).abs() > 1.
                    {
                        w.window()
                            .set_size(slint::LogicalSize::new(width as f32, height as f32));
                        w.set_mobile(width < 800. || height < 500.);
                        apply_viewport_insets(&w);
                    }
                }

                let mut a = shared.borrow_mut();
                if a.save_due
                    .get()
                    .is_some_and(|due| web_time::Instant::now() >= due)
                {
                    flush_save(&a);
                }
                let audio_error = a.audio.error().map(|error| {
                    (
                        a.playback_generation,
                        format!("Помилка аудіо ({}): {}", error.code(), error.message()),
                    )
                });
                if audio_error != last_audio_error {
                    if let Some((_, ref status)) = audio_error {
                        w.set_status(status.as_str().into());
                    }
                    last_audio_error = audio_error;
                }
                let pos = a.audio.current_time();
                let duration = a.audio.duration();
                if !a.playback_recorded
                    && pos > 0.0
                    && a.audio.error().is_none()
                    && (!a.audio.paused() || a.audio.ended())
                {
                    if let Some(track) = a.current.clone() {
                        a.playback_recorded = true;
                        a.store.record(&track);
                        save(&a);
                    }
                }
                w.set_position(pos as f32);
                if duration.is_finite() {
                    w.set_duration(duration as f32);
                }
                w.set_time_label(
                    format!("{} / {}", format_time(pos), format_time(duration)).into(),
                );
                w.set_player_state(
                    if a.audio.paused() {
                        "paused"
                    } else {
                        "playing"
                    }
                    .into(),
                );
                let duration_value = if duration.is_finite() { duration } else { 0. };
                set_media_playback(
                    !a.audio.paused(),
                    pos,
                    duration_value,
                    a.audio.playback_rate(),
                );
                if a.audio.ended() && !a.ended {
                    a.ended = true;
                    if let Some(track) = a.current.clone() {
                        a.store.record_completion(&track);
                        save(&a);
                    }
                    let next = a.queue.advance(false, true);
                    drop(a);
                    if let Some(t) = next {
                        start(&w, &shared, t);
                    }
                }
            }
        },
    );
    // The event loop retains these values on the web.
    std::mem::forget(timer);
    w.run().map_err(|e| JsValue::from_str(&e.to_string()))
}
