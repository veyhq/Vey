use super::*;
pub(super) fn bind_nav(w: &MainWindow, a: &Rc<RefCell<WebApp>>) {
    macro_rules! bind {($method:ident, |$ui:ident,$state:ident $(,$arg:ident)*| $body:block)=>{{let weak=w.as_weak();let shared=a.clone();w.$method(move|$($arg),*|{if let Some($ui)=weak.upgrade(){let $state=&shared;$body}});}};}
    bind!(on_search_edited, |ui, state, query| {
        ui.set_status("".into());
        let mut a = state.borrow_mut();
        a.generation += 1;
        a.pending_search = None;
        if ui.get_active_view() == "search" {
            let WebApp {
                search_index,
                library,
                ..
            } = &mut *a;
            let rows = search_index.find(library, &query);
            a.visible = rows;
            refresh(&ui, &mut a);
            if query.trim().chars().count() >= 2 {
                a.pending_search = Some((web_time::Instant::now(), query.to_string()));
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
        state.borrow_mut().generation += 1;
        state.borrow_mut().pending_search = None;
        if view == "home" && !returning_from_player && ui.get_home_rotate() {
            ui.invoke_home_choose(-1);
        }
        let cached = state.borrow().page_results.get(view.as_str()).cloned();
        if matches!(view.as_str(), "search" | "explore") {
            state.borrow_mut().visible = cached.clone().unwrap_or_default();
        }
        ui.set_active_view(view.clone());
        if view == "home" && !state.borrow().home_recommendation_loaded {
            request_home_recommendations(&ui, state);
        }
        if view == "explore" && cached.is_none() {
            search(&ui, state, None, false);
        } else {
            refresh(&ui, &mut state.borrow_mut());
        }
    });
    bind!(on_refresh_explore, |ui, state| {
        ui.set_catalog_title("".into());
        search(&ui, state, None, false);
    });
    bind!(on_request_discovery_art, |ui, state, json| {
        if let Ok(track) = serde_json::from_str::<Track>(&json) {
            load_artwork(&ui, state, &track);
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
            start(&ui, state, track);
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
                app.generation = app.generation.wrapping_add(1);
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
                        .and_then(|track| app.artwork.get(&track.path))
                        .cloned()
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
        ui.set_catalog_art(
            state
                .borrow()
                .artwork
                .get(&context.path)
                .cloned()
                .unwrap_or_default(),
        );
        ui.set_active_view("explore".into());
        let generation = {
            let mut app = state.borrow_mut();
            app.generation += 1;
            app.visible.clear();
            refresh(&ui, &mut app);
            app.generation
        };
        ui.set_status("Завантаження з YouTube Music…".into());
        let weak = ui.as_weak();
        let shared = state.clone();
        spawn_local(async move {
            let result = async {
                let artist = context.kind == "artist" && id.starts_with("UC");
                let response = reqwest::get(api(&format!(
                    "{}?id={}",
                    if artist { "/api/artist" } else { "/api/browse" },
                    js_sys::encode_uri_component(&id)
                )))
                .await
                .map_err(|e| e.to_string())?
                .error_for_status()
                .map_err(|e| e.to_string())?;
                let mut page = if artist {
                    response
                        .json::<crate::discovery::ArtistPage>()
                        .await
                        .map_err(|e| e.to_string())?
                } else {
                    let tracks = response
                        .json::<Vec<Track>>()
                        .await
                        .map_err(|e| e.to_string())?;
                    crate::discovery::ArtistPage {
                        tracks,
                        ..Default::default()
                    }
                };
                page.tracks = context.collection_tracks(page.tracks);
                Ok::<_, String>(page)
            }
            .await;
            if let Some(ui) = weak.upgrade() {
                let mut app = shared.borrow_mut();
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(page) => {
                        let catalog = page.catalog;
                        if !page.name.is_empty() && ui.get_catalog_kind() == "artist" {
                            ui.set_catalog_title(page.name.into());
                        }
                        if !page.subscribers.is_empty() && ui.get_catalog_kind() == "artist" {
                            ui.set_catalog_subtitle(page.subscribers.into());
                        }
                        if ui.get_catalog_kind() == "artist" {
                            ui.set_catalog_description(page.description.into());
                            ui.set_catalog_description_expanded(false);
                        }
                        let avatar_track = (!page.thumbnail_url.is_empty()
                            && ui.get_catalog_kind() == "artist")
                            .then(|| {
                                let cur_id = ui.get_catalog_current_id().to_string();
                                let avatar_key = if cur_id.is_empty() {
                                    format!("artist-avatar:{}", ui.get_catalog_title())
                                } else {
                                    format!("artist-avatar:{cur_id}")
                                };
                                Track {
                                    path: avatar_key,
                                    thumbnail_url: page.thumbnail_url,
                                    ..Default::default()
                                }
                            });
                        app.visible = page.tracks;
                        ui.set_catalog_track_count(app.visible.len() as i32);
                        app.store.artist_page_catalog = catalog.clone();
                        crate::discovery::sync_artist_page(&ui, &catalog);
                        refresh(&ui, &mut app);
                        ui.set_status("".into());
                        drop(app);
                        if let Some(track) = avatar_track {
                            load_artwork(&ui, &shared, &track);
                        }
                        crate::discovery::request_artist_art(&ui, &catalog);
                    }
                    Err(_) => {
                        ui.set_status("Не вдалося завантажити добірки. Спробуйте ще раз.".into())
                    }
                }
            }
        });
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
        ui.set_catalog_current_id(key.into());
        ui.set_catalog_current_json("".into());
        ui.set_catalog_from_home(false);
        ui.set_catalog_title(display.clone().into());
        ui.set_catalog_kind("artist".into());
        ui.set_catalog_subtitle("".into());
        ui.set_catalog_description("".into());
        ui.set_catalog_description_expanded(false);
        ui.set_catalog_show_all_songs(false);
        ui.set_catalog_shelves(slint::ModelRc::default());
        ui.set_catalog_art(slint::Image::default());
        let mut app = state.borrow_mut();
        app.store.artist_page_catalog = crate::discovery::Catalog::default();
        let target_norm = crate::services::normalize_music_text(&display);
        let local_fallback: Vec<Track> = app
            .store
            .library_tracks()
            .into_iter()
            .filter(|t| crate::services::normalize_music_text(&t.artist).contains(&target_norm))
            .collect();
        app.visible = local_fallback.clone();
        ui.set_catalog_track_count(app.visible.len() as i32);
        ui.set_active_view("explore".into());
        app.generation += 1;
        let generation = app.generation;
        refresh(&ui, &mut app);
        ui.set_status("Завантаження з YouTube Music…".into());
        drop(app);
        let weak = ui.as_weak();
        let shared = state.clone();
        spawn_local(async move {
            let result = async {
                let response = reqwest::get(api(&format!(
                    "/api/artist?name={}",
                    js_sys::encode_uri_component(&display)
                )))
                .await
                .map_err(|e| e.to_string())?
                .error_for_status()
                .map_err(|e| e.to_string())?;
                response
                    .json::<crate::discovery::ArtistPage>()
                    .await
                    .map_err(|e| e.to_string())
            }
            .await
            .or_else(|error| {
                if !local_fallback.is_empty() {
                    Ok(crate::discovery::ArtistPage {
                        name: display.clone(),
                        tracks: local_fallback,
                        ..Default::default()
                    })
                } else {
                    Err(error)
                }
            });
            if let Some(ui) = weak.upgrade() {
                let mut app = shared.borrow_mut();
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(page) => {
                        let catalog = page.catalog;
                        if !page.name.is_empty() {
                            ui.set_catalog_title(page.name.into());
                        }
                        if !page.subscribers.is_empty() {
                            ui.set_catalog_subtitle(page.subscribers.into());
                        }
                        ui.set_catalog_description(page.description.into());
                        ui.set_catalog_description_expanded(false);
                        let avatar_track = (!page.thumbnail_url.is_empty()).then(|| {
                            let cur_id = ui.get_catalog_current_id().to_string();
                            Track {
                                path: format!("artist-avatar:{cur_id}"),
                                thumbnail_url: page.thumbnail_url,
                                ..Default::default()
                            }
                        });
                        app.visible = page.tracks;
                        ui.set_catalog_track_count(app.visible.len() as i32);
                        app.store.artist_page_catalog = catalog.clone();
                        crate::discovery::sync_artist_page(&ui, &catalog);
                        refresh(&ui, &mut app);
                        ui.set_status("".into());
                        drop(app);
                        if let Some(track) = avatar_track {
                            load_artwork(&ui, &shared, &track);
                        }
                        crate::discovery::request_artist_art(&ui, &catalog);
                    }
                    Err(_) => {
                        ui.set_status("Не вдалося завантажити добірки. Спробуйте ще раз.".into())
                    }
                }
            }
        });
    });
    bind!(on_request_home_recommendations, |ui, state| {
        request_home_recommendations(&ui, state);
    });
    bind!(on_select_home_recommendation, |ui, state, index| {
        let track = {
            let mut app = state.borrow_mut();
            app.queue.shuffle = app.store.settings.shuffle;
            app.queue.repeat = app.store.settings.repeat.clone();
            let recommendations = app.home_recommendations.clone();
            app.queue.select(recommendations, index.max(0) as usize)
        };
        if let Some(track) = track {
            start(&ui, state, track);
        }
    });
    bind!(on_play_home_recommendations, |ui, _state| {
        ui.invoke_select_home_recommendation(0);
    });
    bind!(on_search, |ui, state, q| {
        ui.set_active_view("search".into());
        let query = q.trim().to_lowercase();
        {
            let mut app = state.borrow_mut();
            app.generation += 1;
            app.pending_search = None;
            let WebApp {
                search_index,
                library,
                ..
            } = &mut *app;
            let rows = search_index.find(library, &query);
            app.visible = rows;
            refresh(&ui, &mut app);
        }
        if query.is_empty() {
            ui.set_status("".into());
        } else {
            search(&ui, state, Some(q.to_string()), false);
        }
    });
    bind!(on_select_track, |ui, state, index| {
        let track = {
            let mut a = state.borrow_mut();
            let tracks = a.visible.clone();
            a.queue.shuffle = a.store.settings.shuffle;
            a.queue.repeat = a.store.settings.repeat.clone();
            a.queue.select(tracks, index.max(0) as usize)
        };
        if let Some(t) = track {
            start(&ui, state, t);
        }
    });
    bind!(on_select_queue_track, |ui, state, index| {
        let track = {
            let mut a = state.borrow_mut();
            let queue = a.queue.tracks.clone();
            a.queue.select(queue, index.max(0) as usize)
        };
        if let Some(track) = track {
            start(&ui, state, track);
        }
    });
    bind!(on_play_toggle, |ui, state| {
        let paused = {
            let a = state.borrow();
            if a.current.is_none() {
                drop(a);
                ui.invoke_select_track(0);
                return;
            }
            a.audio.paused()
        };
        if paused {
            // Runs inside the click gesture: clear any policy-blocked pending
            // play and start through the watched path so a rejection is
            // surfaced (and re-armed), never discarded silently.
            state.borrow_mut().pending_play = false;
            let generation = state.borrow().playback_generation;
            play_and_watch(&ui, &state, generation);
        } else {
            let _ = state.borrow().audio.pause();
        }
    });
    bind!(on_previous_track, |ui, state| {
        if state.borrow().audio.current_time() > 3. {
            state.borrow().audio.set_current_time(0.);
        } else {
            let t = state.borrow_mut().queue.advance(true, false);
            if let Some(t) = t {
                start(&ui, state, t);
            }
        }
    });
    bind!(on_next_track, |ui, state| {
        let t = {
            let mut app = state.borrow_mut();
            let next = app.queue.advance(false, false);
            if next.is_some() {
                if let Some(current) = app.current.clone() {
                    let position = app.audio.current_time();
                    let duration = app.audio.duration();
                    app.store.record_skip_if_early(&current, position, duration);
                    save(&app);
                }
            }
            next
        };
        if let Some(t) = t {
            start(&ui, state, t);
        }
    });
    bind!(on_seek_to, |_ui, state, millis| {
        let mut a = state.borrow_mut();
        seek_to(&mut a, millis as f64 / 1000.);
    });
    bind!(on_volume_changed, |_ui, state, value| {
        let mut a = state.borrow_mut();
        a.store.settings.volume = value.clamp(0., 1.);
        a.audio.set_volume(a.store.settings.volume as f64);
        save(&a);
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
        // PC parity: rate/volume preference changes apply to the live element
        // immediately, not only on the next track start.
        a.audio
            .set_volume(a.store.settings.volume.clamp(0., 1.) as f64);
        a.audio.set_playback_rate(clamp_rate(a.store.settings.rate));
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
        save(&a);
    });
    bind!(on_appearance_changed, |ui, state, mode, hue| {
        let mut a = state.borrow_mut();
        a.store.settings.color_mode = ColorMode::from_name(&mode);
        a.store.settings.color_hue = (hue.round() as u16) % 360;
        ui.set_color_mode(a.store.settings.color_mode.as_str().into());
        ui.set_color_hue(a.store.settings.color_hue as f32);
        save(&a);
    });
    bind!(on_toggle_like, |ui, state, index| {
        let mut a = state.borrow_mut();
        let t = if index < 0 {
            a.current.clone()
        } else {
            a.visible.get(index as usize).cloned()
        };
        if let Some(t) = t {
            a.store.remember(t.clone());
            a.store.toggle_like_track(&t);
            a.library = a.store.library_tracks();
            let liked = a.store.is_liked(&t);
            crate::track_model::update_path(&ui, &t.path, |row| row.liked = liked);
            if a.current
                .as_ref()
                .is_some_and(|current| current.path == t.path)
            {
                ui.set_current_liked(liked);
                ui.set_current_disliked(a.store.is_disliked(&t));
            }
            save(&a);
            if ui.get_active_view() == "liked" {
                refresh(&ui, &mut a);
            }
        }
    });
    bind!(on_toggle_dislike, |ui, state, index| {
        let mut app = state.borrow_mut();
        let track = if index < 0 {
            app.current.clone()
        } else {
            app.visible.get(index as usize).cloned()
        };
        if let Some(track) = track {
            app.store.remember(track.clone());
            app.store.toggle_dislike_track(&track);
            app.library = app.store.library_tracks();
            let liked = app.store.is_liked(&track);
            let disliked = app.store.is_disliked(&track);
            crate::track_model::update_path(&ui, &track.path, |row| row.liked = liked);
            if app
                .current
                .as_ref()
                .is_some_and(|current| current.path == track.path)
            {
                ui.set_current_disliked(disliked);
                ui.set_current_liked(liked);
            }
            let refresh_home = ui.get_active_view() == "home";
            if refresh_home {
                app.home_recommendation_loaded = false;
            }
            save(&app);
            drop(app);
            if refresh_home {
                request_home_recommendations(&ui, &state);
            }
        }
    });
    bind!(on_toggle_shuffle, |ui, state| {
        let mut a = state.borrow_mut();
        a.store.settings.shuffle = !a.store.settings.shuffle;
        a.queue.shuffle = a.store.settings.shuffle;
        ui.set_shuffle(a.store.settings.shuffle);
        save(&a);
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
        save(&a);
    });
    bind!(on_add_source, |ui, state, _kind| {
        let weak = ui.as_weak();
        let shared = state.clone();
        spawn_local(async move {
            if let Ok(json) = JsFuture::from(pick_files()).await {
                if let Some(w) = weak.upgrade() {
                    if let Ok(tracks) =
                        serde_json::from_str::<Vec<Track>>(&json.as_string().unwrap_or_default())
                    {
                        let mut a = shared.borrow_mut();
                        a.store.remember_all(tracks);
                        a.library = a.store.library_tracks();
                        w.set_active_view("library".into());
                        refresh(&w, &mut a);
                        save(&a);
                    }
                }
            }
        });
    });
    bind!(on_scan, |ui, state| {
        refresh(&ui, &mut state.borrow_mut());
    });
    bind!(on_library_view_changed, |ui, state| {
        let mut a = state.borrow_mut();
        a.library_view.query = ui.get_library_query().to_string();
        a.library_view.filter = LibraryFilter::from_index(ui.get_library_filter_index());
        a.library_view.sort = LibrarySort::from_index(ui.get_library_sort_index());
        a.library_view.category = LibraryCategory::from_index(ui.get_library_category_index());
        refresh(&ui, &mut a);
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
        let Some(collection) = a
            .library_view
            .collections(&a.store, &source, |track| {
                !file_url(&track.path).is_empty()
                    || a.store.downloads.contains_key(&track.path)
                    || a.store.downloads.contains_key(&a.store.identity_key(track))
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
        ui.set_catalog_art(
            a.artwork
                .get(&collection.representative.path)
                .cloned()
                .unwrap_or_default(),
        );
        ui.set_catalog_track_count(collection.track_count as i32);
        ui.set_active_view("explore".into());
        ui.set_status("".into());
        refresh(&ui, &mut a);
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
            if action == "shuffle" {
                tracks = shuffle_tracks(tracks);
            }
            a.queue.shuffle = a.store.settings.shuffle;
            a.queue.repeat = a.store.settings.repeat.clone();
            let first = a.queue.select(tracks, 0);
            drop(a);
            if let Some(track) = first {
                start(&ui, &state, track);
            }
        }
    });
    bind!(on_library_track_action, |ui, state, index, action| {
        let mut a = state.borrow_mut();
        // Same index-space rule as the native controller: the player's up-next
        // list is the queue, not the page's visible rows.
        let track = action_track(&a, index, ui.get_track_action_from_queue());
        let Some(track) = track else {
            return;
        };
        match action.as_str() {
            "like" => {
                // Match the native path: remember search/explore tracks before
                // liking so they enter Liked and Library, not just the like set.
                a.store.remember(track.clone());
                a.store.toggle_like_track(&track);
                a.library = a.store.library_tracks();
                save(&a);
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
            save(&a);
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
            save(&a);
            ui.set_status(
                if excluded {
                    "Композиції прибрано з Vey. Файли залишилися на пристрої"
                } else {
                    "Композиції повернуто до бібліотеки"
                }
                .into(),
            );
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
            save(&a);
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
                start(&ui, &state, track);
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
                start(&ui, &state, track);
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
        save(&a);
        ui.set_dialog("".into());
        refresh(&ui, &mut a);
    });
}
