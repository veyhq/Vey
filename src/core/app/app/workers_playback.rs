use super::*;
pub(super) fn inspect_local_download(
    saved_path: Option<String>,
    mapped_path: Option<String>,
) -> (Option<String>, Option<String>) {
    let mapped_exists = mapped_path
        .as_ref()
        .map(|path| std::path::Path::new(path).is_file());
    let missing = mapped_path.clone().filter(|_| mapped_exists == Some(false));
    let saved = saved_path.filter(|path| {
        if mapped_path.as_ref() == Some(path) {
            mapped_exists == Some(true)
        } else {
            std::path::Path::new(path).is_file()
        }
    });
    (saved, missing)
}

pub(super) fn start(a: &Shared, w: &MainWindow, track: Track) {
    let shared = a.clone();
    let mut a = a.borrow_mut();
    if a.loading
        && a.current
            .as_ref()
            .is_some_and(|current| current.path == track.path)
    {
        return;
    }
    a.loading = true;
    a.ended = false;
    a.loaded_path.clear();
    a.lyric_generation += 1;
    if let Some(task) = a.lyric_task.take() {
        task.abort();
    }
    a.alternatives.clear();
    a.current = Some(track.clone());
    #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
    if let Some(session) = a.media_session.as_mut() {
        session.set_track(&track);
    }
    #[cfg(target_os = "android")]
    {
        let _ = crate::android::media_update(
            &serde_json::json!({
                "title": track.title, "artist": track.artist, "album": track.album,
                "duration": track.duration_secs, "position": 0.0, "playing": false, "active": true,
                "art": android_art_path(&a, &track), "action": "android.intent.action.MAIN"
            })
            .to_string(),
        );
    }
    w.set_current_downloaded(is_downloaded(&a, &track.path));
    w.set_current_downloading(a.download_pending.contains(&track.path));
    w.set_current_local(local_file(&a, &track).is_some());
    w.set_current_track_key(track.path.clone().into());
    refresh_queue_view(w, &a);
    w.set_current_video_id(track.video_id.clone().unwrap_or_default().into());
    w.set_current_clip_video_id(track.clip_video_id.clone().unwrap_or_default().into());
    w.set_current_title(track.title.clone().into());
    w.set_current_artist(track.artist.clone().into());
    w.set_current_album(track.album.clone().into());
    w.set_current_art(art_image(&a, &track));
    w.set_current_liked(a.store.is_liked(&track));
    w.set_current_disliked(a.store.is_disliked(&track));
    w.set_player_state("loading".into());
    w.set_position(0.);
    w.set_duration(track.duration_secs as f32);
    w.set_lyric_lines(model(vec![]));
    w.set_lyrics_document("".into());
    w.set_lyrics_enrichment_status("".into());
    w.set_active_lyric_index(-1);
    w.set_lyrics_status("Завантаження слів…".into());
    w.set_status("Завантаження композиції…".into());
    w.set_lyrics_offset(a.store.offset_for(&track) as i32);
    let tx = a.tx.clone();
    let audio = a.audio.clone();
    let serial = a
        .load_generation
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        + 1;
    let generation = a.load_generation.clone();
    let gate = a.load_gate.clone();
    let saved_path = local_file(&a, &track);
    let mapped_path = a.store.downloads.get(&track.path).cloned();
    if let Some(previous) = a.load_task.take() {
        previous.abort();
    }
    queue_art(&mut a, &track, true);
    a.load_task = Some(a.rt.spawn(async move {
        let (saved_path, missing) =
            tokio::task::spawn_blocking(move || inspect_local_download(saved_path, mapped_path))
                .await
                .unwrap_or_default();
        if let Some(path) = missing {
            let _ = tx.send(Event::MissingDownload(track.path.clone(), path));
        }
        let path = if let Some(path) = saved_path {
            Ok(path)
        } else if let Some(id) = &track.video_id {
            match core::ytm_cache_stream(id.clone()).await {
                Ok(Some(c)) => Ok(c.path),
                Ok(None) => Err("Потік недоступний".into()),
                Err(e) => Err(e),
            }
        } else {
            Ok(track.path.clone())
        };
        // Waiting for the decoder and its serial gate must not occupy async
        // runtime workers needed for artwork, search and lyric requests.
        let result = match path {
            Ok(p) => tokio::task::spawn_blocking(move || {
                let _guard = gate.lock().map_err(|e| e.to_string())?;
                if generation.load(std::sync::atomic::Ordering::SeqCst) != serial {
                    return Err("Скасовано".into());
                }
                core::player_load(&audio, p.clone(), true).map(|_| p)
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string())),
            Err(e) => Err(e),
        };
        let _ = tx.send(Event::Loaded(serial, track.path, result));
    }));
    drop(a);
    lyrics_request(&shared, w, false);
}
pub(super) fn lyrics_request(a: &Shared, w: &MainWindow, force: bool) {
    let mut a = a.borrow_mut();
    let Some(track) = a.current.clone() else {
        return;
    };
    if !force
        && a.lyric_task
            .as_ref()
            .is_some_and(|task| !task.is_finished())
    {
        return;
    }
    if let Some(task) = a.lyric_task.take() {
        task.abort();
    }
    a.lyric_generation += 1;
    let generation = a.lyric_generation;
    let provider = a.store.lyrics_request_provider(&track);
    #[cfg(debug_assertions)]
    eprintln!(
        "[lyrics-debug] request source={provider} refresh={force} video_id={} album_present={}",
        crate::services::track_video_id(&track).is_some(),
        !track.album.trim().is_empty()
    );
    if !force && !matches!(provider.as_str(), "betterlyrics" | "kugou") {
        if let Some(mut alts) = a
            .store
            .cached_lyrics(&track.path)
            .or_else(|| ls::migrated_cache(&a.store, &track))
        {
            #[cfg(debug_assertions)]
            eprintln!(
                "[lyrics-debug] using saved lyrics: {} variant(s)",
                alts.len()
            );
            crate::braccato::providers::normalize_alternatives(&mut alts);
            let should_supplement =
                provider == "auto" && !alts.iter().any(|alt| alt.provider == "Власні слова");
            a.alternatives = alts;
            show_preferred_lyrics(w, &a);
            if should_supplement {
                if a.kugou_supplement_attempts.len() >= 1024 {
                    a.kugou_supplement_attempts.clear();
                }
                let identity = a.store.identity_key(&track);
                if !a.kugou_supplement_attempts.contains(&identity) {
                    let tx = a.tx.clone();
                    a.lyric_task = Some(a.rt.spawn(async move {
                        let result = ls::fetch(&track, "auto", true, None).await;
                        let _ = tx.send(Event::LyricsSupplement(track.path, generation, result));
                    }));
                }
            }
            return;
        }
    }
    let tx = a.tx.clone();
    w.set_lyrics_status("Шукаємо слова пісні…".into());
    a.lyric_task = Some(a.rt.spawn(async move {
        let jwt = ls::JwtCache::load().token();
        let preview_tx = tx.clone();
        let path = track.path.clone();
        let result = ls::fetch_with_interactive_auth(&track, &provider, force, jwt, move |alts| {
            let _ = preview_tx.send(Event::LyricsPreview(path.clone(), generation, alts));
        })
        .await;
        let jwt = ls::JwtCache::load();
        let _ = tx.send(Event::Lyrics(track.path, generation, result, jwt));
    }));
}
pub(super) fn show_preferred_lyrics(w: &MainWindow, a: &App) {
    let index = a
        .current
        .as_ref()
        .map(|t| a.store.preferred_lyrics_index(t, &a.alternatives))
        .unwrap_or(0);
    show_lyrics(w, a, index);
}
pub(super) fn show_lyrics(w: &MainWindow, a: &App, index: usize) {
    let Some(alt) = a.alternatives.get(index) else {
        return;
    };
    let mut enriched = alt.clone();
    w.set_lyrics_enrichment_status("".into());
    if !a.snapshot {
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
                let tx = a.tx.clone();
                a.rt.spawn(async move {
                    let result = crate::lyrics_translation::fetch(&request).await;
                    let _ = tx.send(Event::Enriched(key, result));
                });
            }
        }
    }
    let display = crate::braccato::visible_layers(
        &enriched,
        a.store.settings.lyrics_romanization,
        a.store.settings.lyrics_translation,
    );
    let alt = &display;
    w.set_providers(model(
        a.alternatives
            .iter()
            .map(|l| format!("{} · {:?}", l.provider, l.sync_type).into())
            .collect(),
    ));
    w.set_lyrics_credits(alt.lyrics.songwriters.join(" · ").into());
    w.set_lyrics_timed(crate::braccato::effective_sync_type(alt) != LyricsSyncType::Plain);
    w.set_lyrics_word_timed(matches!(
        crate::braccato::effective_sync_type(alt),
        LyricsSyncType::Word | LyricsSyncType::RichSync
    ));
    w.set_provider_index(index as i32);
    w.set_lyrics_status(format!("{} · натисніть рядок, щоб перейти", alt.provider).into());
    let duration_ms = (a
        .current
        .as_ref()
        .map(|t| t.duration_secs)
        .unwrap_or(0.)
        .max(0.)
        * 1000.) as i64;
    // WebView host reads the canonical document; keep native Slint rows as fallback.
    w.set_lyrics_document(crate::braccato::web_document(alt, duration_ms).into());
    w.set_lyric_lines(model(crate::braccato::rows(alt, duration_ms)));
}
pub(super) fn selected(a: &App, index: i32) -> Option<Track> {
    if index < 0 {
        a.current.clone()
    } else {
        a.visible.get(index as usize).cloned()
    }
}
/// Resolve a track-action index against the list it was opened from. The
/// player's up-next queue and the visible page list have separate index spaces,
/// so the dialog records which one it came from.
pub(super) fn action_track(a: &App, index: i32, from_queue: bool) -> Option<Track> {
    if from_queue {
        a.queue.tracks.get(index.max(0) as usize).cloned()
    } else {
        selected(a, index)
    }
}
pub(super) fn selected_library_tracks(a: &App) -> Vec<Track> {
    let tracks = a
        .library
        .iter()
        .cloned()
        .chain(a.store.excluded_library_tracks());
    deduplicate_tracks(tracks)
        .into_iter()
        .filter(|track| {
            a.library_view
                .selected
                .contains(&a.store.identity_key(track))
        })
        .collect()
}
pub(super) fn report(w: &MainWindow, result: Result<(), String>) {
    if let Err(e) = result {
        w.set_status(e.into());
    }
}

#[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
pub(super) fn handle_media_event(a: &Shared, w: &MainWindow, event: souvlaki::MediaControlEvent) {
    use souvlaki::{MediaControlEvent as E, SeekDirection};
    match event {
        E::Play => {
            let app = a.borrow();
            if app.current.is_none() {
                drop(app);
                w.invoke_select_track(0);
            } else {
                report(w, core::player_play(&app.audio));
            }
        }
        E::Pause | E::Stop => report(w, core::player_pause(&a.borrow().audio)),
        E::Toggle => {
            let app = a.borrow();
            if app.current.is_none() {
                drop(app);
                w.invoke_select_track(0);
            } else {
                report(w, core::player_toggle(&app.audio).map(|_| ()));
            }
        }
        E::Previous => {
            if w.get_position() > 3. {
                report(w, a.borrow().audio.seek(0.));
            } else {
                let track = a.borrow_mut().queue.advance(true, false);
                if let Some(track) = track {
                    start(a, w, track);
                }
            }
        }
        E::Next => {
            let next = {
                let mut app = a.borrow_mut();
                let next = app.queue.advance(false, false);
                if next.is_some() {
                    if let Some(current) = app.current.clone() {
                        app.store.record_skip_if_early(
                            &current,
                            f64::from(w.get_position()),
                            f64::from(w.get_duration()),
                        );
                        persist(w, &app);
                    }
                }
                next
            };
            if let Some(track) = next {
                start(a, w, track);
            }
        }
        E::SetPosition(position) => {
            report(w, a.borrow().audio.seek(position.0.as_secs_f64()));
        }
        E::SeekBy(direction, duration) => {
            let delta = duration.as_secs_f64()
                * if direction == SeekDirection::Forward {
                    1.
                } else {
                    -1.
                };
            let target = (w.get_position() as f64 + delta).clamp(0., w.get_duration() as f64);
            report(w, a.borrow().audio.seek(target));
        }
        E::Seek(direction) => {
            let delta = if direction == SeekDirection::Forward {
                10.
            } else {
                -10.
            };
            let target = (w.get_position() as f64 + delta).clamp(0., w.get_duration() as f64);
            report(w, a.borrow().audio.seek(target));
        }
        _ => {}
    }
}

#[cfg(target_os = "android")]
pub(super) fn handle_android_media_event(a: &Shared, w: &MainWindow, raw: &str) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return;
    };
    match value
        .get("action")
        .and_then(|action| action.as_str())
        .unwrap_or("")
    {
        "video-failed" => {
            if value.get("trackKey").and_then(|key| key.as_str())
                == Some(w.get_current_track_key().as_str())
            {
                w.set_video_error_track(w.get_current_track_key());
            }
        }
        "play" => {
            let app = a.borrow();
            if app.current.is_none() {
                drop(app);
                w.invoke_select_track(0);
            } else {
                report(w, core::player_play(&app.audio));
            }
        }
        "pause" => report(w, core::player_pause(&a.borrow().audio)),
        "next" | "previous" => {
            let previous = value["action"] == "previous";
            let track = {
                let mut app = a.borrow_mut();
                let track = app.queue.advance(previous, false);
                if !previous && track.is_some() {
                    if let Some(current) = app.current.clone() {
                        if let Ok(status) = app.audio.status() {
                            app.store.record_skip_if_early(
                                &current,
                                status.position,
                                status.duration,
                            );
                            persist(w, &app);
                        }
                    }
                }
                track
            };
            if let Some(track) = track {
                start(a, w, track);
            }
        }
        "seek" => {
            let seconds = value
                .get("position")
                .and_then(|position| position.as_f64())
                .unwrap_or(0.)
                / 1000.;
            report(w, a.borrow().audio.seek(seconds));
        }
        _ => {}
    }
}
