use super::*;
#[wasm_bindgen(start)]
pub fn run() -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    // Pin the software renderer on web. With backend-default + winit on
    // wasm32, Slint tries femtovg/WebGL first; anywhere WebGL context
    // creation fails (blocked GPU, enterprise policy, some VMs) the window
    // comes up black with no error — the reported "just black screen".
    // The software renderer draws into the same canvas via 2D and always
    // works; the player shell is light enough that this costs nothing
    // visible.
    //
    // Do NOT "simplify" this back to std::env::set_var("SLINT_BACKEND", ..):
    // on wasm32-unknown-unknown std env mutation always panics ("cannot set
    // env vars on this platform"), which killed run() before MainWindow::new
    // and blanked the page. BackendSelector::select() is the supported
    // replacement: it installs the winit backend with the software renderer
    // before any component exists, and it fills any still-unset field from
    // SLINT_BACKEND when readable (on wasm the read is Err/None, so the
    // programmatic pin stands; explicit .backend_name()/.renderer_name()
    // would win over env anyway). The earlier UA gate (skip the pin on
    // browsers whose UA lookup fails) is dropped: pinning software
    // unconditionally is safe everywhere WebGL-less rendering matters.
    //
    // Fallback policy: if select() fails (e.g. a future build without the
    // software renderer feature), continue with the default backend rather
    // than aborting startup — a possibly-black GPU path beats no player.
    if let Err(e) = slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()
    {
        web_sys::console::warn_1(
            &format!("renderer pin failed, using default backend: {e}").into(),
        );
    }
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
    // PC-parity audio element setup: attach to the document (detached
    // elements are the fragile configuration on Safari/iOS), preload eagerly,
    // and initialize engine volume/rate from settings up front instead of
    // only on the first track start.
    let audio_element = web_sys::HtmlAudioElement::new()?;
    audio_element.set_preload("auto");
    if let Some(document) = web_sys::window().and_then(|win| win.document()) {
        if let Some(body) = document.body() {
            let _ = body.append_child(&audio_element);
        }
    }
    audio_element.set_volume(store.settings.volume.clamp(0., 1.) as f64);
    audio_element.set_playback_rate(clamp_rate(store.settings.rate));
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
        audio: audio_element,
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
        pending_play: false,
        pending_seek: None,
        playback_retries: 0,
        save_due: Cell::new(None),
        media_handler: None,
    }));
    w.set_theme_file_supported(true);
    // The web player has no CDP/browser-cookie YTM login; the UI copy for
    // music connections is intentionally unavailable here (use public
    // playlist link import instead).
    w.set_music_supported(false);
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
                    } else if state.borrow().audio.paused() {
                        // MediaSession handlers run with transient activation:
                        // play_and_watch clears pending_play on success and
                        // re-arms it on a fresh policy rejection.
                        state.borrow_mut().pending_play = false;
                        let generation = state.borrow().playback_generation;
                        play_and_watch(&ui, &state, generation);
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
                "seekto" => {
                    let mut state = state.borrow_mut();
                    seek_to(&mut state, value);
                }
                "seekbackward" | "seekforward" => {
                    let mut state = state.borrow_mut();
                    let delta = if action == "seekforward" {
                        value.max(10.)
                    } else {
                        -value.max(10.)
                    };
                    let target = state.audio.current_time() + delta;
                    seek_to(&mut state, target);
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
        w.set_video_quality(a.store.settings.video_quality.clone().into());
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
                state
                    .audio
                    .set_volume(state.store.settings.volume.clamp(0., 1.) as f64);
                state
                    .audio
                    .set_playback_rate(clamp_rate(state.store.settings.rate));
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

                // `a` is an Option so the fatal-error recovery below can drop
                // it before calling start/play_and_watch (which re-borrow);
                // the rest of the tick then re-acquires through `shared`.
                let mut a_opt = Some(shared.borrow_mut());
                let mut a = a_opt.as_mut().unwrap();
                // A fresh non-fatal state for the current track re-arms the
                // one-shot error recovery for the next failure.
                if a.audio.error().is_none() && a.playback_retries > 0 && !a.pending_play {
                    a.playback_retries = 0;
                }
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
                // PC-parity stream recovery: a fatal error on the *current*
                // generation (expired googlevideo URL, transient 403/404)
                // re-resolves the track once (fresh /api/audio fetch) keeping
                // the position; a second failure records a skip and advances
                // the queue exactly like track end, instead of stranding a
                // dead track forever.
                // The recovery branches below end this tick early (they call
                // start/play_and_watch, which re-borrow the state), so the
                // guard drops at the block end in every path; the remaining
                // poll work runs only on the non-recovery path.
                let mut recovered = false;
                #[allow(clippy::needless_borrows_for_generic_args)]
                if a.audio.error().is_some() && a.current.is_some() && !a.ended {
                    let track = a.current.clone().unwrap();
                    let position = a.audio.current_time();
                    if a.playback_retries == 0 {
                        a.playback_retries = 1;
                        let src = match track.video_id.as_deref().filter(|id| !id.trim().is_empty())
                        {
                            Some(id) => audio_url(id),
                            None => {
                                let local = file_url(&track.path);
                                if local.is_empty() {
                                    track.path.clone()
                                } else {
                                    local
                                }
                            }
                        };
                        if !src.trim().is_empty() {
                            a.audio.set_src(&src);
                            a.audio.load();
                            if position.is_finite() && position > 0. {
                                a.pending_seek = Some(position);
                            }
                            let generation = a.playback_generation;
                            recovered = true;
                            a_opt.take();
                            play_and_watch(&w, &shared, generation);
                        }
                    } else if a.playback_retries == 1 {
                        a.playback_retries = 2;
                        let duration = a.audio.duration();
                        a.store.record_skip_if_early(&track, position, duration);
                        save(&a);
                        let next = a.queue.advance(false, true);
                        recovered = true;
                        a_opt.take();
                        if let Some(t) = next {
                            start(&w, &shared, t);
                        }
                    }
                }
                if recovered {
                    // Recovery handed off to start/play_and_watch, which own
                    // this tick's state changes; the next 100ms tick resumes
                    // the regular poll.
                    return;
                }
                // Re-bind the guard for the rest of the tick (recovery paths
                // took it via a_opt.take() and returned above).
                let mut a = a_opt.as_mut().unwrap();
                // Deferred seek lands once metadata is available.
                if a.pending_seek.is_some() && a.audio.ready_state() >= 1 {
                    let target = a.pending_seek.take().unwrap();
                    seek_to(&mut a, target);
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
