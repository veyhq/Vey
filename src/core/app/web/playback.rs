use super::*;
pub(super) fn show_preferred_lyrics(w: &MainWindow, a: &WebApp) {
    let index = a
        .current
        .as_ref()
        .map(|t| a.store.preferred_lyrics_index(t, &a.alternatives))
        .unwrap_or(0);
    show_lyrics(w, a, index);
}
pub(super) fn show_lyrics(w: &MainWindow, a: &WebApp, index: usize) {
    if let Some(alt) = a.alternatives.get(index) {
        let mut enriched = alt.clone();
        w.set_lyrics_enrichment_status("".into());
        if let Some(request) = crate::lyrics_translation::Request::for_song(
            alt,
            &a.store.settings,
            a.current.as_ref().and_then(|t| t.video_id.clone()),
        ) {
            request.apply(
                &crate::lyrics_translation::Enrichment {
                    lines: vec![Default::default(); request.lines.len()],
                },
                &mut enriched,
            );
            let key = request.key();
            if let Some(value) = a.store.lyrics_enrichment.get(&key) {
                request.apply(value, &mut enriched);
            } else if request.needs_network(alt)
                && a.enrichment_attempts.borrow_mut().insert(key.clone())
            {
                w.set_lyrics_enrichment_status(
                    if request.translation {
                        "Перекладаємо слова…"
                    } else {
                        "Романізуємо слова…"
                    }
                    .into(),
                );
                let weak = w.as_weak();
                let state = a.self_ref.clone();
                spawn_local(async move {
                    let result = async {
                        reqwest::Client::new()
                            .post(api("/api/lyrics/enrich"))
                            .json(&request)
                            .send()
                            .await
                            .map_err(|e| e.to_string())?
                            .error_for_status()
                            .map_err(|e| e.to_string())?
                            .json::<crate::lyrics_translation::Enrichment>()
                            .await
                            .map_err(|e| e.to_string())
                    }
                    .await;
                    let (Some(w), Some(state)) = (weak.upgrade(), state.upgrade()) else {
                        return;
                    };
                    let mut a = state.borrow_mut();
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
                                if let Some(key) = a.store.lyrics_enrichment.keys().next().cloned()
                                {
                                    a.store.lyrics_enrichment.remove(&key);
                                }
                            }
                            a.store.lyrics_enrichment.insert(key.clone(), value);
                            a.enrichment_attempts.borrow_mut().remove(&key);
                            save(&a);
                            if current_key.as_ref() == Some(&key) {
                                show_lyrics(&w, &a, index);
                            }
                        }
                        Err(_) => {
                            if current_key.as_ref() == Some(&key) {
                                w.set_lyrics_enrichment_status(
                                    if request.translation {
                                        "Переклад недоступний. Спробуйте оновити слова."
                                    } else {
                                        "Романізація недоступна. Спробуйте оновити слова."
                                    }
                                    .into(),
                                );
                            }
                        }
                    }
                });
            }
        }
        let display = crate::vey_lrc_core::visible_layers(
            &enriched,
            a.store.settings.lyrics_romanization,
            a.store.settings.lyrics_translation,
        );
        let alt = &display;
        w.set_lyrics_credits(alt.lyrics.songwriters.join(" · ").into());
        let unison = alt.provider.eq_ignore_ascii_case("unison");
        w.set_lyrics_source_url(
            if unison {
                alt.source_url.clone().unwrap_or_default()
            } else {
                String::new()
            }
            .into(),
        );
        w.set_lyrics_submitter(
            if unison {
                alt.submitter.clone().unwrap_or_default()
            } else {
                String::new()
            }
            .into(),
        );
        w.set_lyrics_submitter_url(
            if unison {
                alt.submitter_url.clone().unwrap_or_default()
            } else {
                String::new()
            }
            .into(),
        );
        w.set_lyrics_timed(crate::vey_lrc_core::effective_sync_type(alt) != LyricsSyncType::Plain);
        w.set_lyrics_word_timed(matches!(
            crate::vey_lrc_core::effective_sync_type(alt),
            LyricsSyncType::Word | LyricsSyncType::RichSync
        ));
        w.set_provider_index(index as i32);
        w.set_providers(model(
            a.alternatives
                .iter()
                .map(|a| a.provider.clone().into())
                .collect(),
        ));
        w.set_lyrics_status(alt.provider.clone().into());
        let duration_ms = (a
            .current
            .as_ref()
            .map(|t| t.duration_secs)
            .unwrap_or(0.)
            .max(0.)
            * 1000.) as i64;
        w.set_lyric_lines(model(crate::vey_lrc_core::rows(alt, duration_ms)));
    }
}
pub(super) fn request_lyrics(w: &MainWindow, a: &Rc<RefCell<WebApp>>) {
    request_lyrics_with_refresh(w, a, false);
}
pub(super) fn request_lyrics_with_refresh(w: &MainWindow, a: &Rc<RefCell<WebApp>>, refresh: bool) {
    let Some(track) = a.borrow().current.clone() else {
        return;
    };
    let generation = {
        let mut state = a.borrow_mut();
        state.lyric_generation += 1;
        state.lyric_generation
    };
    let mut provider = a.borrow().store.lyrics_request_provider(&track);
    let mut supplement = false;
    let cached = { a.borrow().store.cached_lyrics(&track.path) };
    if let Some(alts) = cached
        .filter(|alts| !alts.is_empty())
        .filter(|_| !refresh && matches!(provider.as_str(), "" | "auto"))
    {
        let should_supplement =
            provider == "auto" && crate::vey_lrc_core::providers::should_supplement_kugou(&alts);
        let mut state = a.borrow_mut();
        state.alternatives = alts;
        if should_supplement {
            if state.kugou_supplement_attempts.len() >= 1024 {
                state.kugou_supplement_attempts.clear();
            }
            let identity = state.store.identity_key(&track);
            supplement = state.kugou_supplement_attempts.insert(identity);
        }
        drop(state);
        show_preferred_lyrics(w, &a.borrow());
        if !supplement {
            return;
        }
        provider = "kugou".into();
    }
    let weak = w.as_weak();
    let state = a.clone();
    spawn_local(async move {
        let result = reqwest::Client::new()
            .post(api("/api/lyrics"))
            .query(&[
                ("provider", provider),
                ("refresh", (refresh || supplement).to_string()),
            ])
            .json(&track)
            .send()
            .await;
        if let Some(w) = weak.upgrade() {
            let a = state.borrow();
            if a.current.as_ref().map(|t| &t.path) != Some(&track.path)
                || a.lyric_generation != generation
            {
                return;
            }
            match result {
                Ok(r) if r.status().is_success() => {
                    drop(a);
                    match r.json::<Vec<LyricsAlternative>>().await {
                        Ok(alts) => {
                            let mut a = state.borrow_mut();
                            if a.current.as_ref().map(|t| &t.path) == Some(&track.path)
                                && a.lyric_generation == generation
                            {
                                let alts =
                                    crate::vey_lrc_core::providers::merge_refreshed_alternatives(
                                        alts,
                                        &a.alternatives,
                                    );
                                if alts.is_empty() {
                                    // Never cache an empty result: it would
                                    // poison future lookups for 30 days and
                                    // leave no chance to retry later.
                                    drop(a);
                                    if !supplement {
                                        w.set_lyrics_status(
                                            "Слова недоступні. Можна вставити власні.".into(),
                                        );
                                    }
                                } else {
                                    a.store.cache_lyrics(track.path.clone(), alts.clone());
                                    a.alternatives = alts;
                                    save(&a);
                                    show_preferred_lyrics(&w, &a);
                                }
                            }
                        }
                        Err(_) if !supplement => w.set_lyrics_status("Помилка формату слів".into()),
                        Err(_) => {}
                    }
                }
                _ if !supplement => {
                    w.set_lyrics_status("Слова недоступні. Можна вставити власні.".into())
                }
                _ => {}
            }
        }
    });
}
pub(super) fn start(w: &MainWindow, a: &Rc<RefCell<WebApp>>, track: Track) {
    let mut state = a.borrow_mut();
    // PC source precedence (workers_playback): a downloaded/local file wins
    // over re-streaming. file_url() is empty for remote yt:// identities.
    let local_file = file_url(&track.path);
    let src = if !local_file.trim().is_empty() {
        local_file
    } else {
        track
            .video_id
            .as_deref()
            .filter(|id| !id.trim().is_empty())
            .map(audio_url)
            .unwrap_or_else(|| {
                if track.path.starts_with("browser://") || track.path.starts_with("cloud://") {
                    file_url(&track.path)
                } else if track.path.starts_with("yt://") {
                    // No video_id and no local file: a yt:// identity is not a
                    // playable URL on web (and never was on PC either).
                    String::new()
                } else {
                    track.path.clone()
                }
            })
    };
    if src.trim().is_empty() {
        w.set_status("Файл недоступний · повторно прив’яжіть його".into());
        return;
    }
    state.playback_generation = state.playback_generation.wrapping_add(1);
    state.playback_recorded = false;
    state.pending_play = false;
    state.pending_seek = None;
    state.playback_retries = 0;
    let generation = state.playback_generation;
    state.audio.set_src(&src);
    state.audio.load();
    state
        .audio
        .set_volume(state.store.settings.volume.clamp(0., 1.) as f64);
    state
        .audio
        .set_playback_rate(clamp_rate(state.store.settings.rate));
    state.ended = false;
    state.current = Some(track.clone());
    state.alternatives.clear();
    w.set_status("".into());
    w.set_current_track_key(track.path.clone().into());
    refresh_queue_view(w, &state);
    w.set_current_video_id(track.video_id.clone().unwrap_or_default().into());
    w.set_current_clip_video_id(track.clip_video_id.clone().unwrap_or_default().into());
    w.set_current_title(track.title.clone().into());
    w.set_current_artist(track.artist.clone().into());
    w.set_current_album(track.album.clone().into());
    w.set_current_liked(state.store.is_liked(&track));
    w.set_current_disliked(state.store.is_disliked(&track));
    w.set_current_downloaded(!file_url(&track.path).is_empty());
    w.set_current_local(!file_url(&track.path).is_empty());
    w.set_current_art(state.artwork.get(&track.path).cloned().unwrap_or_default());
    set_media_metadata(
        &track.title,
        &track.artist,
        &track.album,
        &track.thumbnail_url,
        track.duration_secs,
    );
    w.set_position(0.);
    w.set_duration(if track.duration_secs.is_finite() {
        track.duration_secs.max(0.) as f32
    } else {
        0.
    });
    w.set_lyric_lines(model(vec![]));
    w.set_lyrics_enrichment_status("".into());
    w.set_active_lyric_index(-1);
    w.set_lyrics_status("Завантаження слів…".into());
    w.set_lyrics_offset(state.store.offset_for(&track) as i32);
    drop(state);
    load_artwork(w, a, &track);
    play_and_watch(w, a, generation);
    request_lyrics(w, a);
}
pub(super) fn search(w: &MainWindow, a: &Rc<RefCell<WebApp>>, query: Option<String>, radio: bool) {
    let mut state = a.borrow_mut();
    state.generation += 1;
    let generation = state.generation;
    let is_search = query.is_some();
    let weak = w.as_weak();
    let shared = a.clone();
    let cache_key = query.clone();
    let cached = query.as_ref().and_then(|q| state.search_cache.get(q));
    w.set_status("Завантаження з YouTube Music…".into());
    let url = if let Some(q) = query {
        format!("/api/search?q={}", js_sys::encode_uri_component(&q))
    } else if radio {
        format!(
            "/api/browse?radio=1&v={}",
            state
                .current
                .as_ref()
                .and_then(|t| t.video_id.as_deref())
                .unwrap_or("")
        )
    } else {
        "/api/browse".into()
    };
    drop(state);
    spawn_local(async move {
        let result = if let Some(rows) = cached {
            Ok(rows)
        } else {
            match reqwest::get(api(&url)).await {
                Ok(r) if r.status().is_success() => {
                    r.json::<Vec<Track>>().await.map_err(|e| e.to_string())
                }
                Ok(r) => Err(format!("HTTP {}", r.status())),
                Err(e) => Err(e.to_string()),
            }
        };
        if let Some(w) = weak.upgrade() {
            let mut a = shared.borrow_mut();
            if a.generation != generation {
                return;
            }
            match result {
                Ok(rows) => {
                    if let Some(key) = cache_key {
                        a.search_cache.put(&key, rows.clone());
                    }
                    if is_search {
                        a.visible = crate::services::deduplicate_tracks(
                            a.visible.clone().into_iter().chain(rows.iter().cloned()),
                        );
                    } else {
                        a.visible = crate::services::deduplicate_tracks(rows.clone());
                    }
                    refresh(&w, &mut a);
                    w.set_status("".into());
                }
                Err(_) => w.set_status(
                    "YouTube Music недоступний. Запустіть Vey --web-server для мережевих функцій."
                        .into(),
                ),
            }
        }
    });
}

pub(super) fn request_home_recommendations(w: &MainWindow, state: &Rc<RefCell<WebApp>>) {
    let (generation, profile) = {
        let mut app = state.borrow_mut();
        if app.home_recommendation_loading {
            return;
        }
        app.home_recommendation_generation = app.home_recommendation_generation.wrapping_add(1);
        app.home_recommendation_loading = true;
        (
            app.home_recommendation_generation,
            crate::home::recommendation_profile(&app.store, app.current.as_ref()),
        )
    };
    w.set_home_recommendation_loading(true);
    w.set_home_recommendation_failed(false);
    let weak = w.as_weak();
    let shared = state.clone();
    spawn_local(async move {
        let result = async {
            let blueberry = crate::home::blueberry_candidates().await;
            let resolved = join_all(profile.seeds.iter().cloned().map(|track| async move {
                if let Some(id) = crate::services::track_video_id(&track) {
                    return Some(id.to_string());
                }
                let query = crate::home::recommendation_query(&track)?;
                let search_url = format!("/api/match?q={}", js_sys::encode_uri_component(&query));
                let response = reqwest::get(api(&search_url)).await.ok()?;
                let response = response.error_for_status().ok()?;
                let candidates = response.json::<Vec<Track>>().await.ok()?;
                crate::home::select_public_seed(&track, candidates)
            }))
            .await;
            let mut seen_seeds = HashSet::new();
            let seed_ids: Vec<_> = resolved
                .into_iter()
                .flatten()
                .filter(|id| seen_seeds.insert(id.clone()))
                .collect();

            let mut batches = join_all(seed_ids.into_iter().map(|id| async move {
                let response = reqwest::get(api(&format!("/api/browse?radio=1&v={id}")))
                    .await
                    .ok()?
                    .error_for_status()
                    .ok()?;
                response.json::<Vec<Track>>().await.ok()
            }))
            .await
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();

            if !blueberry.is_empty() {
                batches.insert(0, blueberry);
            }
            let mut tracks = crate::home::rank_recommendations(batches, &profile, 12);
            let personalized = !profile.seeds.is_empty() && !tracks.is_empty();
            if tracks.is_empty() {
                let response = reqwest::get(api("/api/browse?radio=1"))
                    .await
                    .map_err(|error| error.to_string())?
                    .error_for_status()
                    .map_err(|error| error.to_string())?;
                let general = response
                    .json::<Vec<Track>>()
                    .await
                    .map_err(|error| error.to_string())?;
                tracks = crate::home::rank_recommendations(vec![general], &profile, 12);
            }
            Ok::<_, String>((tracks, personalized))
        }
        .await;
        let Some(w) = weak.upgrade() else {
            return;
        };
        let mut app = shared.borrow_mut();
        if app.home_recommendation_generation != generation {
            return;
        }
        app.home_recommendation_loading = false;
        app.home_recommendation_loaded = true;
        w.set_home_recommendation_loading(false);
        let tracks = match result {
            Ok((tracks, personalized)) if !tracks.is_empty() => {
                app.store.recommendations.updated_at = crate::services::now_ms();
                app.store.recommendations.personalized = personalized;
                app.store.recommendations.tracks = tracks.clone();
                save(&app);
                app.home_recommendations = tracks;
                let current = app.current.as_ref().map(|track| track.path.clone());
                app.artwork_queue
                    .retain(|track| current.as_ref() == Some(&track.path));
                w.set_home_recommendation_failed(false);
                w.set_home_recommendation_personalized(personalized);
                app.home_recommendations.clone()
            }
            Ok(_) | Err(_) => {
                if app.home_recommendations.is_empty() {
                    let tracks = crate::home::local_recommendations(&app.store, 12);
                    if tracks.is_empty() {
                        w.set_home_recommendation_failed(true);
                        vec![]
                    } else {
                        app.home_recommendations = tracks;
                        app.store.recommendations.updated_at = crate::services::now_ms();
                        app.store.recommendations.personalized = false;
                        app.store.recommendations.tracks = app.home_recommendations.clone();
                        save(&app);
                        w.set_home_recommendation_personalized(false);
                        w.set_home_recommendation_failed(false);
                        app.home_recommendations.clone()
                    }
                } else {
                    w.set_home_recommendation_failed(false);
                    app.home_recommendations.clone()
                }
            }
        };
        refresh(&w, &mut app);
        drop(app);
        for track in tracks {
            load_artwork(&w, &shared, &track);
        }
    });
}
