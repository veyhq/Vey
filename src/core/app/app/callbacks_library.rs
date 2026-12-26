use super::*;
pub(super) fn bind_library(w: &MainWindow, a: &Shared) {
    macro_rules! bind {($method:ident, |$ui:ident,$state:ident $(,$arg:ident)*| $body:block)=>{{let weak=w.as_weak();let shared=a.clone();w.$method(move|$($arg),*|{if let Some($ui)=weak.upgrade(){let $state=&shared;$body}});}};}
    bind!(on_search_edited, |ui, state, query| {
        ui.set_status("".into());
        let mut a = state.borrow_mut();
        a.search_generation += 1;
        if let Some(task) = a.search_task.take() {
            task.abort();
        }
        a.browse_loading = false;
        ui.set_explore_loading(false);
        a.pending_search = None;
        if ui.get_active_view() == "search" {
            let App {
                search_index,
                library,
                ..
            } = &mut *a;
            let rows = search_index.find(library, &query);
            a.visible = rows;
            refresh(&ui, &mut a);
            if query.trim().chars().count() >= 2 {
                a.pending_search = Some((Instant::now(), query.to_string()));
            }
        }
    });
    bind!(on_navigate, |ui, state, view| {
        let view = if view == "queue" {
            ui.set_player_tab("queue".into());
            slint::SharedString::from("lyrics")
        } else {
            view
        };
        let navigation_started = Instant::now();
        let returning_from_player = ui.get_active_view() == "lyrics";
        if view != "explore" && view != "lyrics" {
            ui.set_catalog_kind("".into());
            ui.set_catalog_subtitle("".into());
            ui.set_catalog_description("".into());
            ui.set_catalog_description_expanded(false);
            ui.set_catalog_show_all_songs(false);
            ui.set_catalog_art(slint::Image::default());
            ui.set_catalog_track_count(0);
        }
        if view == "explore" && !returning_from_player && !ui.get_catalog_title().is_empty() {
            ui.set_catalog_title("".into());
            ui.set_catalog_kind("".into());
            ui.set_catalog_subtitle("".into());
            ui.set_catalog_description("".into());
            ui.set_catalog_description_expanded(false);
            ui.set_catalog_show_all_songs(false);
            ui.set_catalog_art(slint::Image::default());
            ui.set_catalog_track_count(0);
            state.borrow_mut().page_results.remove("explore");
        }
        ui.set_status("".into());
        {
            let mut a = state.borrow_mut();
            a.search_generation += 1;
            a.pending_search = None;
            if let Some(task) = a.search_task.take() {
                task.abort();
            }
            a.browse_loading = false;
        }
        ui.set_explore_loading(false);
        if view == "home" && !returning_from_player && ui.get_home_rotate() {
            ui.invoke_home_choose(-1);
        }
        if view == "home" && !state.borrow().home_recommendation_loaded {
            ui.invoke_request_home_recommendations();
        }
        let cached = state.borrow().page_results.get(view.as_str()).cloned();
        if matches!(view.as_str(), "search" | "explore") {
            state.borrow_mut().visible = cached.clone().unwrap_or_default();
        }
        ui.set_active_view(view.clone());
        if view == "explore" && cached.is_none() {
            browse(state, &ui, None, false);
        } else {
            refresh(&ui, &mut state.borrow_mut());
        }
        crate::player_debug::record_for_window(
            &ui,
            "navigation_handler",
            navigation_started.elapsed().as_secs_f64() * 1000.,
        );
    });
    bind!(on_refresh_explore, |ui, state| {
        ui.set_catalog_title("".into());
        browse(state, &ui, None, false);
    });
    bind!(on_request_discovery_art, |ui, state, json| {
        if let Ok(track) = serde_json::from_str::<Track>(&json) {
            let mut app = state.borrow_mut();
            if let Some(art) = art_keys(&app, &track)
                .iter()
                .find_map(|key| app.art.get(key).cloned())
            {
                crate::discovery::update_art(&ui, &track.path, &art);
            } else {
                load_art(&mut app, &track);
            }
        }
    });
    bind!(on_play_discovery_items, |ui, state, json, video| {
        let Ok(selection) = serde_json::from_str::<crate::discovery::Selection>(&json) else {
            return;
        };
        let track = {
            let mut app = state.borrow_mut();
            app.queue.select(selection.tracks, selection.index)
        };
        if let Some(track) = track {
            if video && ui.get_art_mode() != "clip" {
                ui.invoke_change_art_mode();
            }
            start(state, &ui, track);
            if video {
                ui.set_active_view("lyrics".into());
            }
        }
    });
    bind!(on_open_discovery_collection, |ui, state, id, json| {
        let Ok(context) = serde_json::from_str::<crate::discovery::Item>(&json) else {
            return;
        };
        if ui.get_active_view() == "explore"
            && ui.get_catalog_kind() == "artist"
            && !ui.get_catalog_current_id().is_empty()
        {
            ui.set_catalog_parent_id(ui.get_catalog_current_id());
            ui.set_catalog_parent_json(ui.get_catalog_current_json());
        } else {
            ui.set_catalog_parent_id("".into());
            ui.set_catalog_parent_json("".into());
        }
        ui.set_catalog_current_id(id.clone());
        ui.set_catalog_current_json(json.clone());
        ui.set_catalog_from_home(true);
        ui.set_catalog_shelves(slint::ModelRc::default());
        ui.set_catalog_description("".into());
        ui.set_catalog_description_expanded(false);
        ui.set_catalog_show_all_songs(false);
        state.borrow_mut().store.artist_page_catalog = crate::discovery::Catalog::default();
        if id.is_empty() {
            let mut app = state.borrow_mut();
            if let Some(tracks) = context.local_collection(&app.store) {
                app.search_generation = app.search_generation.wrapping_add(1);
                if let Some(task) = app.search_task.take() {
                    task.abort();
                }
                app.browse_loading = false;
                ui.set_explore_loading(false);
                app.visible = tracks;
                ui.set_catalog_title(context.title.clone().into());
                ui.set_catalog_kind(context.kind.clone().into());
                ui.set_catalog_subtitle(
                    if context.kind == "album" {
                        context.artist.clone()
                    } else {
                        String::new()
                    }
                    .into(),
                );
                ui.set_catalog_art(
                    app.visible
                        .first()
                        .map(|track| art_image(&app, track))
                        .unwrap_or_default(),
                );
                ui.set_catalog_track_count(app.visible.len() as i32);
                ui.set_active_view("explore".into());
                ui.set_status("".into());
                refresh(&ui, &mut app);
            }
            return;
        }
        ui.set_catalog_title(context.title.clone().into());
        ui.set_catalog_kind(
            if context.kind == "artist" || context.kind == "album" {
                context.kind.clone()
            } else {
                String::new()
            }
            .into(),
        );
        ui.set_catalog_subtitle(
            if context.kind == "album" {
                context.artist.clone()
            } else {
                String::new()
            }
            .into(),
        );
        ui.set_catalog_track_count(0);
        ui.set_active_view("explore".into());
        let mut app = state.borrow_mut();
        ui.set_catalog_art(art_image(
            &app,
            &Track {
                path: context.path.clone(),
                thumbnail_url: context.thumbnail_url.clone(),
                ..Default::default()
            },
        ));
        app.search_generation = app.search_generation.wrapping_add(1);
        if let Some(task) = app.search_task.take() {
            task.abort();
        }
        app.browse_loading = false;
        ui.set_explore_loading(false);
        let generation = app.search_generation;
        let tx = app.tx.clone();
        app.visible.clear();
        refresh(&ui, &mut app);
        ui.set_status("Завантаження з YouTube Music…".into());
        app.search_task = Some(app.rt.spawn(async move {
            let result = if context.kind == "artist" && id.starts_with("UC") {
                core::ytm_artist_page(id.to_string()).await
            } else {
                core::ytm_collection_tracks(id.to_string())
                    .await
                    .map(|tracks| crate::discovery::ArtistPage {
                        tracks,
                        ..Default::default()
                    })
            }
            .map(|mut page| {
                page.tracks = context.collection_tracks(page.tracks);
                page
            });
            let _ = tx.send(Event::Collection(generation, result));
        }));
    });
    bind!(on_open_artist, |ui, state, artist_name| {
        let name = artist_name.trim().to_string();
        if name.is_empty() {
            return;
        }
        let primary = name
            .split([',', '&', '·', ';'])
            .next()
            .unwrap_or(&name)
            .trim()
            .to_string();
        let display = if primary.is_empty() {
            name.clone()
        } else {
            primary
        };
        let key = format!(
            "artist-name:{}",
            crate::services::normalize_music_text(&display)
        );
        ui.set_catalog_parent_id("".into());
        ui.set_catalog_parent_json("".into());
        ui.set_catalog_current_id(key.clone().into());
        ui.set_catalog_current_json("".into());
        ui.set_catalog_from_home(false);
        ui.set_catalog_title(display.clone().into());
        ui.set_catalog_kind("artist".into());
        ui.set_catalog_subtitle("".into());
        ui.set_catalog_description("".into());
        ui.set_catalog_description_expanded(false);
        ui.set_catalog_show_all_songs(false);
        ui.set_catalog_shelves(slint::ModelRc::default());
        let mut app = state.borrow_mut();
        app.store.artist_page_catalog = crate::discovery::Catalog::default();
        let target_norm = crate::services::normalize_music_text(&display);
        let local_fallback: Vec<Track> = app
            .store
            .library_tracks()
            .into_iter()
            .filter(|t| crate::services::normalize_music_text(&t.artist).contains(&target_norm))
            .collect();
        ui.set_catalog_art(
            local_fallback
                .first()
                .map(|track| art_image(&app, track))
                .unwrap_or_default(),
        );
        app.visible = local_fallback.clone();
        ui.set_catalog_track_count(app.visible.len() as i32);
        ui.set_active_view("explore".into());
        app.search_generation = app.search_generation.wrapping_add(1);
        if let Some(task) = app.search_task.take() {
            task.abort();
        }
        app.browse_loading = false;
        ui.set_explore_loading(false);
        let generation = app.search_generation;
        let tx = app.tx.clone();
        refresh(&ui, &mut app);
        ui.set_status("Завантаження з YouTube Music…".into());
        app.search_task = Some(app.rt.spawn(async move {
            let result = match core::ytm_artist_by_name(display.clone()).await {
                Ok(page) => Ok(page),
                Err(_) if !local_fallback.is_empty() => Ok(crate::discovery::ArtistPage {
                    name: display,
                    tracks: local_fallback,
                    ..Default::default()
                }),
                Err(error) => Err(error),
            };
            let _ = tx.send(Event::Collection(generation, result));
        }));
    });
    bind!(on_request_home_recommendations, |ui, state| {
        load_home_recommendations(state, &ui);
    });
    bind!(on_select_home_recommendation, |ui, state, index| {
        let track = {
            let mut a = state.borrow_mut();
            a.queue.shuffle = a.store.settings.shuffle;
            a.queue.repeat = a.store.settings.repeat.clone();
            let recommendations = a.home_recommendations.clone();
            a.queue.select(recommendations, index.max(0) as usize)
        };
        if let Some(track) = track {
            start(state, &ui, track);
        }
    });
    bind!(on_play_home_recommendations, |ui, _state| {
        ui.invoke_select_home_recommendation(0);
    });
    bind!(on_search, |ui, state, query| {
        ui.set_status("".into());
        ui.set_active_view("search".into());
        {
            let mut a = state.borrow_mut();
            a.search_generation += 1;
            a.pending_search = None;
            if let Some(task) = a.search_task.take() {
                task.abort();
            }
            a.browse_loading = false;
            ui.set_explore_loading(false);
            let App {
                search_index,
                library,
                ..
            } = &mut *a;
            let rows = search_index.find(library, &query);
            a.visible = rows;
            refresh(&ui, &mut a);
        }
        if !query.trim().is_empty() {
            browse(state, &ui, Some(query.to_string()), false);
        }
    });
    bind!(on_select_track, |ui, state, index| {
        let track = {
            let mut a = state.borrow_mut();
            let visible = a.visible.clone();
            a.queue.shuffle = a.store.settings.shuffle;
            a.queue.repeat = a.store.settings.repeat.clone();
            a.queue.select(visible, index.max(0) as usize)
        };
        if let Some(t) = track {
            start(state, &ui, t);
        }
    });
    bind!(on_select_queue_track, |ui, state, index| {
        let track = {
            let mut a = state.borrow_mut();
            let queue = a.queue.tracks.clone();
            a.queue.select(queue, index.max(0) as usize)
        };
        if let Some(track) = track {
            start(&state, &ui, track);
        }
    });
    bind!(on_play_toggle, |ui, state| {
        let a = state.borrow();
        if a.current.is_none() {
            drop(a);
            ui.invoke_select_track(0);
        } else {
            report(&ui, core::player_toggle(&a.audio).map(|_| ()));
        }
    });
    bind!(on_previous_track, |ui, state| {
        if ui.get_position() > 3. {
            report(&ui, state.borrow().audio.seek(0.));
        } else {
            let track = state.borrow_mut().queue.advance(true, false);
            if let Some(t) = track {
                start(state, &ui, t);
            }
        }
    });
    bind!(on_next_track, |ui, state| {
        let track = {
            let mut app = state.borrow_mut();
            let track = app.queue.advance(false, false);
            if track.is_some() {
                if let Some(current) = app.current.clone() {
                    app.store.record_skip_if_early(
                        &current,
                        f64::from(ui.get_position()),
                        f64::from(ui.get_duration()),
                    );
                    persist(&ui, &app);
                }
            }
            track
        };
        if let Some(t) = track {
            start(state, &ui, t);
        }
    });
    bind!(on_seek_to, |ui, state, millis| {
        let max = ui.get_duration() as f64;
        report(
            &ui,
            state
                .borrow()
                .audio
                .seek((millis as f64 / 1000.).clamp(0., max.max(0.))),
        );
    });
    bind!(on_volume_changed, |ui, state, value| {
        let mut a = state.borrow_mut();
        a.store.settings.volume = value.clamp(0., 1.);
        report(&ui, a.audio.volume(a.store.settings.volume));
        persist(&ui, &a);
    });
    bind!(on_preferences_changed, |ui, state| {
        let mut a = state.borrow_mut();
        let old_language = a.store.settings.language.clone();
        let layers = (
            a.store.settings.lyrics_romanization,
            a.store.settings.lyrics_translation,
            a.store.settings.lyrics_translation_language.clone(),
            a.store.settings.language.clone(),
        );
        crate::preferences::capture(&ui, &mut a.store.settings);
        if layers
            != (
                a.store.settings.lyrics_romanization,
                a.store.settings.lyrics_translation,
                a.store.settings.lyrics_translation_language.clone(),
                a.store.settings.language.clone(),
            )
        {
            show_lyrics(&ui, &a, ui.get_provider_index().max(0) as usize);
        }
        if old_language != a.store.settings.language {
            refresh(&ui, &mut a);
        }
        persist(&ui, &a);
    });
    bind!(on_appearance_changed, |ui, state, mode, hue| {
        let mut a = state.borrow_mut();
        a.store.settings.color_mode = ColorMode::from_name(&mode);
        a.store.settings.color_hue = (hue.round() as u16) % 360;
        a.store.settings.theme_sun.clear();
        ui.set_theme_sun_draft("".into());
        ui.set_theme_sun_applied("".into());
        ui.set_active_app_preset("".into());
        ui.set_color_mode(a.store.settings.color_mode.as_str().into());
        ui.set_color_hue(a.store.settings.color_hue as f32);
        crate::themes::apply_settings(&ui, &a.store.settings);
        ui.invoke_artwork_theme();
        persist(&ui, &a);
    });
    bind!(on_apply_app_preset, |ui, state, preset_id| {
        let id = preset_id.to_string();
        let Some(preset) = crate::theme_engine::builtin_presets()
            .into_iter()
            .find(|p| p.id == id)
        else {
            return;
        };
        let mut a = state.borrow_mut();
        let sun = crate::theme_engine::sun_from_preset(&preset);
        let text = crate::theme_engine::sun_to_text(&sun);
        a.store.settings.theme_sun = text;
        a.store.settings.theme_entire_player = true;
        ui.set_active_app_preset(preset.id.into());
        crate::themes::apply_settings(&ui, &a.store.settings);
        persist(&ui, &a);
    });
    bind!(on_toggle_shuffle, |ui, state| {
        let mut a = state.borrow_mut();
        a.store.settings.shuffle = !a.store.settings.shuffle;
        a.queue.shuffle = a.store.settings.shuffle;
        ui.set_shuffle(a.store.settings.shuffle);
        persist(&ui, &a);
    });
    bind!(on_toggle_repeat, |ui, state| {
        let mut a = state.borrow_mut();
        a.store.settings.repeat = match a.store.settings.repeat.as_str() {
            "off" => "all",
            "all" => "one",
            _ => "off",
        }
        .into();
        a.queue.repeat = a.store.settings.repeat.clone();
        ui.set_repeat_mode(a.store.settings.repeat.clone().into());
        persist(&ui, &a);
    });
    bind!(on_change_art_mode, |ui, state| {
        let mut a = state.borrow_mut();
        a.store.settings.art_mode = if a.store.settings.art_mode == "cover" {
            "clip"
        } else {
            "cover"
        }
        .into();
        ui.set_art_mode(a.store.settings.art_mode.clone().into());

        persist(&ui, &a);
    });
    bind!(on_set_video_quality, |ui, state, quality| {
        let quality = quality.to_string();
        if !matches!(quality.as_str(), "auto" | "240" | "360" | "480") {
            return;
        }
        let mut a = state.borrow_mut();
        a.store.settings.video_quality = quality.into();
        ui.set_video_quality(a.store.settings.video_quality.clone().into());
        persist(&ui, &a);
    });
    bind!(on_toggle_like, |ui, state, index| {
        let mut a = state.borrow_mut();
        if let Some(t) = selected(&a, index) {
            a.store.remember(t.clone());
            a.store.toggle_like_track(&t);
            let liked = a.store.is_liked(&t);
            crate::track_model::update_path(&ui, &t.path, |row| row.liked = liked);
            if a.current
                .as_ref()
                .is_some_and(|current| current.path == t.path)
            {
                ui.set_current_liked(liked);
                ui.set_current_disliked(a.store.is_disliked(&t));
            }
            persist(&ui, &a);
            if ui.get_active_view() == "liked"
                || (ui.get_active_view() == "library"
                    && matches!(
                        a.library_view.category,
                        LibraryCategory::Albums
                            | LibraryCategory::Artists
                            | LibraryCategory::Playlists
                    ))
            {
                a.library = a.store.library_tracks();
                refresh(&ui, &mut a);
            } else {
                a.library = a.store.library_tracks();
                refresh_playlists(&ui, &mut a);
            }
        }
    });
    bind!(on_toggle_dislike, |ui, state, index| {
        let mut a = state.borrow_mut();
        if let Some(track) = selected(&a, index) {
            a.store.remember(track.clone());
            a.store.toggle_dislike_track(&track);
            a.library = a.store.library_tracks();
            let disliked = a.store.is_disliked(&track);
            let liked = a.store.is_liked(&track);
            crate::track_model::update_path(&ui, &track.path, |row| row.liked = liked);
            if a.current
                .as_ref()
                .is_some_and(|current| current.path == track.path)
            {
                ui.set_current_disliked(disliked);
                ui.set_current_liked(liked);
            }
            let refresh_home = ui.get_active_view() == "home";
            if refresh_home {
                a.home_recommendation_loaded = false;
            }
            persist(&ui, &a);
            if ui.get_active_view() == "library"
                && matches!(
                    a.library_view.category,
                    LibraryCategory::Albums | LibraryCategory::Artists | LibraryCategory::Playlists
                )
            {
                refresh(&ui, &mut a);
            } else {
                refresh_playlists(&ui, &mut a);
            }
            drop(a);
            if refresh_home {
                load_home_recommendations(&state, &ui);
            }
        }
    });
    bind!(on_scan, |ui, state| {
        scan(state, &ui);
    });
    bind!(on_library_view_changed, |ui, state| {
        let mut a = state.borrow_mut();
        a.library_view.query = ui.get_library_query().to_string();
        a.library_view.filter = LibraryFilter::from_index(ui.get_library_filter_index());
        a.library_view.sort = LibrarySort::from_index(ui.get_library_sort_index());
        a.library_view.category = LibraryCategory::from_index(ui.get_library_category_index());
        a.collection_representatives.clear();
        ui.set_library_collections(model(Vec::new()));
        // A mobile tab can set its category before entering Library.
        // Navigation refreshes the destination once with these choices.
        if ui.get_active_view() == "library" {
            refresh(&ui, &mut a);
        }
    });
    bind!(on_open_library_collection, |ui, state, kind, key| {
        let mut a = state.borrow_mut();
        if kind == "playlist" {
            a.playlist = key.to_string();
            if let Some(playlist) = a
                .store
                .playlists
                .iter()
                .find(|playlist| playlist.id == key.as_str())
            {
                ui.set_playlist_title(playlist.name.clone().into());
                ui.set_active_view("playlist".into());
                refresh(&ui, &mut a);
            }
            return;
        }
        let source = if a.library_view.filter == LibraryFilter::Excluded {
            a.store.excluded_library_tracks()
        } else {
            a.library.clone()
        };
        let mut local_paths = a.local_paths.clone();
        local_paths.extend(a.store.downloads.values().map(|path| normalize_path(path)));
        let Some(collection) = a
            .library_view
            .collections(&a.store, &source, |track| {
                is_downloaded_in(&a, &local_paths, &track.path)
            })
            .into_iter()
            .find(|collection| collection.kind == kind.as_str() && collection.key == key.as_str())
        else {
            return;
        };
        a.visible = collection.tracks.clone();
        ui.set_catalog_from_home(false);
        ui.set_catalog_parent_id("".into());
        ui.set_catalog_parent_json("".into());
        ui.set_catalog_title(collection.title.clone().into());
        ui.set_catalog_kind(collection.kind.clone().into());
        ui.set_catalog_subtitle(collection.subtitle.clone().into());
        ui.set_catalog_art(art_image(&a, &collection.representative));
        ui.set_catalog_track_count(collection.track_count as i32);
        ui.set_active_view("explore".into());
        ui.set_status("".into());
        refresh(&ui, &mut a);
    });
    bind!(on_play_library_collection, |ui, state, kind, key| {
        let tracks = {
            let a = state.borrow();
            if kind == "playlist" {
                let by_key = playlist_track_lookup(&a);
                let Some(playlist) = a
                    .store
                    .playlists
                    .iter()
                    .find(|p| p.id == key.as_str())
                else {
                    return;
                };
                playlist
                    .tracks
                    .iter()
                    .filter_map(|tk| {
                        by_key
                            .get(tk)
                            .and_then(|idx| a.store.tracks.get(*idx).cloned())
                    })
                    .collect::<Vec<_>>()
            } else {
                let source = if a.library_view.filter == LibraryFilter::Excluded {
                    a.store.excluded_library_tracks()
                } else {
                    a.library.clone()
                };
                let mut local_paths = a.local_paths.clone();
                local_paths.extend(a.store.downloads.values().map(|path| normalize_path(path)));
                let Some(collection) = a
                    .library_view
                    .collections(&a.store, &source, |track| {
                        is_downloaded_in(&a, &local_paths, &track.path)
                    })
                    .into_iter()
                    .find(|collection| {
                        collection.kind == kind.as_str() && collection.key == key.as_str()
                    })
                else {
                    return;
                };
                collection.tracks
            }
        };
        if tracks.is_empty() {
            return;
        }
        let first = {
            let mut a = state.borrow_mut();
            a.queue.shuffle = a.store.settings.shuffle;
            a.queue.repeat = a.store.settings.repeat.clone();
            a.queue.select(tracks, 0)
        };
        if let Some(track) = first {
            start(state, &ui, track);
        }
    });
    bind!(on_library_collection_action, |ui, state, action| {
        let mut a = state.borrow_mut();
        if a.visible.is_empty() {
            return;
        }
        let mut tracks = a.visible.clone();
        if action == "queue" {
            a.queue.append(tracks);
            refresh(&ui, &mut a);
            ui.set_status("Добірку додано до черги".into());
        } else {
            if action == "shuffle" || action == "shuffle-visible" {
                tracks = shuffle_tracks(tracks);
            }
            a.queue.shuffle = a.store.settings.shuffle;
            a.queue.repeat = a.store.settings.repeat.clone();
            let first = a.queue.select(tracks, 0);
            drop(a);
            if let Some(track) = first {
                start(&state, &ui, track);
            }
        }
    });
    bind!(on_library_track_action, |ui, state, index, action| {
        let mut a = state.borrow_mut();
        // The player's up-next list has its own index space; the dialog records
        // which list it was opened from so the right track is acted on.
        let track = action_track(&a, index, ui.get_track_action_from_queue());
        let Some(track) = track else {
            return;
        };
        match action.as_str() {
            "like" => {
                // Remember first: a like on a search/explore track that is not in
                // the library yet must still appear in Liked and Library.
                a.store.remember(track.clone());
                a.store.toggle_like_track(&track);
                a.library = a.store.library_tracks();
                persist(&ui, &a);
                refresh(&ui, &mut a);
            }
            "queue" | "next" => {
                if action == "next" {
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
                    if action == "next" {
                        "Композицію поставлено наступною"
                    } else {
                        "Композицію додано до черги"
                    }
                    .into(),
                );
            }
            "add" => ui.set_dialog("add".into()),
            "download" => {
                drop(a);
                ui.invoke_download(index);
            }
            "relink" => {
                drop(a);
                ui.invoke_relink_track(index);
            }
            "remove" => {
                a.library_view.selected.clear();
                let key = a.store.identity_key(&track);
                a.library_view.selected.insert(key);
                refresh(&ui, &mut a);
                ui.set_dialog("confirm-library-remove".into());
            }
            _ => {}
        }
    });
    bind!(on_toggle_library_selection, |ui, state, index| {
        let mut a = state.borrow_mut();
        if let Some(track) = selected(&a, index) {
            let key = a.store.identity_key(&track);
            if !a.library_view.selected.remove(&key) {
                a.library_view.selected.insert(key);
            }
            refresh(&ui, &mut a);
        }
    });
    bind!(on_library_bulk_action, |ui, state, action| {
        let mut a = state.borrow_mut();
        if action == "restore-all-hidden" {
            for track in a.store.excluded_library_tracks() {
                a.store.set_library_excluded(&track, false);
            }
            a.library_view.selected.clear();
            a.library_view.filter = LibraryFilter::All;
            a.library = a.store.library_tracks();
            ui.set_library_filter_index(0);
            persist(&ui, &a);
            refresh(&ui, &mut a);
            ui.set_status("Приховані композиції повернуто до бібліотеки".into());
            return;
        }
        let selected = selected_library_tracks(&a);
        if action == "select-all" {
            let keys: Vec<_> = a
                .visible
                .iter()
                .map(|track| a.store.identity_key(track))
                .collect();
            a.library_view.selected.extend(keys);
        } else if action == "clear-selection" {
            a.library_view.selected.clear();
        } else if action == "playlist" {
            ui.set_dialog("bulk-add".into());
        } else if action == "remove" {
            ui.set_dialog("confirm-library-remove".into());
        } else if action == "confirm-remove" || action == "restore" {
            let excluded = action == "confirm-remove";
            for track in &selected {
                if !crate::services::key_is_remote(&track.path) {
                    a.store.set_library_excluded(track, excluded);
                }
            }
            a.library_view.selected.clear();
            a.library = a.store.library_tracks();
            persist(&ui, &a);
            ui.set_status(if excluded {
                "Композиції прибрано з Vey. Файли залишилися на пристрої.".into()
            } else {
                "Композиції повернуто до бібліотеки".into()
            });
            refresh(&ui, &mut a);
        } else if action == "like" {
            let all_liked =
                !selected.is_empty() && selected.iter().all(|track| a.store.is_liked(track));
            for track in &selected {
                if a.store.is_liked(track) != !all_liked {
                    a.store.toggle_like_track(track);
                }
            }
            a.library = a.store.library_tracks();
            persist(&ui, &a);
            refresh(&ui, &mut a);
        } else if action == "queue" || action == "next" {
            let start_next = action == "next" && a.current.is_none() && !selected.is_empty();
            if action == "next" {
                a.queue.insert_next(selected);
            } else {
                a.queue.append(selected);
            }
            let next = if start_next {
                a.queue.index = Some(0);
                a.queue.tracks.first().cloned()
            } else {
                None
            };
            if let Some(track) = next {
                drop(a);
                start(&state, &ui, track);
                return;
            }
            refresh(&ui, &mut a);
            ui.set_status("Композиції додано до черги".into());
        } else if action == "play" && !selected.is_empty() {
            a.queue.shuffle = a.store.settings.shuffle;
            a.queue.repeat = a.store.settings.repeat.clone();
            let track = a.queue.select(selected, 0);
            drop(a);
            if let Some(track) = track {
                start(&state, &ui, track);
            }
            return;
        }
    });
    bind!(on_add_selected_to_playlist, |ui, state, id| {
        let mut a = state.borrow_mut();
        let selected = selected_library_tracks(&a);
        for track in selected {
            a.store.remember(track.clone());
            a.store.playlist_add_track(&id, &track);
        }
        a.library_view.selected.clear();
        persist(&ui, &a);
        ui.set_dialog("".into());
        refresh(&ui, &mut a);
    });
}
