use super::*;
// Home combines history and cached recommendations. Resolve known download
// identities first, then only merge incomplete local/remote metadata when
// exactly one candidate has matching duration or artwork.
pub(super) fn home_tracks(store: &Store, tracks: impl IntoIterator<Item = Track>) -> Vec<Track> {
    let tracks = tracks.into_iter().map(|mut track| {
        if crate::services::track_video_id(&track).is_none() {
            if let Some(id) = store.identity_key(&track).strip_prefix("yt://") {
                if crate::services::video_id(id) {
                    track.video_id = Some(id.to_owned());
                }
            }
        }
        track
    });
    let mut tracks = crate::services::deduplicate_tracks(tracks);
    let matches = |a: &Track, b: &Track| {
        let title = crate::services::normalize_music_text(&a.title);
        let artist_missing = |t: &Track| {
            t.artist.trim().is_empty() || t.artist.eq_ignore_ascii_case("unknown artist")
        };
        let same_id = match (
            crate::services::track_video_id(a),
            crate::services::track_video_id(b),
        ) {
            (Some(left), Some(right)) => left == right,
            _ => true,
        };
        let duration = a.duration_secs > 0.0
            && b.duration_secs > 0.0
            && (a.duration_secs - b.duration_secs).abs() <= 5.0;
        let art = !a.thumbnail_url.is_empty() && a.thumbnail_url == b.thumbnail_url;
        !title.is_empty()
            && title == crate::services::normalize_music_text(&b.title)
            && artist_missing(a) != artist_missing(b)
            && crate::services::key_is_remote(&a.path) != crate::services::key_is_remote(&b.path)
            && same_id
            && (duration || art)
    };
    let mut removed = vec![false; tracks.len()];
    for i in 0..tracks.len() {
        if removed[i] {
            continue;
        }
        let candidates: Vec<_> = (0..tracks.len())
            .filter(|&j| j != i && !removed[j] && matches(&tracks[i], &tracks[j]))
            .collect();
        if candidates.len() != 1 {
            continue;
        }
        let j = candidates[0];
        if (0..tracks.len())
            .filter(|&k| k != j && !removed[k] && matches(&tracks[j], &tracks[k]))
            .count()
            != 1
        {
            continue;
        }
        let (first, second) = (i.min(j), i.max(j));
        let mut merged = if tracks[first].artist.trim().is_empty()
            || tracks[first].artist.eq_ignore_ascii_case("unknown artist")
        {
            tracks[second].clone()
        } else {
            tracks[first].clone()
        };
        if merged.thumbnail_url.is_empty() {
            merged.thumbnail_url = if tracks[first].thumbnail_url.is_empty() {
                tracks[second].thumbnail_url.clone()
            } else {
                tracks[first].thumbnail_url.clone()
            };
        }
        if !crate::services::key_is_remote(&tracks[first].path) {
            merged.path = tracks[first].path.clone();
        } else if !crate::services::key_is_remote(&tracks[second].path) {
            merged.path = tracks[second].path.clone();
        }
        if crate::services::track_video_id(&merged).is_none() {
            merged.video_id = crate::services::track_video_id(&tracks[first])
                .or_else(|| crate::services::track_video_id(&tracks[second]))
                .map(str::to_owned);
        }
        tracks[first] = merged;
        removed[second] = true;
    }
    tracks
        .into_iter()
        .zip(removed)
        .filter_map(|(track, removed)| (!removed).then_some(track))
        .collect()
}

pub fn compose(store: &Store) -> Vec<Section> {
    let mut sections = vec![];
    let recent = if store.history.is_empty() {
        store.library_tracks()
    } else {
        home_tracks(store, store.history.iter().map(|h| h.track.clone()))
    };
    let mut again = vec![];
    for playlist in store.playlists.iter().rev().take(3) {
        let first = store.tracks.iter().find(|t| {
            playlist
                .tracks
                .iter()
                .any(|key| key == &t.path || key == &store.identity_key(t))
        });
        again.push(Item {
            key: format!("local-playlist:{}", playlist.id),
            kind: "playlist".into(),
            title: playlist.name.clone(),
            subtitle: format!("{} · {}", playlist.author, playlist.tracks.len())
                .trim_start_matches(" · ")
                .into(),
            browse_id: playlist.id.clone(),
            path: first
                .map(|t| t.path.clone())
                .unwrap_or_else(|| format!("playlist-art:{}", playlist.id)),
            video_id: first
                .and_then(crate::services::track_video_id)
                .unwrap_or_default()
                .into(),
            thumbnail_url: first.map(|t| t.thumbnail_url.clone()).unwrap_or_default(),
            ..Item::default()
        });
    }
    again.extend(recent.iter().take(10).map(Item::song));
    again.truncate(12);
    if !again.is_empty() {
        sections.push(Section {
            key: "again".into(),
            title: "Послухати ще раз".into(),
            subtitle: "ВАША МУЗИКА".into(),
            kind: "mixed".into(),
            items: again,
        });
    }
    if !store.recommendations.tracks.is_empty() {
        sections.push(Section {
            key: "recommendations".into(),
            title: "Щоденні рекомендації".into(),
            subtitle: "ДЛЯ ВАС".into(),
            kind: "song".into(),
            items: home_tracks(store, store.recommendations.tracks.iter().cloned())
                .iter()
                .take(12)
                .map(Item::song)
                .collect(),
        });
    }
    // Vey and the public catalog remain primary. The connected YouTube Music
    // account contributes at most one supplementary shelf per media type.
    let mut public: Vec<_> = store
        .home_catalog
        .sections
        .iter()
        .take(7)
        .cloned()
        .collect();
    for kind in ["song", "video", "album", "artist"] {
        if let Some(section) = store
            .personalized_home_catalog
            .sections
            .iter()
            .find(|section| section.kind == kind)
        {
            let mut section = section.clone();
            section.items.truncate(5);
            section.subtitle = if section.subtitle.is_empty() {
                "YouTube Music".into()
            } else {
                format!("YouTube Music · {}", section.subtitle)
            };
            public.push(section);
        }
    }
    let library = store.library_tracks();
    if !public.iter().any(|s| s.kind == "album") {
        let mut seen = HashSet::new();
        let items: Vec<_> = library
            .iter()
            .filter(|track| {
                !track.album.trim().is_empty()
                    && !track.artist.trim().is_empty()
                    && !track.artist.eq_ignore_ascii_case("unknown artist")
                    && seen.insert((
                        crate::services::normalize_music_text(&track.artist),
                        crate::services::normalize_music_text(&track.album),
                    ))
            })
            .take(10)
            .map(|track| {
                let mut item = Item::song(track);
                item.kind = "album".into();
                item.key = format!(
                    "local-album:{}",
                    serde_json::to_string(&(
                        crate::services::normalize_music_text(&track.artist),
                        crate::services::normalize_music_text(&track.album),
                    ))
                    .unwrap_or_default()
                );
                item.title = track.album.clone();
                item.subtitle = track.artist.clone();
                item
            })
            .collect();
        if !items.is_empty() {
            public.push(Section {
                key: "library-albums".into(),
                title: "Альбоми".into(),
                subtitle: "ВАША МУЗИКА".into(),
                kind: "album".into(),
                items,
                ..Section::default()
            });
        }
    }
    if !public.iter().any(|s| s.kind == "artist") {
        let mut seen = HashSet::new();
        let items: Vec<_> = library
            .iter()
            .filter(|track| {
                !track.artist.trim().is_empty()
                    && !track.artist.eq_ignore_ascii_case("unknown artist")
                    && seen.insert(crate::services::normalize_music_text(&track.artist))
            })
            .take(10)
            .map(|track| {
                let mut item = Item::song(track);
                item.kind = "artist".into();
                item.key = format!(
                    "local-artist:{}",
                    crate::services::normalize_music_text(&track.artist)
                );
                item.title = track.artist.clone();
                item.subtitle = String::new();
                item
            })
            .collect();
        if !items.is_empty() {
            public.push(Section {
                key: "library-artists".into(),
                title: "Виконавці".into(),
                kind: "artist".into(),
                items,
                ..Section::default()
            });
        }
    }
    if !public.iter().any(|section| section.kind == "video") {
        let mut seen_videos = HashSet::new();
        let videos: Vec<_> = store
            .recommendations
            .tracks
            .iter()
            .chain(recent.iter())
            .filter_map(|track| {
                let id = track
                    .clip_video_id
                    .as_deref()
                    .filter(|id| crate::services::video_id(id))?;
                if !seen_videos.insert(id.to_owned()) {
                    return None;
                }
                let mut video = Item::song(track);
                video.key = format!("yt://{id}");
                video.path = video.key.clone();
                video.video_id = id.into();
                video.kind = "video".into();
                video.thumbnail_url = format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg");
                Some(video)
            })
            .take(10)
            .collect();
        if !videos.is_empty() {
            public.insert(
                0,
                Section {
                    key: "videos".into(),
                    title: "Музичні відео для вас".into(),
                    kind: "video".into(),
                    items: videos,
                    ..Section::default()
                },
            );
        }
    }
    sections.extend(public.into_iter().filter(|s| !s.items.is_empty()).take(11));
    let quick = home_tracks(
        store,
        recent
            .into_iter()
            .chain(store.recommendations.tracks.iter().cloned()),
    );
    if !quick.is_empty() {
        sections.push(Section {
            key: "quick".into(),
            title: "Швидкий вибір".into(),
            kind: "quick".into(),
            items: quick.iter().take(12).map(Item::song).collect(),
            ..Section::default()
        });
    }
    match store.settings.home_layout {
        2 => sections.sort_by_key(|s| s.kind != "quick"),
        3 => sections.sort_by_key(|s| s.key == "again" || s.key == "recommendations"),
        4 => sections.sort_by_key(|s| s.kind != "playlist"),
        5 => sections.sort_by_key(|s| s.kind != "artist"),
        _ => {}
    }
    sections
}
pub fn update_art(w: &MainWindow, path: &str, art: &slint::Image) {
    for shelves in [w.get_home_shelves(), w.get_catalog_shelves()] {
        for shelf in shelves.iter() {
            if let Some(items) = shelf.items.as_any().downcast_ref::<VecModel<HomeItemRow>>() {
                for index in 0..items.row_count() {
                    let Some(mut row) = items.row_data(index) else {
                        continue;
                    };
                    if row.art_key == path && row.art != *art {
                        row.art = art.clone();
                        items.set_row_data(index, row);
                    }
                }
            }
        }
    }
}
pub(super) fn section_rows(
    sections: &[Section],
    old: slint::ModelRc<HomeShelfRow>,
) -> Vec<HomeShelfRow> {
    let previous: HashMap<String, slint::Image> = old
        .iter()
        .flat_map(|s| {
            s.items
                .iter()
                .map(|item| (item.art_key.to_string(), item.art))
                .collect::<Vec<_>>()
        })
        .collect();
    sections
        .iter()
        .map(|s| HomeShelfRow {
            key: s.key.clone().into(),
            title: s.title.clone().into(),
            subtitle: s.subtitle.clone().into(),
            kind: s.kind.clone().into(),
            items: Rc::new(VecModel::from(
                s.items
                    .iter()
                    .map(|item| HomeItemRow {
                        key: item.key.clone().into(),
                        art_key: item.path.clone().into(),
                        title: item.title.clone().into(),
                        subtitle: item.subtitle.clone().into(),
                        kind: item.kind.clone().into(),
                        duration: if item.duration_secs > 0.0 {
                            format!(
                                "{}:{:02}",
                                item.duration_secs as u64 / 60,
                                item.duration_secs as u64 % 60
                            )
                            .into()
                        } else {
                            "".into()
                        },
                        art: previous.get(&item.path).cloned().unwrap_or_default(),
                    })
                    .collect::<Vec<_>>(),
            ))
            .into(),
        })
        .collect()
}
pub fn sync_artist_page(w: &MainWindow, catalog: &Catalog) {
    let rows = section_rows(&catalog.sections, w.get_catalog_shelves());
    w.set_catalog_shelves(Rc::new(VecModel::from(rows)).into());
}
pub fn request_artist_art(w: &MainWindow, catalog: &Catalog) {
    if w.get_active_view() == "explore" {
        request_art(w, &catalog.sections);
    }
}
pub(super) fn sync(w: &MainWindow, store: &Store, signature: &RefCell<String>) {
    let sections = compose(store);
    let next = serde_json::to_string(&sections).unwrap_or_default();
    if *signature.borrow() == next {
        if w.get_active_view() == "home" {
            request_art(w, &sections);
        }
        return;
    }
    *signature.borrow_mut() = next;
    let rows = section_rows(&sections, w.get_home_shelves());
    w.set_home_shelves(Rc::new(VecModel::from(rows)).into());
    let filters: Vec<slint::SharedString> = std::iter::once("all")
        .chain(
            ["video", "album", "artist", "playlist"]
                .into_iter()
                .filter(|kind| sections.iter().any(|s| s.kind == *kind)),
        )
        .map(Into::into)
        .collect();
    w.set_home_filters(Rc::new(VecModel::from(filters)).into());
    if w.get_active_view() == "home" {
        request_art(w, &sections);
    }
}
pub(super) fn request_art(w: &MainWindow, sections: &[Section]) {
    let mut requested = HashSet::new();
    for section in sections {
        for item in &section.items {
            // The same recording may appear on multiple shelves. Send one
            // request to the shared cache/queue per identity during this pass.
            if !requested.insert(item.path.as_str()) {
                continue;
            }
            if let Ok(track) = serde_json::to_string(&item.artwork_track()) {
                w.invoke_request_discovery_art(track.into());
            }
        }
    }
}
pub(super) struct HomeFetch {
    catalog: Catalog,
    personalized: bool,
    #[cfg(not(target_arch = "wasm32"))]
    connection_generation: u64,
}
pub(super) fn fetch(query: Option<String>, tx: mpsc::Sender<Result<HomeFetch, String>>) {
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::spawn(move || {
        let (generation, connection) = crate::music_accounts::home_connection();
        let result = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())
            .and_then(|rt| {
                rt.block_on(async move {
                    if let Some((target, owner)) = connection {
                        if let Ok(Ok(catalog)) = tokio::time::timeout(
                            Duration::from_secs(30),
                            crate::youtube_browser::home(&target, &owner),
                        )
                        .await
                        {
                            return Ok(HomeFetch {
                                catalog,
                                personalized: true,
                                connection_generation: generation,
                            });
                        }
                    }
                    crate::native::ytm_home_catalog(query)
                        .await
                        .map(|catalog| HomeFetch {
                            catalog,
                            personalized: false,
                            connection_generation: generation,
                        })
                })
            });
        let _ = tx.send(Ok(result.unwrap_or_else(|_| HomeFetch {
            catalog: Catalog::default(),
            personalized: false,
            connection_generation: generation,
        })));
    });
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move {
        let origin = web_sys::window()
            .and_then(|w| w.location().origin().ok())
            .unwrap_or_default();
        let result = async {
            let response = reqwest::Client::new()
                .get(format!("{origin}/api/home"))
                .query(&[("q", query.unwrap_or_default())])
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if !response.status().is_success() {
                return Err("Home catalog unavailable".into());
            }
            response
                .json::<Catalog>()
                .await
                .map(|catalog| HomeFetch {
                    catalog,
                    personalized: false,
                })
                .map_err(|e| e.to_string())
        }
        .await;
        let _ = tx.send(result);
    });
}
pub fn install(w: &MainWindow, get: Rc<dyn Fn() -> Store>, apply: Rc<dyn Fn(Store)>) {
    let signature = Rc::new(RefCell::new(String::new()));
    let weak = w.as_weak();
    let current = get.clone();
    w.on_sync_home(move || {
        if let Some(w) = weak.upgrade() {
            sync(&w, &current(), &signature);
        }
    });
    let weak = w.as_weak();
    let current = get.clone();
    w.on_open_home_item(move |shelf_key, key| {
        let Some(w) = weak.upgrade() else {
            return;
        };
        let store = current();
        let sections = if w.get_active_view() == "explore" {
            store.artist_page_catalog.sections.clone()
        } else {
            compose(&store)
        };
        let Some(section) = sections.into_iter().find(|s| s.key == shelf_key.as_str()) else {
            return;
        };
        let Some(item) = section.items.iter().find(|item| item.key == key.as_str()) else {
            return;
        };
        if item.track().is_some() {
            let tracks: Vec<_> = section.items.iter().filter_map(Item::track).collect();
            let index = tracks
                .iter()
                .position(|track| track.path == item.path)
                .unwrap_or(0);
            w.invoke_play_discovery_items(
                serde_json::to_string(&Selection { tracks, index })
                    .unwrap_or_default()
                    .into(),
                item.kind == "video",
            );
        } else if let Some(id) = item.key.strip_prefix("local-playlist:") {
            w.invoke_open_playlist(id.into());
        } else if item.key.starts_with("local-artist:") {
            w.invoke_open_discovery_collection(
                "".into(),
                serde_json::to_string(item).unwrap_or_default().into(),
            );
        } else {
            w.invoke_open_discovery_collection(
                item.browse_id.clone().into(),
                serde_json::to_string(item).unwrap_or_default().into(),
            );
        }
    });
    let weak = w.as_weak();
    let current = get.clone();
    w.on_play_home_shelf(move |key| {
        let Some(w) = weak.upgrade() else {
            return;
        };
        let store = current();
        let sections = if w.get_active_view() == "explore" {
            store.artist_page_catalog.sections.clone()
        } else {
            compose(&store)
        };
        if let Some(section) = sections.into_iter().find(|s| s.key == key.as_str()) {
            let tracks: Vec<_> = section.items.iter().filter_map(Item::track).collect();
            if !tracks.is_empty() {
                w.invoke_play_discovery_items(
                    serde_json::to_string(&Selection { tracks, index: 0 })
                        .unwrap_or_default()
                        .into(),
                    section.kind == "video",
                );
            }
        }
    });
    let (tx, rx) = mpsc::channel();
    let timer = Rc::new(slint::Timer::default());
    let keep_timer = timer.clone();
    let weak = w.as_weak();
    let current = get.clone();
    w.on_request_home_catalog(move || {
        let _ = &keep_timer;
        let Some(w) = weak.upgrade() else {
            return;
        };
        if w.get_home_catalog_loading() {
            return;
        }
        w.set_home_catalog_loading(true);
        w.set_home_catalog_failed(false);
        let store = current();
        let query = store
            .history
            .first()
            .map(|h| h.track.artist.clone())
            .filter(|q| !q.is_empty());
        fetch(query, tx.clone());
    });
    let weak = w.as_weak();
    let current = get.clone();
    let last_check = Rc::new(RefCell::new(web_time::Instant::now()));
    let revision = Rc::new(RefCell::new(-1));
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(100),
        move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            if let Ok(result) = rx.try_recv() {
                w.set_home_catalog_loading(false);
                match result {
                    Ok(result) => {
                        #[cfg(not(target_arch = "wasm32"))]
                        if result.connection_generation
                            != crate::music_accounts::home_connection().0
                        {
                            w.invoke_request_home_catalog();
                            return;
                        }
                        if result.catalog.sections.is_empty() {
                            w.set_home_catalog_failed(true);
                            return;
                        }
                        let mut store = current();
                        if result.personalized {
                            store.personalized_home_catalog = result.catalog;
                        } else {
                            store.personalized_home_catalog = Catalog::default();
                            store.home_catalog = result.catalog;
                        }
                        apply(store);
                    }
                    Err(_) => w.set_home_catalog_failed(true),
                }
            }
            if *revision.borrow() != w.get_home_revision() {
                *revision.borrow_mut() = w.get_home_revision();
                w.invoke_sync_home();
            }
            if last_check.borrow().elapsed() > Duration::from_secs(60) {
                *last_check.borrow_mut() = web_time::Instant::now();
                let store = current();
                let updated_at = if store.personalized_home_catalog.sections.is_empty() {
                    store.home_catalog.updated_at
                } else {
                    store.personalized_home_catalog.updated_at
                };
                if w.get_active_view() == "home"
                    && updated_at.saturating_add(3_600_000) < crate::services::now_ms()
                {
                    w.invoke_request_home_catalog();
                }
            }
        },
    );
    w.invoke_sync_home();
    #[cfg(not(target_arch = "wasm32"))]
    let connected = crate::music_accounts::home_connection().1.is_some();
    #[cfg(target_arch = "wasm32")]
    let connected = false;
    if connected
        || get().home_catalog.updated_at.saturating_add(3_600_000) < crate::services::now_ms()
    {
        w.invoke_request_home_catalog();
    }
}
