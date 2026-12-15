use super::*;
pub(super) fn bind_media(w: &MainWindow, a: &Rc<RefCell<WebApp>>) {
    macro_rules! bind {($method:ident, |$ui:ident,$state:ident $(,$arg:ident)*| $body:block)=>{{let weak=w.as_weak();let shared=a.clone();w.$method(move|$($arg),*|{if let Some($ui)=weak.upgrade(){let $state=&shared;$body}});}};}
    bind!(on_queue_track, |ui, state, index, play_next| {
        let mut a = state.borrow_mut();
        if let Some(track) = selected(&a, index) {
            if play_next {
                if a.current.is_none() {
                    a.queue.insert_next([track]);
                    a.queue.index = Some(0);
                    let first = a.queue.tracks.first().cloned();
                    drop(a);
                    if let Some(first) = first {
                        start(&ui, &state, first);
                    }
                    return;
                }
                a.queue.insert_next([track]);
            } else {
                a.queue.append([track]);
            }
            refresh(&ui, &mut a);
            ui.set_status(
                if play_next {
                    "Додано наступною композицією"
                } else {
                    "Додано до черги"
                }
                .into(),
            );
        }
    });
    bind!(on_move_list_item, |ui, state, index, delta| {
        let mut a = state.borrow_mut();
        let from = index.max(0) as usize;
        let to = (from as i32 + delta).max(0) as usize;
        let moved = match ui.get_active_view().as_str() {
            "queue" => a.queue.move_item(from, to),
            "playlist" => {
                let id = a.playlist.clone();
                let moved = a.store.move_playlist_track(&id, from, to);
                if moved {
                    if let Some(playlist) = a.store.playlists.iter().find(|item| item.id == id) {
                        let keys: Vec<_> = a
                            .queue
                            .tracks
                            .iter()
                            .map(|track| a.store.identity_key(track))
                            .collect();
                        if keys == playlist.tracks {
                            a.queue.move_item(from, to);
                        }
                    }
                }
                moved
            }
            _ => false,
        };
        if moved {
            save(&a);
            refresh(&ui, &mut a);
        }
    });
    bind!(on_move_queue_item, |ui, state, index, delta| {
        let mut a = state.borrow_mut();
        let from = index.max(0) as usize;
        let to = (from as i32 + delta).max(0) as usize;
        if a.queue.move_item(from, to) {
            save(&a);
            refresh(&ui, &mut a);
        }
    });
    bind!(on_remove_queue_item, |ui, state, index| {
        let mut a = state.borrow_mut();
        if a.queue.remove(index.max(0) as usize).is_some() {
            refresh(&ui, &mut a);
        }
    });
    bind!(on_clear_queue, |ui, state| {
        let mut a = state.borrow_mut();
        a.queue.clear();
        refresh(&ui, &mut a);
        ui.set_status("Чергу очищено. Поточне відтворення триває.".into());
    });
    bind!(on_create_playlist, |ui, state, name| {
        let mut a = state.borrow_mut();
        if let Some(id) = a.store.create_playlist(&name) {
            if ui.get_bulk_adding_to_new_playlist() {
                let selected = selected_library_tracks(&a);
                for track in selected {
                    a.store.remember(track.clone());
                    a.store.playlist_add_track(&id, &track);
                }
                a.library_view.selected.clear();
            } else if ui.get_adding_to_new_playlist() {
                let pending_index = ui.get_library_action_index();
                let selected_track = if pending_index >= 0 {
                    action_track(&a, pending_index, ui.get_track_action_from_queue())
                } else {
                    a.current.clone()
                };
                if let Some(track) = selected_track {
                    a.store.remember(track.clone());
                    a.store.playlist_add_track(&id, &track);
                }
            }
        }
        ui.set_library_action_index(-1);
        save(&a);
        refresh(&ui, &mut a);
    });
    bind!(on_rename_playlist, |ui, state, name| {
        let mut a = state.borrow_mut();
        let id = a.playlist.clone();
        if a.store.rename_playlist(&id, &name) {
            ui.set_playlist_title(name.trim().into());
            save(&a);
            refresh(&ui, &mut a);
            drop(a);
            if ui.get_account_signed_in() {
                ui.invoke_account_command("push".into());
            }
        } else {
            ui.set_status("Введіть назву плейлиста".into());
        }
    });
    bind!(on_open_playlist, |ui, state, id| {
        let mut a = state.borrow_mut();
        a.playlist = id.to_string();
        ui.set_active_view("playlist".into());
        if let Some(p) = a.store.playlists.iter().find(|p| p.id == a.playlist) {
            ui.set_playlist_title(p.name.clone().into());
        }
        refresh(&ui, &mut a);
    });
    bind!(on_play_playlist, |ui, state, id| {
        let track = {
            let mut a = state.borrow_mut();
            a.playlist = id.to_string();
            ui.set_active_view("playlist".into());
            refresh(&ui, &mut a);
            a.queue.shuffle = a.store.settings.shuffle;
            a.queue.repeat = a.store.settings.repeat.clone();
            let visible = a.visible.clone();
            a.queue.select(visible, 0)
        };
        if let Some(track) = track {
            start(&ui, &state, track);
        }
    });
    bind!(on_add_to_playlist, |ui, state, id| {
        let mut a = state.borrow_mut();
        let pending_index = ui.get_library_action_index();
        let selected_track = if pending_index >= 0 {
            action_track(&a, pending_index, ui.get_track_action_from_queue())
        } else {
            a.current.clone()
        };
        if let Some(t) = selected_track {
            a.store.remember(t.clone());
            a.store.playlist_add_track(&id, &t);
            save(&a);
            refresh(&ui, &mut a);
        }
        ui.set_library_action_index(-1);
    });
    bind!(on_remove_from_playlist, |ui, state, index| {
        let mut a = state.borrow_mut();
        let id = a.playlist.clone();
        if let Some(t) = a.visible.get(index.max(0) as usize).cloned() {
            let identity = a.store.identity_key(&t);
            if let Some(p) = a.store.playlists.iter_mut().find(|p| p.id == id) {
                let position = index.max(0) as usize;
                if p.tracks
                    .get(position)
                    .is_some_and(|path| path == &t.path || path == &identity)
                {
                    p.tracks.remove(position);
                    p.updated_at = crate::services::now_ms();
                }
            }
            save(&a);
            refresh(&ui, &mut a);
        }
    });
    bind!(on_delete_playlist, |ui, state| {
        let mut a = state.borrow_mut();
        let id = a.playlist.clone();
        a.store.playlists.retain(|p| p.id != id);
        save(&a);
        ui.set_active_view("library".into());
        refresh(&ui, &mut a);
    });
    bind!(on_set_playlist_public, |ui, state, is_public| {
        let mut a = state.borrow_mut();
        let id = a.playlist.clone();
        if let Some(p) = a.store.playlists.iter_mut().find(|p| p.id == id) {
            p.is_public = is_public;
            p.updated_at = crate::services::now_ms();
            save(&a);
            refresh(&ui, &mut a);
            drop(a);
            if ui.get_account_signed_in() {
                if ui.get_account_busy() {
                    ui.set_status(
                        "Saved. Sync the library after the current account operation finishes"
                            .into(),
                    );
                } else {
                    ui.invoke_account_command("push".into());
                    ui.set_status(if is_public {
                        "Playlist published; library sync started".into()
                    } else {
                        "Playlist hidden; library sync started".into()
                    });
                }
            } else {
                ui.set_status(if is_public {
                    "Playlist marked public. Connect your Vey account to show it on your profile"
                        .into()
                } else {
                    "Playlist hidden from your profile".into()
                });
            }
        }
    });
    bind!(on_request_lyrics, |ui, state| {
        request_lyrics(&ui, state);
    });
    bind!(on_refresh_lyrics, |ui, state| {
        {
            let mut a = state.borrow_mut();
            a.enrichment_attempts.borrow_mut().clear();
            if let Some(alt) = a.alternatives.get(ui.get_provider_index().max(0) as usize) {
                if let Some(request) = crate::lyrics_translation::Request::for_song(
                    alt,
                    &a.store.settings,
                    a.current.as_ref().and_then(|t| t.video_id.clone()),
                ) {
                    a.store.lyrics_enrichment.remove(&request.key());
                }
            }
            show_lyrics(&ui, &a, ui.get_provider_index().max(0) as usize);
        }
        let current = { state.borrow().current.clone() };
        if let Some(t) = current {
            state.borrow_mut().store.lyrics_cache.remove(&t.path);
        }
        request_lyrics_with_refresh(&ui, state, true);
    });
    bind!(on_choose_provider, |ui, state, index| {
        let mut a = state.borrow_mut();
        let index = index.max(0) as usize;
        if let (Some(track), Some(alt)) = (a.current.clone(), a.alternatives.get(index).cloned()) {
            a.store.remember_lyrics_choice(&track, &alt);
            save(&a);
            show_lyrics(&ui, &a, index);
        }
    });
    bind!(on_adjust_offset, |ui, state, delta| {
        let mut a = state.borrow_mut();
        if let Some(t) = a.current.clone() {
            let key = a.store.identity_key(&t);
            let fallback = (key != t.path)
                .then(|| a.store.offsets.remove(&t.path))
                .flatten();
            let v = a
                .store
                .offsets
                .entry(key)
                .or_insert_with(|| fallback.unwrap_or(0));
            *v = (*v + delta as i64).clamp(-60000, 60000);
            ui.set_lyrics_offset(*v as i32);
            save(&a);
        }
    });
    bind!(on_import_lyrics, |ui, state, raw| {
        let mut a = state.borrow_mut();
        if let Some(vid) = extract_youtube_video_id_from_paste(&raw) {
            if let Some(mut track) = a.current.clone() {
                track.video_id = Some(vid);
                a.current = Some(track.clone());
                a.store.lyrics_cache.remove(&track.path);
                a.alternatives.clear();
                drop(a);
                ui.set_lyrics_status("Шукаємо слова пісні…".into());
                request_lyrics_with_refresh(&ui, state, true);
                return;
            }
        }
        let Some((mut lyrics, format, sync_type)) = parse_payload(&raw) else {
            ui.set_status("Не вдалося розібрати слова пісні".into());
            return;
        };
        if sync_type != LyricsSyncType::Plain {
            complete_timing(
                &mut lyrics,
                (a.current
                    .as_ref()
                    .map(|t| t.duration_secs)
                    .unwrap_or(0.)
                    .max(0.)
                    * 1000.) as u64,
            );
        }
        a.lyric_generation += 1;
        a.alternatives = vec![LyricsAlternative {
            provider: "Власні слова".into(),
            sync_type,
            format: format.into(),
            lyrics,

            ..Default::default()
        }];
        if let Some(track) = a.current.clone() {
            let alts = a.alternatives.clone();
            a.store.remember_lyrics_choice(&track, &alts[0]);
            a.store.cache_lyrics(track.path, alts);
            save(&a);
        }
        show_lyrics(&ui, &a, 0);
    });
    bind!(on_copy_lyrics, |_ui, state| {
        let a = state.borrow();
        if let Some(alt) = a.alternatives.get(_ui.get_provider_index().max(0) as usize) {
            let text = crate::lyrics::serialize_lrc(&alt.lyrics);
            if let Some(w) = web_sys::window() {
                let _ = w.navigator().clipboard().write_text(&text);
            }
        }
    });
    bind!(
        on_lyric_mode_changed,
        |_ui, state, stage, reduced, passive| {
            let mut a = state.borrow_mut();
            a.store.settings.lyrics_stage = stage;
            a.store.settings.lyrics_reduced_motion = reduced;
            a.store.settings.lyrics_passive_scroll = passive;
            save(&a);
        }
    );

    crate::lyric_appearance::install(w);
    bind!(on_apply_lyric_style, |ui, state| {
        if let Err(error) = crate::lyric_appearance::draft(&ui) {
            ui.set_lyric_style_status(error.into());
            ui.set_lyric_draft_valid(false);
            return;
        }
        let mut a = state.borrow_mut();
        a.store.settings.lyrics_theme_css = ui.get_lyric_theme_source().to_string();
        a.store.settings.lyrics_font_family = ui.get_lyric_font_family().to_string();
        a.store.settings.theme_sun = ui.get_theme_sun_draft().to_string();
        a.store.settings.theme_entire_player = ui.get_theme_entire_player_draft();
        crate::themes::apply_settings(&ui, &a.store.settings);
        save(&a);
        ui.set_dialog("".into());
    });
    bind!(on_import_theme_file, |ui, _state| {
        let weak = ui.as_weak();
        spawn_local(async move {
            if let Ok(text) = JsFuture::from(read_sun_file()).await {
                let text = text.as_string().unwrap_or_default();
                if text.is_empty() {
                    return;
                }
                if text.len() > 65536 {
                    if let Some(w) = weak.upgrade() {
                        w.set_lyric_style_status("Файл теми перевищує 64 KiB".into());
                    }
                    return;
                }
                let (_, warnings) = crate::theme_engine::parse_sun(&text);
                if let Some(w) = weak.upgrade() {
                    w.set_theme_sun_draft(text.into());
                    w.set_lyric_style_status(if warnings.is_empty() {
                        "Тему *.sun завантажено".into()
                    } else {
                        warnings.join("; ").into()
                    });
                    crate::lyric_appearance::preview(&w);
                }
            }
        });
    });
    bind!(on_export_theme_file, |ui, state| {
        let draft = ui.get_theme_sun_draft().to_string();
        let text = if draft.trim().is_empty() {
            let stored = state.borrow().store.settings.theme_sun.clone();
            if stored.trim().is_empty() {
                let preset = crate::theme_engine::default_theme();
                crate::theme_engine::sun_to_text(&crate::theme_engine::sun_from_preset(&preset))
            } else {
                stored
            }
        } else {
            draft
        };
        download_sun(&text);
    });
    bind!(on_provider_changed, |ui, state, value| {
        state.borrow_mut().store.settings.lyrics_provider = value.to_string();
        save(&state.borrow());
        request_lyrics_with_refresh(&ui, state, true);
    });
    bind!(on_radio, |ui, state| {
        ui.set_active_view("explore".into());
        search(&ui, state, None, true);
    });
    bind!(on_open_external_url, |_ui, _state, url| {
        let url = url.to_string();
        if url.starts_with("https://unison.betterlyrics.org/") {
            if let Some(w) = web_sys::window() {
                let _ = w.open_with_url_and_target(&url, "_blank");
            }
        }
    });
    bind!(on_open_login, |_ui, _state| {
        if let Some(w) = web_sys::window() {
            let _ = w.open_with_url_and_target("https://music.youtube.com/", "_blank");
        }
    });
    bind!(on_backup, |_ui, state| {
        if let Ok(json) = serde_json::to_string_pretty(&state.borrow().store) {
            download_json(&json);
        }
    });
    bind!(on_migrate, |ui, state| {
        let weak = ui.as_weak();
        let shared = state.clone();
        spawn_local(async move {
            if let Ok(json) = JsFuture::from(read_json()).await {
                if let Some(w) = weak.upgrade() {
                    let mut a = shared.borrow_mut();
                    match a.store.migrate(&json.as_string().unwrap_or_default()) {
                        Ok(n) => {
                            save(&a);
                            refresh(&w, &mut a);
                            w.set_status(format!("Перенесено {n} записів").into());
                        }
                        Err(e) => w.set_status(e.into()),
                    }
                }
            }
        });
    });
    bind!(on_restore, |ui, state| {
        let weak = ui.as_weak();
        let shared = state.clone();
        spawn_local(async move {
            if let Ok(json) = JsFuture::from(read_json()).await {
                if let Some(w) = weak.upgrade() {
                    match serde_json::from_str::<Store>(&json.as_string().unwrap_or_default()) {
                        Ok(s) if s.version == 1 => {
                            let mut a = shared.borrow_mut();
                            a.store = s;
                            crate::preferences::apply(&w, &a.store.settings);
                            w.set_color_mode(a.store.settings.color_mode.as_str().into());
                            w.set_color_hue(a.store.settings.color_hue as f32);
                            // Re-apply every settings-backed value, matching the
                            // native startup/restore path; otherwise volume,
                            // shuffle, repeat, art mode and lyric options stay
                            // stale until the next interaction.
                            w.set_volume(a.store.settings.volume);
                            w.set_rate(a.store.settings.rate);
                            w.set_shuffle(a.store.settings.shuffle);
                            w.set_repeat_mode(a.store.settings.repeat.clone().into());
                            w.set_art_mode(a.store.settings.art_mode.clone().into());
                            w.set_lyrics_provider(a.store.settings.lyrics_provider.clone().into());
                            w.set_lyrics_stage(a.store.settings.lyrics_stage);
                            w.set_lyrics_reduced_motion(a.store.settings.lyrics_reduced_motion);
                            w.set_lyrics_passive_scroll(a.store.settings.lyrics_passive_scroll);
                            save(&a);
                            refresh(&w, &mut a);
                        }
                        _ => w.set_status("Некоректний файл резервної копії".into()),
                    }
                }
            }
        });
    });
    bind!(on_clear_history, |ui, state| {
        let mut a = state.borrow_mut();
        a.store.history.clear();
        save(&a);
        refresh(&ui, &mut a);
    });
    bind!(on_change_art_mode, |ui, state| {
        let mut a = state.borrow_mut();
        a.store.settings.art_mode = if ui.get_art_mode() == "cover" {
            "clip"
        } else {
            "cover"
        }
        .into();
        ui.set_art_mode(a.store.settings.art_mode.clone().into());
        save(&a);
    });
    bind!(on_set_video_quality, |ui, state, quality| {
        let quality = quality.to_string();
        if !matches!(quality.as_str(), "auto" | "240" | "360" | "480") {
            return;
        }
        let mut a = state.borrow_mut();
        a.store.settings.video_quality = quality.into();
        ui.set_video_quality(a.store.settings.video_quality.clone().into());
        save(&a);
    });
    bind!(on_relink_track, |ui, state, index| {
        // The action may come from the player's up-next queue, whose index space
        // differs from the page's visible rows.
        let old = action_track(&state.borrow(), index, ui.get_track_action_from_queue());
        let Some(old) = old.filter(|track| !crate::services::key_is_remote(&track.path)) else {
            return;
        };
        let old_path = old.path.clone();
        let weak = ui.as_weak();
        let shared = state.clone();
        spawn_local(async move {
            let picked = JsFuture::from(pick_single_file()).await;
            let json = picked
                .ok()
                .and_then(|value| value.as_string())
                .unwrap_or_default();
            if json.is_empty() {
                return;
            }
            let replacement = match serde_json::from_str::<Track>(&json) {
                Ok(track) => track,
                Err(error) => {
                    if let Some(ui) = weak.upgrade() {
                        ui.set_status(
                            format!("Не вдалося прочитати вибраний файл: {error}").into(),
                        );
                    }
                    return;
                }
            };
            if let Some(ui) = weak.upgrade() {
                let mut app = shared.borrow_mut();
                let old_key = app.store.identity_key(&old);
                if app.store.relink_local_path(&old_path, replacement.clone()) {
                    if old_path != replacement.path {
                        unlink_file(&old_path);
                    }
                    let new_key = app.store.identity_key(&replacement);
                    if app.library_view.selected.remove(&old_key) {
                        app.library_view.selected.insert(new_key);
                    }
                    for queued in &mut app.queue.tracks {
                        if queued.path == old_path {
                            *queued = replacement.clone();
                        }
                    }
                    app.library = app.store.library_tracks();
                    save(&app);
                    ui.set_status(
                        "Файл повторно прив’язано; збережені списки й уподобання залишилися".into(),
                    );
                    refresh(&ui, &mut app);
                    drop(app);
                    load_artwork(&ui, &shared, &replacement);
                } else {
                    ui.set_status("Не вдалося знайти цей запис у бібліотеці".into());
                }
            }
        });
        ui.set_status("Виберіть файл для відновлення композиції".into());
    });
    bind!(on_download, |ui, state, index| {
        let track = action_track(&state.borrow(), index, ui.get_track_action_from_queue());
        let Some(track) = track else {
            return;
        };
        let path = track.path.clone();
        let active_download = { state.borrow().download_ids.get(&path).cloned() };
        if let Some(id) = active_download {
            cancel_download(&id);
            let mut app = state.borrow_mut();
            app.download_pending.remove(&path);
            app.download_progress.remove(&path);
            app.download_ids.remove(&path);
            app.download_callbacks.remove(&path);
            crate::track_model::update_path(&ui, &path, |row| {
                row.downloading = false;
                row.download_progress = -1;
            });
            if app
                .current
                .as_ref()
                .is_some_and(|current| current.path == path)
            {
                ui.set_current_downloading(false);
                ui.set_current_download_progress(-1);
            }
            ui.set_status("Завантаження скасовано".into());
            return;
        }
        let Some(id) = track.video_id.clone() else {
            ui.set_status("Файл уже доступний локально".into());
            return;
        };
        let filename = format!("{} - {}.m4a", track.artist, track.title);
        let weak = ui.as_weak();
        let shared = state.clone();
        let progress_path = path.clone();
        let progress_weak = ui.as_weak();
        let progress_state = state.clone();
        let callback = Closure::<dyn FnMut(f64)>::new(move |value| {
            let Some(ui) = progress_weak.upgrade() else {
                return;
            };
            let mut app = progress_state.borrow_mut();
            if !app.download_pending.contains(&progress_path) {
                return;
            }
            let progress = if value >= 0.0 {
                (value as i32).clamp(0, 100)
            } else {
                -1
            };
            if app
                .download_progress
                .get(&progress_path)
                .copied()
                .unwrap_or(-1)
                != progress
            {
                app.download_progress
                    .insert(progress_path.clone(), progress);
                crate::track_model::update_path(&ui, &progress_path, |row| {
                    row.downloading = true;
                    row.download_progress = progress;
                });
                if app
                    .current
                    .as_ref()
                    .is_some_and(|current| current.path == progress_path)
                {
                    ui.set_current_downloading(true);
                    ui.set_current_download_progress(progress);
                }
            }
        });
        let promise = download_track(&id, &filename, callback.as_ref().unchecked_ref());
        {
            let mut app = state.borrow_mut();
            app.download_pending.insert(path.clone());
            app.download_progress.insert(path.clone(), -1);
            app.download_ids.insert(path.clone(), id);
            app.download_callbacks.insert(path.clone(), callback);
        }
        crate::track_model::update_path(&ui, &path, |row| {
            row.downloading = true;
            row.download_progress = -1;
        });
        if state
            .borrow()
            .current
            .as_ref()
            .is_some_and(|current| current.path == path)
        {
            ui.set_current_downloading(true);
            ui.set_current_download_progress(-1);
        }
        ui.set_status("Підготовка завантаження…".into());
        spawn_local(async move {
            let result = JsFuture::from(promise).await;
            if let Some(ui) = weak.upgrade() {
                let mut app = shared.borrow_mut();
                let was_pending = app.download_pending.remove(&path);
                app.download_progress.remove(&path);
                app.download_ids.remove(&path);
                app.download_callbacks.remove(&path);
                crate::track_model::update_path(&ui, &path, |row| {
                    row.downloading = false;
                    row.download_progress = -1;
                });
                if app
                    .current
                    .as_ref()
                    .is_some_and(|current| current.path == path)
                {
                    ui.set_current_downloading(false);
                    ui.set_current_download_progress(-1);
                }
                if was_pending {
                    if result.is_ok() {
                        ui.set_status("Файл передано браузеру для збереження".into());
                    } else {
                        let error = result
                            .err()
                            .and_then(|error| error.as_string())
                            .unwrap_or_else(|| "невідома помилка".into());
                        ui.set_status(format!("Завантаження не вдалося: {error}").into());
                    }
                }
            }
        });
    });

    bind!(on_add_path, |ui, _state, _kind, _path| {
        ui.set_status("У браузері виберіть файли кнопкою «Додати файли»".into());
    });
    bind!(on_import_browser_cookies, |ui, _state| {
        ui.set_status(
            "Імпорт браузерних cookie недоступний у веб-плеєрі. Імпортуйте публічне посилання плейлиста YouTube Music."
                .into(),
        );
    });
    bind!(on_sync_tags, |ui, _state| {
        ui.set_status("Редагування тегів доступне у нативній версії".into());
    });
    bind!(on_restore_tags, |ui, _state| {
        ui.set_status("Відновлення тегів доступне у нативній версії".into());
    });
}

fn extract_youtube_video_id_from_paste(raw: &str) -> Option<String> {
    let token = raw.split_whitespace().next()?;
    if raw.split_whitespace().nth(1).is_some() {
        return None;
    }
    let without_scheme = token.split_once("://")?.1;
    let (host, rest) = without_scheme
        .find(['/', '?', '#'])
        .map_or((without_scheme, ""), |idx| {
            (&without_scheme[..idx], &without_scheme[idx..])
        });
    let host = host
        .split('@')
        .next()?
        .split(':')
        .next()?
        .to_ascii_lowercase();
    let path = rest.split(['?', '#']).next().unwrap_or_default();
    let query_str = rest
        .split_once('?')
        .map(|(_, q)| q.split('#').next().unwrap_or(q))
        .unwrap_or_default();
    let segments: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let id = match host.as_str() {
        "youtu.be" => segments.first().copied(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" => query_str
            .split('&')
            .find_map(|pair| pair.strip_prefix("v="))
            .or_else(|| {
                segments
                    .windows(2)
                    .find(|parts| matches!(parts[0], "embed" | "shorts" | "live"))
                    .map(|parts| parts[1])
            }),
        _ => None,
    }?;
    crate::services::video_id(id).then(|| id.to_owned())
}
