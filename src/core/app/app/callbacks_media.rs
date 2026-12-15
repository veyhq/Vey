use super::*;
pub(super) fn bind_media(w: &MainWindow, a: &Shared) {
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
                        start(&state, &ui, first);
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
            persist(&ui, &a);
            refresh(&ui, &mut a);
        }
    });
    bind!(on_move_queue_item, |ui, state, index, delta| {
        let mut a = state.borrow_mut();
        let from = index.max(0) as usize;
        let to = (from as i32 + delta).max(0) as usize;
        if a.queue.move_item(from, to) {
            persist(&ui, &a);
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
    #[cfg(not(target_os = "android"))]
    bind!(on_relink_track, |ui, state, index| {
        let old = {
            let a = state.borrow();
            action_track(&a, index, ui.get_track_action_from_queue())
        };
        let Some(old) = old else {
            return;
        };
        let old_path = old.path.clone();
        let tx = state.borrow().tx.clone();
        tokio::task::spawn_blocking(move || {
            let result = (|| -> Result<Track, String> {
                let path = crate::dialogs::FileDialog::new()
                    .add_filter("Музика", &["mp3", "flac", "wav", "m4a", "opus", "ogg"])
                    .pick_file()
                    .ok_or_else(|| "Файл не вибрано".to_string())?;
                let scan = core::scan_library(vec![core::LibrarySource {
                    id: "relink".into(),
                    kind: core::LibrarySourceKind::File,
                    path: path.to_string_lossy().into_owned(),
                }]);
                let meta = scan.tracks.into_iter().next().ok_or_else(|| {
                    "У вибраному файлі не знайдено підтримувану композицію".to_string()
                })?;
                Ok(Track {
                    path: meta.path,
                    title: meta.title,
                    artist: meta.artist,
                    album: meta.album,
                    duration_secs: meta.duration_secs,
                    video_id: meta.video_id,
                    thumbnail_url: String::new(),
                    ..Default::default()
                })
            })();
            let _ = tx.send(Event::Relink(old_path, result));
        });
        ui.set_status("Виберіть файл для відновлення композиції".into());
    });
    #[cfg(target_os = "android")]
    bind!(on_relink_track, |ui, state, _index| {
        ui.set_status("Оновлюємо доступні файли пристрою…".into());
        scan(state, &ui);
    });
    #[cfg(target_os = "android")]
    bind!(on_add_source, |ui, state, _kind| {
        // Shared audio is discovered by MediaStore, not a desktop path picker.
        scan(state, &ui);
    });
    #[cfg(not(target_os = "android"))]
    bind!(on_add_source, |ui, state, kind| {
        let paths = if kind == "folder" {
            crate::dialogs::FileDialog::new()
                .pick_folder()
                .map(|p| vec![p])
        } else {
            crate::dialogs::FileDialog::new()
                .add_filter("Музика", &["mp3", "flac", "wav", "m4a", "opus", "ogg"])
                .pick_files()
        };
        if let Some(paths) = paths {
            let mut a = state.borrow_mut();
            for path in paths {
                let id = format!("source-{}-{}", now_ms(), a.store.sources.len());
                a.store.sources.push(Source {
                    id,
                    kind: kind.to_string(),
                    path: path.to_string_lossy().into_owned(),
                });
            }
            a.store.sources = normalize_sources(std::mem::take(&mut a.store.sources));
            persist(&ui, &a);
            drop(a);
            scan(state, &ui);
        }
    });
    bind!(on_add_path, |ui, state, kind, path| {
        if !path.trim().is_empty() {
            let mut a = state.borrow_mut();
            a.store.sources.push(Source {
                id: format!("source-{}", now_ms()),
                kind: kind.to_string(),
                path: path.to_string(),
            });
            a.store.sources = normalize_sources(std::mem::take(&mut a.store.sources));
            persist(&ui, &a);
            drop(a);
            scan(state, &ui);
        }
    });
    bind!(on_remove_source, |ui, state, index| {
        let mut a = state.borrow_mut();
        if index >= 0 && (index as usize) < a.store.sources.len() {
            a.store.sources.remove(index as usize);
            if let Some(cancellation) = a.scan_cancel.take() {
                cancellation.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            a.scanning = false;
            persist(&ui, &a);
            drop(a);
            scan(state, &ui);
        }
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
                // The action may have been opened from the player's up-next queue,
                // which has its own index space; resolve it the same way the
                // track-actions dialog does.
                let selected_track =
                    action_track(&a, pending_index, ui.get_track_action_from_queue());
                if let Some(track) = selected_track {
                    a.store.remember(track.clone());
                    a.store.playlist_add_track(&id, &track);
                }
            }
            persist(&ui, &a);
            refresh(&ui, &mut a);
        }
        ui.set_library_action_index(-1);
    });
    bind!(on_rename_playlist, |ui, state, name| {
        let mut a = state.borrow_mut();
        let id = a.playlist.clone();
        if a.store.rename_playlist(&id, &name) {
            ui.set_playlist_title(name.trim().into());
            persist(&ui, &a);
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
        if id == "liked" {
            ui.set_active_view("liked".into());
        } else if id == "history" {
            ui.set_active_view("home".into());
        } else {
            a.playlist = id.to_string();
            ui.set_active_view("playlist".into());
            if let Some(p) = a.store.playlists.iter().find(|p| p.id == a.playlist) {
                ui.set_playlist_title(p.name.clone().into());
            }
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
            start(&state, &ui, track);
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
            persist(&ui, &a);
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
            persist(&ui, &a);
            refresh(&ui, &mut a);
        }
    });
    bind!(on_delete_playlist, |ui, state| {
        let mut a = state.borrow_mut();
        let id = a.playlist.clone();
        a.store.playlists.retain(|p| p.id != id);
        persist(&ui, &a);
        let destination = if cfg!(target_os = "android") {
            "playlists"
        } else {
            "library"
        };
        ui.set_active_view(destination.into());
        refresh(&ui, &mut a);
    });
    bind!(on_set_playlist_public, |ui, state, is_public| {
        let mut a = state.borrow_mut();
        let id = a.playlist.clone();
        if let Some(p) = a.store.playlists.iter_mut().find(|p| p.id == id) {
            p.is_public = is_public;
            p.updated_at = crate::services::now_ms();
            persist(&ui, &a);
            refresh(&ui, &mut a);
            drop(a);
            if ui.get_account_signed_in() {
                if ui.get_account_busy() {
                    ui.set_status(
                        "Зміни збережено. Після поточної операції синхронізуйте бібліотеку".into(),
                    );
                } else {
                    ui.invoke_account_command("push".into());
                    ui.set_status(if is_public {
                        "Плейлист опубліковано; синхронізацію бібліотеки запущено".into()
                    } else {
                        "Плейлист приховано; синхронізацію бібліотеки запущено".into()
                    });
                }
            } else {
                ui.set_status(if is_public {
                    "Плейлист позначено публічним. Під’єднайте акаунт Vey для показу у профілі"
                        .into()
                } else {
                    "Плейлист приховано з профілю".into()
                });
            }
        }
    });
    bind!(on_request_lyrics, |ui, state| {
        if state.borrow().alternatives.is_empty() {
            lyrics_request(state, &ui, false);
        }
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
        lyrics_request(state, &ui, true);
    });
    bind!(on_choose_provider, |ui, state, index| {
        let mut a = state.borrow_mut();
        let index = index.max(0) as usize;
        if let (Some(track), Some(alt)) = (a.current.clone(), a.alternatives.get(index).cloned()) {
            a.store.remember_lyrics_choice(&track, &alt);
            persist(&ui, &a);
            show_lyrics(&ui, &a, index);
        }
    });
    bind!(on_adjust_offset, |ui, state, delta| {
        let mut a = state.borrow_mut();
        if let Some(t) = a.current.clone() {
            let key = a.store.identity_key(&t);
            let value = a.store.offsets.entry(key).or_default();
            *value = (*value + delta as i64).clamp(-60000, 60000);
            ui.set_lyrics_offset(*value as i32);
            persist(&ui, &a);
        }
    });

    bind!(
        on_lyric_mode_changed,
        |ui, state, stage, reduced, passive| {
            let mut a = state.borrow_mut();
            a.store.settings.lyrics_stage = stage;
            a.store.settings.lyrics_reduced_motion = reduced;
            a.store.settings.lyrics_passive_scroll = passive;
            persist(&ui, &a);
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
        persist(&ui, &a);
        ui.set_dialog("".into());
    });
    bind!(on_import_theme_file, |ui, _state| {
        if let Some(path) = crate::dialogs::FileDialog::new()
            .add_filter("Vey theme", &["sun"])
            .pick_file()
        {
            match std::fs::read_to_string(&path) {
                Ok(text) if text.len() <= 65536 => {
                    let (_, warnings) = crate::theme_engine::parse_sun(&text);
                    ui.set_theme_sun_draft(text.into());
                    ui.set_lyric_style_status(if warnings.is_empty() {
                        "Тему *.sun завантажено".into()
                    } else {
                        warnings.join("; ").into()
                    });
                    crate::lyric_appearance::preview(&ui);
                }
                Ok(_) => ui.set_lyric_style_status("Файл теми перевищує 64 KiB".into()),
                Err(error) => ui.set_lyric_style_status(error.to_string().into()),
            }
        }
    });
    bind!(on_export_theme_file, |ui, state| {
        let draft = ui.get_theme_sun_draft().to_string();
        let text = if draft.trim().is_empty() {
            state.borrow().store.settings.theme_sun.clone()
        } else {
            draft
        };
        let text = if text.trim().is_empty() {
            let a = state.borrow();
            let bytes = a.store.settings.lyrics_theme_css.clone();
            drop(a);
            let theme = crate::theme_engine::sun_from_preset(&crate::theme_engine::default_theme());
            let _ = &bytes;
            crate::theme_engine::sun_to_text(&theme)
        } else {
            text
        };
        let tx = state.borrow().tx.clone();
        state.borrow().rt.spawn_blocking(move || {
            let result = crate::dialogs::FileDialog::new()
                .add_filter("Vey theme", &["sun"])
                .set_file_name("vey-theme.sun")
                .save_file()
                .map(|path| std::fs::write(path, text.as_bytes()).map_err(|e| e.to_string()))
                .transpose()
                .and_then(|value| value.ok_or_else(|| "Скасовано".to_string()).map(|_| ()))
                .map_err(|e| e.to_string());
            let _ = tx.send(super::Event::Message(match result {
                Ok(()) => "Тему збережено у файл *.sun".to_string(),
                Err(e) => e,
            }));
        });
    });
    bind!(on_import_lyric_font, |ui, _state| {
        if let Some(path) = crate::dialogs::FileDialog::new()
            .add_filter("TTF / OTF", &["ttf", "otf"])
            .pick_file()
        {
            match crate::native_lyric_fonts::import(&path) {
                Ok(family) => {
                    ui.set_lyric_font_family(family.into());
                    crate::lyric_appearance::preview(&ui);
                }
                Err(error) => ui.set_lyric_style_status(error.into()),
            }
        }
    });
    bind!(on_provider_changed, |ui, state, value| {
        let mut a = state.borrow_mut();
        a.store.settings.lyrics_provider = value.to_string();
        persist(&ui, &a);
        drop(a);
        lyrics_request(state, &ui, true);
    });
    bind!(on_import_lyrics, |ui, state, raw| {
        let mut a = state.borrow_mut();
        if let Some(t) = a.current.clone() {
            if let Some(urls) = ls::extract_track_urls(&raw) {
                a.lyric_generation += 1;
                let generation = a.lyric_generation;
                if let Some(task) = a.lyric_task.take() {
                    task.abort();
                }
                a.alternatives.clear();
                let tx = a.tx.clone();
                ui.set_lyrics_status("Шукаємо слова пісні…".into());
                a.lyric_task = Some(a.rt.spawn(async move {
                    let result = ls::fetch_from_urls(&t, &urls).await;
                    let _ = tx.send(Event::Lyrics(t.path, generation, result));
                }));
            } else if let Some((mut parsed, format, sync_type)) = crate::lyrics::parse_payload(&raw)
            {
                if sync_type != LyricsSyncType::Plain {
                    crate::lyrics::complete_timing(
                        &mut parsed,
                        (t.duration_secs.max(0.) * 1000.) as u64,
                    );
                }
                a.lyric_generation += 1;
                if let Some(task) = a.lyric_task.take() {
                    task.abort();
                }
                a.alternatives = vec![LyricsAlternative {
                    provider: "Власні слова".into(),
                    sync_type,
                    format: format.into(),
                    lyrics: parsed,

                    ..Default::default()
                }];
                let alts = a.alternatives.clone();
                a.store.remember_lyrics_choice(&t, &alts[0]);
                a.store.cache_lyrics(t.path.clone(), alts);
                persist(&ui, &a);
                report(&ui, ls::save_cache(&t, &a.alternatives));
                show_lyrics(&ui, &a, 0);
            } else {
                ui.set_lyrics_status("Не вдалося розібрати слова".into());
            }
        }
    });
    bind!(on_copy_lyrics, |ui, state| {
        let a = state.borrow();
        if let Some(alt) = a.alternatives.get(ui.get_provider_index().max(0) as usize) {
            let _text = crate::lyrics::serialize_lrc(&alt.lyrics);
            #[cfg(not(target_os = "android"))]
            if let Ok(mut clipboard) = arboard::Clipboard::new() {
                report(&ui, clipboard.set_text(_text).map_err(|e| e.to_string()));
            }
        }
    });
    bind!(on_download, |ui, state, index| {
        let mut a = state.borrow_mut();
        if let Some(t) = action_track(&a, index, ui.get_track_action_from_queue()) {
            if a.download_pending.remove(&t.path) {
                a.download_generations.remove(&t.path);
                if let Some(task) = a.download_tasks.remove(&t.path) {
                    task.abort();
                }
                a.download_progress.remove(&t.path);
                refresh_media_row(&ui, &a, &t.path);
                ui.set_status("Завантаження скасовано".into());
                return;
            }
            let saved_path = local_file(&a, &t);
            let mapped_path = a.store.downloads.get(&t.path).cloned();
            if t.video_id.is_some() || saved_path.is_some() {
                if !a.download_pending.insert(t.path.clone()) {
                    return;
                }
                let tx = a.tx.clone();
                let download_key = t.path.clone();
                a.download_serial = a.download_serial.wrapping_add(1);
                let serial = a.download_serial;
                a.download_generations.insert(download_key.clone(), serial);
                a.download_progress.insert(download_key.clone(), -1);
                let progress_key = download_key.clone();
                refresh_media_row(&ui, &a, &t.path);
                ui.set_status("Перевірка та завантаження файлу…".into());
                let task = a.rt.spawn(async move {
                    let (saved, missing) = tokio::task::spawn_blocking(move || {
                        inspect_local_download(saved_path, mapped_path)
                    })
                    .await
                    .unwrap_or_default();
                    if let Some(path) = missing {
                        let _ = tx.send(Event::MissingDownload(t.path.clone(), path));
                    }
                    if let Some(path) = saved {
                        let _ = tx.send(Event::DownloadLocal(t.path, serial, path));
                        return;
                    }
                    let Some(id) = t.video_id.clone() else {
                        let _ = tx.send(Event::Downloaded(t, serial, Ok(None)));
                        return;
                    };
                    let progress_tx = tx.clone();
                    let result = core::ytm_download_track_with_cover_progress(
                        id,
                        t.title.clone(),
                        t.artist.clone(),
                        Some(t.album.clone()),
                        Some(t.thumbnail_url.clone()),
                        move |current, total| {
                            let _ = progress_tx.send(Event::DownloadProgress(
                                progress_key.clone(),
                                serial,
                                current,
                                total,
                            ));
                        },
                    )
                    .await;
                    let _ = tx.send(Event::Downloaded(t, serial, result));
                });
                a.download_tasks.insert(download_key, task.abort_handle());
            }
        }
    });
    bind!(on_choose_cover, |_ui, state| {
        let a = state.borrow();
        let Some(track) = a.current.clone() else {
            return;
        };
        let Some(path) = local_file(&a, &track) else {
            return;
        };
        let tx = a.tx.clone();
        a.rt.spawn_blocking(move || {
            let result = (|| -> Result<Option<image::RgbaImage>, String> {
                let Some(selected) = crate::dialogs::FileDialog::new()
                    .add_filter("Обкладинки", &["jpg", "jpeg", "png", "webp"])
                    .pick_file()
                else {
                    return Ok(None);
                };
                if std::fs::metadata(&selected)
                    .map_err(|e| e.to_string())?
                    .len()
                    > crate::artwork::MAX_BYTES as u64
                {
                    return Err("Обкладинка завелика".into());
                }
                let bytes = std::fs::read(selected).map_err(|e| e.to_string())?;
                crate::media_library::replace_cover(std::path::Path::new(&path), &bytes)?;
                let img = crate::artwork::decode(&bytes)?;
                for key in [&path, &track.path] {
                    crate::artwork::store_image(key, &img);
                }
                Ok(Some(img))
            })();
            match result {
                Ok(Some(img)) => {
                    let _ = tx.send(Event::Art(path, Ok(img.clone())));
                    let _ = tx.send(Event::Art(track.path, Ok(img)));
                    let _ = tx.send(Event::Message("Обкладинку збережено у файл".into()));
                }
                Ok(None) => {}
                Err(e) => {
                    let _ = tx.send(Event::Message(e));
                }
            }
        });
    });
    bind!(on_save_cover, |_ui, state| {
        let a = state.borrow();
        let Some(track) = a.current.clone() else {
            return;
        };
        let local = local_file(&a, &track);
        let tx = a.tx.clone();
        a.rt.spawn(async move {
            let destination = tokio::task::spawn_blocking(|| {
                crate::dialogs::FileDialog::new()
                    .add_filter("JPEG", &["jpg"])
                    .set_file_name("cover.jpg")
                    .save_file()
            })
            .await;
            let Ok(Some(destination)) = destination else {
                return;
            };
            let result = async {
                let bytes = if let Some(path) = local {
                    tokio::task::spawn_blocking(move || crate::artwork::local(&path))
                        .await
                        .map_err(|e| e.to_string())?
                        .ok_or("У файлі немає обкладинки")?
                } else if !track.thumbnail_url.is_empty() {
                    crate::media_library::fetch_cover(&track.thumbnail_url).await?
                } else {
                    return Err("Обкладинка недоступна".into());
                };
                tokio::task::spawn_blocking(move || {
                    let bytes = crate::media_library::jpeg(&bytes)?;
                    std::fs::write(destination, bytes).map_err(|e| e.to_string())
                })
                .await
                .map_err(|e| e.to_string())?
            }
            .await;
            let _ = tx.send(Event::Message(match result {
                Ok(()) => "Обкладинку збережено".into(),
                Err(e) => e,
            }));
        });
    });
    bind!(on_radio, |ui, state| {
        ui.set_active_view("explore".into());
        browse(state, &ui, None, true);
    });
    bind!(on_open_external_url, |_ui, _state, url| {
        let url = url.to_string();
        if url.starts_with("https://unison.betterlyrics.org/") {
            let _ = crate::native::open_url(&url);
        }
    });
    bind!(on_open_login, |ui, state| {
        report(&ui, core::open_ytm_login());
        // Callback half of the sign-in: YouTube Music opens in the system
        // browser; once the user signs in, the browser stores the session and
        // this watcher adopts it without a second action. Silent unless the
        // stored session actually changed, so an existing pairing never
        // produces a spurious "connected" message.
        #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
        {
            use std::sync::atomic::{AtomicBool, Ordering};
            static WATCHING: AtomicBool = AtomicBool::new(false);
            if !WATCHING.swap(true, Ordering::SeqCst) {
                let a = state.borrow();
                let tx = a.tx.clone();
                a.rt.spawn(async move {
                    let store = crate::storage::data_dir().join("yt-cookies.txt");
                    let before = std::fs::read(&store).ok();
                    for _ in 0..20 {
                        tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                        let paired = tokio::task::spawn_blocking(|| {
                            crate::native::probe_and_store_browser_session(true)
                        })
                        .await
                        .unwrap_or(false);
                        if !paired {
                            continue;
                        }
                        if std::fs::read(&store).ok() != before {
                            let _ =
                                tx.send(Event::Message("YouTube Music підключено до Vey".into()));
                        }
                        break;
                    }
                    WATCHING.store(false, Ordering::SeqCst);
                });
            }
        }
    });
    // Explicit pairing, never automatic: the user signs in to YouTube Music
    // in the default browser first (on_open_login), then this action adopts
    // that browser session as the Vey-paired YouTube Music session.
    bind!(on_import_browser_cookies, |ui, state| {
        ui.set_status("Підключення YouTube Music до Vey…".into());
        let a = state.borrow();
        let tx = a.tx.clone();
        a.rt.spawn(async move {
            let paired = tokio::task::spawn_blocking(|| {
                crate::native::probe_and_store_browser_session(true)
            })
            .await
            .unwrap_or(false);
            if paired {
                // Synthesize a home Connection from the validated identity
                // when none exists yet, so cloud sync carries owner/baselines.
                let _ = tokio::task::spawn_blocking(|| {
                    let identity = crate::music_accounts::take_probe_identity();
                    crate::music_accounts::note_browser_session(
                        identity.as_ref().map(|(owner, _)| owner.clone()),
                        identity.as_ref().map(|(_, label)| label.clone()),
                    );
                })
                .await;
            }
            let message = if paired {
                "YouTube Music підключено до Vey".to_string()
            } else {
                "Не знайдено сесії YouTube у браузерах. Увійдіть через «Відкрити YouTube Music» і спробуйте ще раз".to_string()
            };
            let _ = tx.send(Event::Message(message));
        });
    });
    bind!(on_clear_history, |ui, state| {
        let mut a = state.borrow_mut();
        a.store.history.clear();
        persist(&ui, &a);
        refresh(&ui, &mut a);
        ui.set_status("Історію очищено".into());
    });
    bind!(on_migrate, |ui, state| {
        let a = state.borrow();
        let tx = a.tx.clone();
        let mut store = a.store.clone();
        let revision = a.store_revision.get();
        ui.set_status("Виберіть файл для перенесення…".into());
        a.rt.spawn_blocking(move || {
            if let Some(path) = crate::dialogs::FileDialog::new()
                .add_filter("Експорт localStorage", &["json"])
                .pick_file()
            {
                let result = std::fs::read_to_string(path)
                    .map_err(|e| e.to_string())
                    .and_then(|raw| store.migrate(&raw).map(|count| (store, count)));
                let _ = tx.send(Event::Migration(revision, result));
            } else {
                let _ = tx.send(Event::Message(String::new()));
            }
        });
    });
    bind!(on_backup, |ui, state| {
        let a = state.borrow();
        let tx = a.tx.clone();
        let store = a.store.clone();
        ui.set_status("Збереження резервної копії…".into());
        a.rt.spawn_blocking(move || {
            if let Some(path) = crate::dialogs::FileDialog::new()
                .set_file_name("vey-backup.json")
                .save_file()
            {
                let result = serde_json::to_vec_pretty(&store)
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| std::fs::write(path, bytes).map_err(|e| e.to_string()));
                let _ = tx.send(Event::Message(
                    result
                        .map(|_| "Резервну копію збережено".to_string())
                        .unwrap_or_else(|e| e),
                ));
            } else {
                let _ = tx.send(Event::Message(String::new()));
            }
        });
    });
    bind!(on_restore, |ui, state| {
        let a = state.borrow();
        let tx = a.tx.clone();
        let revision = a.store_revision.get();
        ui.set_status("Виберіть резервну копію…".into());
        a.rt.spawn_blocking(move || {
            if let Some(path) = crate::dialogs::FileDialog::new()
                .add_filter("Vey", &["json"])
                .pick_file()
            {
                let result = std::fs::read(path)
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| {
                        serde_json::from_slice::<Store>(&bytes).map_err(|e| e.to_string())
                    });
                let _ = tx.send(Event::Restore(revision, result));
            } else {
                let _ = tx.send(Event::Message(String::new()));
            }
        });
    });
    bind!(on_sync_tags, |ui, state| {
        let a = state.borrow();
        if let Some(t) = a
            .current
            .clone()
            .filter(|t| !crate::services::key_is_remote(&t.path))
        {
            let tx = a.tx.clone();
            ui.set_status("Пошук відповідного запису YouTube Music…".into());
            a.rt.spawn(async move {
                let result = async {
                    let id = core::resolve_youtube_video_id(
                        t.title.clone(),
                        t.artist.clone(),
                        Some(t.duration_secs),
                    )
                    .await?
                    .ok_or("Точного збігу не знайдено")?;
                    let songs =
                        core::ytm_search_songs(format!("{} {}", t.title, t.artist), Some(30))
                            .await?;
                    let song = songs
                        .into_iter()
                        .find(|s| s.video_id == id)
                        .ok_or("Не вдалося підтвердити метадані збігу")?;
                    Ok(local_sync::TagSnapshot {
                        title: song.title,
                        artist: song.artist,
                        album: song.album,
                        video_id: Some(id),
                        ..Default::default()
                    })
                }
                .await;
                let _ = tx.send(Event::Match(t.path, result));
            });
        }
    });
    bind!(on_apply_tags, |ui, state, title, artist, album| {
        let mut a = state.borrow_mut();
        if let Some(path) = a.pending_tag_path.take() {
            let tx = a.tx.clone();
            let tags = local_sync::TagSnapshot {
                title: title.to_string(),
                artist: artist.to_string(),
                album: album.to_string(),
                video_id: a.pending_tag_video_id.take(),
                ..Default::default()
            };
            ui.set_status("Збереження тегів і резервної копії…".into());
            a.rt.spawn(async move {
                let result = local_sync::local_write_tags(
                    storage::data_dir(),
                    path.clone(),
                    tags.clone(),
                    Some(true),
                )
                .await
                .map(|_| ());
                let _ = tx.send(Event::TagsApplied(path, tags, result));
            });
        }
    });
    bind!(on_restore_tags, |_ui, state| {
        let a = state.borrow();
        if let Some(t) = a
            .current
            .clone()
            .filter(|t| !crate::services::key_is_remote(&t.path))
        {
            let tx = a.tx.clone();
            a.rt.spawn(async move {
                let msg = match local_sync::local_restore_tags(storage::data_dir(), t.path).await {
                    Ok(_) => "Теги відновлено".into(),
                    Err(e) => e,
                };
                let _ = tx.send(Event::Message(msg));
            });
        }
    });
    #[cfg(target_os = "android")]
    {
        w.on_library_letter_index({
            let state = a.clone();
            move |letter| {
                let state = state.borrow();
                if state.library_view.sort != LibrarySort::Title {
                    return -1;
                }
                let prefix = letter.to_lowercase();
                state
                    .visible
                    .iter()
                    .position(|track| track.title.trim_start().to_lowercase().starts_with(&prefix))
                    .map_or(-1, |index| index as i32)
            }
        });
    }
}
