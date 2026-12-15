use super::*;
pub(super) struct WebApp {
    pub(super) store: Store,
    pub(super) page_results: HashMap<String, Vec<Track>>,
    pub(super) library: Vec<Track>,
    pub(super) library_view: LibraryViewState,
    pub(super) visible: Vec<Track>,
    pub(super) queue: Queue,
    pub(super) download_pending: HashSet<String>,
    pub(super) download_progress: HashMap<String, i32>,
    pub(super) download_ids: HashMap<String, String>,
    pub(super) download_callbacks: HashMap<String, Closure<dyn FnMut(f64)>>,
    pub(super) current: Option<Track>,
    pub(super) playlist: String,
    pub(super) audio: web_sys::HtmlAudioElement,
    pub(super) alternatives: Vec<LyricsAlternative>,
    pub(super) enrichment_attempts: RefCell<HashSet<String>>,
    pub(super) kugou_supplement_attempts: HashSet<String>,
    pub(super) self_ref: std::rc::Weak<RefCell<WebApp>>,
    pub(super) artwork: HashMap<String, slint::Image>,
    pub(super) artwork_pending: HashSet<String>,
    pub(super) artwork_queue: VecDeque<Track>,
    pub(super) artwork_failed: HashMap<String, web_time::Instant>,
    pub(super) generation: u64,
    pub(super) home_recommendation_generation: u64,
    pub(super) home_recommendation_loading: bool,
    pub(super) home_recommendation_loaded: bool,
    pub(super) home_recommendations: Vec<Track>,
    pub(super) search_index: crate::search_index::SearchIndex,
    pub(super) search_cache: crate::search_index::SearchCache,
    pub(super) pending_search: Option<(web_time::Instant, String)>,
    pub(super) lyric_generation: u64,
    pub(super) playback_generation: u64,
    pub(super) playback_recorded: bool,
    pub(super) ended: bool,
    /// A play() rejected by autoplay policy after a non-gesture advance
    /// (track end / queue next). Retried on the next user gesture.
    pub(super) pending_play: bool,
    /// Seek requested before metadata was ready; applied once duration lands.
    pub(super) pending_seek: Option<f64>,
    /// Consecutive fatal-error re-resolves for the current track (retry once).
    pub(super) playback_retries: u8,
    pub(super) save_due: Cell<Option<web_time::Instant>>,
    pub(super) media_handler: Option<Closure<dyn FnMut(String, f64)>>,
}
pub(super) fn apply_viewport_insets(w: &MainWindow) {
    if let Ok([top, bottom, left, right]) = serde_json::from_str::<[f32; 4]>(&viewport_insets()) {
        w.set_safe_top(top);
        w.set_safe_bottom(bottom);
        w.set_safe_left(left);
        w.set_safe_right(right);
    }
}
/// Publish the soft keyboard as virtual-keyboard insets. The browser reports the
/// IME through the visual viewport, not through `env(safe-area-inset-*)`, so the
/// same Slint IME contract as Android needs this bridge.
pub(super) fn apply_keyboard_insets(w: &MainWindow) {
    if let Ok([height, top]) = serde_json::from_str::<[f32; 2]>(&visual_viewport_insets()) {
        let height = if height > 0.5 { height } else { 0.0 };
        let top = if height > 0.0 { top.max(0.0) } else { 0.0 };
        if (w.get_virtual_keyboard_height_override() - height).abs() > 0.5
            || (w.get_virtual_keyboard_top_override() - top).abs() > 0.5
        {
            w.set_virtual_keyboard_height_override(height);
            w.set_virtual_keyboard_top_override(top);
        }
    }
}
pub(super) fn api(path: &str) -> String {
    format!(
        "{}{}",
        web_sys::window()
            .and_then(|w| w.location().origin().ok())
            .unwrap_or_default(),
        path
    )
}
/// Clamp a playback-rate setting the way the native engine does (audio.rs):
/// the raw preference can be any f32 the UI slider produced.
pub(super) fn clamp_rate(rate: f32) -> f64 {
    if rate.is_finite() {
        (rate as f64).clamp(0.5, 2.0)
    } else {
        1.0
    }
}
/// Start playback and mirror the PC contract: a rejected play() promise
/// (autoplay policy after a non-gesture advance, unsupported src) must never
/// fail silently. `NotAllowedError` arms `pending_play` so the next user
/// gesture retries inside `resume_pending_play`; other errors surface in the
/// status line. Generation-guarded like the original start() handler.
pub(super) fn play_and_watch(w: &MainWindow, a: &Rc<RefCell<WebApp>>, generation: u64) {
    let play = a.borrow().audio.play();
    let Ok(promise) = play else {
        w.set_status("Не вдалося почати відтворення. Натисніть кнопку відтворення.".into());
        return;
    };
    let weak = w.as_weak();
    let shared = Rc::downgrade(a);
    spawn_local(async move {
        if let Err(error) = JsFuture::from(promise).await {
            let name = js_sys::Reflect::get(&error, &JsValue::from_str("name"))
                .ok()
                .and_then(|name| name.as_string());
            let Some(state) = shared.upgrade() else {
                return;
            };
            let mut state = state.borrow_mut();
            if state.playback_generation != generation {
                return;
            }
            if name.as_deref() == Some("AbortError") {
                return;
            }
            if name.as_deref() == Some("NotAllowedError") {
                state.pending_play = true;
            }
            drop(state);
            if let Some(w) = weak.upgrade() {
                w.set_status(
                    "Відтворення заблоковано браузером. Натисніть кнопку відтворення.".into(),
                );
            }
        } else if let Some(state) = shared.upgrade() {
            state.borrow_mut().pending_play = false;
        }
    });
}
/// Retry a policy-blocked play() from inside a user-gesture call stack
/// (play-toggle callback, media-session handler, or next track click).
pub(super) fn resume_pending_play(w: &MainWindow, a: &Rc<RefCell<WebApp>>) {
    let pending = {
        let mut state = a.borrow_mut();
        if state.pending_play {
            state.pending_play = false;
            true
        } else {
            false
        }
    };
    if pending {
        let generation = a.borrow().playback_generation;
        play_and_watch(w, a, generation);
    }
}
/// `/api/audio/{id}` URL carrying the browser-declared decodable containers
/// so the Worker resolver never hands Safari a WebM/Opus pick its <audio>
/// cannot decode.
///
/// The canPlayType probe runs on a throwaway HtmlAudioElement created here
/// in Rust — deliberately NOT through a bridge.js wasm-bindgen import. An
/// older cached bridge.js (pinned for a year by an immutable Cache-Control
/// we shipped briefly) lacks newer exports, and a missing named export
/// makes the whole module graph fail to link (SyntaxError at load). Keeping
/// the probe in Rust makes the glue link against ANY cached bridge.js.
pub(super) fn audio_url(video_id: &str) -> String {
    static FORMATS: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let formats = FORMATS.get_or_init(|| {
        let probe = web_sys::HtmlAudioElement::new().ok();
        const CANDIDATES: [&str; 6] = [
            "audio/mp4",
            "audio/mpeg",
            "audio/ogg",
            "audio/webm",
            "audio/flac",
            "audio/wav",
        ];
        CANDIDATES
            .iter()
            .filter(|mime| {
                probe
                    .as_ref()
                    .is_some_and(|el| !el.can_play_type(mime).is_empty())
            })
            .copied()
            .collect::<Vec<_>>()
            .join(",")
    });
    if formats.trim().is_empty() {
        api(&format!("/api/audio/{video_id}"))
    } else {
        api(&format!(
            "/api/audio/{video_id}?formats={}",
            js_sys::encode_uri_component(formats)
        ))
    }
}
/// Apply a seek with the native contract: clamp into [0, duration] when the
/// duration is known, and defer until metadata loads when it is not (browsers
/// silently drop a currentTime set before readyState >= 1).
pub(super) fn seek_to(state: &mut WebApp, seconds: f64) {
    let target = if seconds.is_finite() {
        seconds.max(0.)
    } else {
        0.
    };
    let duration = state.audio.duration();
    let ready = state.audio.ready_state() >= 1;
    if ready && duration.is_finite() && duration > 0. {
        state.audio.set_current_time(target.min(duration));
        state.pending_seek = None;
    } else if ready {
        state.audio.set_current_time(target);
        state.pending_seek = None;
    } else {
        state.pending_seek = Some(target);
    }
}
pub(super) fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(v)))
}
pub(super) fn save(a: &WebApp) {
    if a.save_due.get().is_none() {
        a.save_due
            .set(Some(web_time::Instant::now() + Duration::from_millis(200)));
    }
}
/// `blob:` object URLs are session-local: they die with the page. Persisting one
/// stores a dead link that artwork loading fetches first after a reload, so strip
/// them from the written copy. The in-memory value stays valid for this session.
pub(super) fn strip_session_urls(store: &mut Store) {
    for track in &mut store.tracks {
        if track.thumbnail_url.starts_with("blob:") {
            track.thumbnail_url.clear();
        }
    }
}
pub(super) fn flush_save(a: &WebApp) {
    if a.save_due.take().is_none() {
        return;
    }
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let mut store = a.store.clone();
        strip_session_urls(&mut store);
        if let Ok(json) = serde_json::to_string(&store) {
            if storage.set_item("vey.rust.v1", &json).is_err() {
                web_sys::console::warn_1(&"Vey: could not persist local state".into());
            }
        }
    }
}
pub(super) fn playlist_detail(p: &Playlist) -> String {
    let author = if p.author.trim().is_empty() {
        "Ви"
    } else {
        p.author.trim()
    };
    let days = crate::services::now_ms().saturating_sub(p.updated_at) / 86_400_000;
    let modified = if p.updated_at == 0 {
        "ще не змінювався".to_string()
    } else {
        match days {
            0 => "змінено сьогодні".to_string(),
            1 => "змінено учора".to_string(),
            n => format!("змінено {n} дн. тому"),
        }
    };
    format!(
        "{} · {} · {}",
        crate::i18n::plural(
            crate::i18n::current(),
            p.tracks.len() as i32,
            "композиція",
            "композиції",
            "композицій"
        ),
        author,
        modified
    )
}
pub(super) fn refresh_playlist_rows(w: &MainWindow, a: &WebApp) {
    if let Some(p) = a.store.playlists.iter().find(|p| p.id == a.playlist) {
        w.set_playlist_title(p.name.clone().into());
        w.set_playlist_detail(playlist_detail(p).into());
        w.set_playlist_public(p.is_public);
        w.set_playlist_art(
            p.tracks
                .first()
                .and_then(|path| a.artwork.get(path))
                .cloned()
                .unwrap_or_default(),
        );
    } else {
        w.set_playlist_detail("".into());
        w.set_playlist_public(false);
        w.set_playlist_art(slint::Image::default());
    }
    w.set_playlists(model(
        a.store
            .playlists
            .iter()
            .map(|p| PlaylistRow {
                id: p.id.clone().into(),
                name: p.name.clone().into(),
                detail: playlist_detail(p).into(),
                art: p
                    .tracks
                    .first()
                    .and_then(|path| a.artwork.get(path))
                    .cloned()
                    .unwrap_or_default(),
            })
            .collect(),
    ));
    w.set_playlist_destinations(w.get_playlists());
}
pub(super) fn refresh_queue_view(w: &MainWindow, a: &WebApp) {
    w.set_queue_tracks(model(
        a.queue
            .tracks
            .iter()
            .map(|track| TrackRow {
                title: track.title.clone().into(),
                artist: track.artist.clone().into(),
                album: track.album.clone().into(),
                path: track.path.clone().into(),
                duration: format_time(track.duration_secs).into(),
                art: a.artwork.get(&track.path).cloned().unwrap_or_default(),
                liked: a.store.is_liked(track),
                downloaded: !file_url(&track.path).is_empty()
                    || a.store.downloads.contains_key(&track.path)
                    || a.store.downloads.contains_key(&a.store.identity_key(track)),
                ..Default::default()
            })
            .collect(),
    ));
    w.set_queue_current_index(a.queue.index.map_or(-1, |index| index as i32));
}
pub(super) fn refresh(w: &MainWindow, a: &mut WebApp) {
    w.set_home_revision(w.get_home_revision().wrapping_add(1));
    a.visible = match w.get_active_view().as_str() {
        "home" => {
            if a.store.history.is_empty() {
                a.library.clone()
            } else {
                a.store.history.iter().map(|h| h.track.clone()).collect()
            }
        }
        "library" => {
            if matches!(
                a.library_view.category,
                LibraryCategory::Albums | LibraryCategory::Artists | LibraryCategory::Playlists
            ) {
                Vec::new()
            } else {
                let source = if a.library_view.filter == LibraryFilter::Excluded {
                    a.store.excluded_library_tracks()
                } else {
                    a.library.clone()
                };
                let local_urls: HashSet<String> = source
                    .iter()
                    .filter(|track| !crate::services::key_is_remote(&track.path))
                    .filter(|track| !file_url(&track.path).is_empty())
                    .map(|track| track.path.clone())
                    .collect();
                a.library_view.apply(&a.store, &source, |track| {
                    local_urls.contains(&track.path)
                        || a.store.downloads.contains_key(&track.path)
                        || a.store.downloads.contains_key(&a.store.identity_key(track))
                })
            }
        }
        "liked" => a
            .store
            .library_tracks()
            .into_iter()
            .filter(|t| a.store.is_liked(t))
            .collect(),
        "queue" => a.queue.tracks.clone(),
        "playlist" => a.store.playlist_tracks(&a.playlist),
        _ => a.visible.clone(),
    };
    let library_count = if a.library_view.filter == LibraryFilter::Excluded {
        a.store.excluded_library_tracks().len()
    } else {
        a.library.len()
    };
    w.set_library_category_index(match a.library_view.category {
        LibraryCategory::Songs => 0,
        LibraryCategory::Albums => 1,
        LibraryCategory::Artists => 2,
        LibraryCategory::Playlists => 3,
        LibraryCategory::Downloads => 4,
    });
    w.set_library_total_count(library_count as i32);
    w.set_library_selected_count(a.library_view.selected.len() as i32);
    w.set_library_scanning(false);
    refresh_queue_view(w, a);
    let selected_tracks: Vec<_> = if a.library_view.selected.is_empty() {
        Vec::new()
    } else {
        a.library
            .iter()
            .filter(|track| {
                a.library_view
                    .selected
                    .contains(&a.store.identity_key(track))
            })
            .collect()
    };
    w.set_library_selection_all_liked(
        !selected_tracks.is_empty() && selected_tracks.iter().all(|track| a.store.is_liked(track)),
    );
    if w.get_active_view() == "library"
        && matches!(
            a.library_view.category,
            LibraryCategory::Albums | LibraryCategory::Artists | LibraryCategory::Playlists
        )
    {
        let collection_source = if a.library_view.filter == LibraryFilter::Excluded {
            a.store.excluded_library_tracks()
        } else {
            a.library.clone()
        };
        let collections = a
            .library_view
            .collections(&a.store, &collection_source, |track| {
                !file_url(&track.path).is_empty()
                    || a.store.downloads.contains_key(&track.path)
                    || a.store.downloads.contains_key(&a.store.identity_key(track))
            });
        w.set_library_collections(model(
            collections
                .iter()
                .map(|collection| LibraryCollectionRow {
                    kind: collection.kind.clone().into(),
                    key: collection.key.clone().into(),
                    title: collection.title.clone().into(),
                    subtitle: if collection.kind == "playlist" {
                        String::new()
                    } else {
                        collection.subtitle.clone()
                    }
                    .into(),
                    count: collection.track_count as i32,
                    art: a
                        .artwork
                        .get(&collection.representative.path)
                        .cloned()
                        .unwrap_or_default(),
                })
                .collect(),
        ));
    } else if w.get_active_view() == "library" {
        w.set_library_collections(model(Vec::new()));
    }
    if matches!(w.get_active_view().as_str(), "search" | "explore") {
        a.page_results
            .insert(w.get_active_view().to_string(), a.visible.clone());
    }
    crate::track_model::set_tracks(
        w,
        a.visible
            .iter()
            .map(|t| TrackRow {
                title: t.title.clone().into(),
                artist: t.artist.clone().into(),
                album: t.album.clone().into(),
                path: t.path.clone().into(),
                duration: format_time(t.duration_secs).into(),
                art: a.artwork.get(&t.path).cloned().unwrap_or_default(),
                liked: a.store.is_liked(t),
                downloading: a.download_pending.contains(&t.path),
                download_progress: a.download_progress.get(&t.path).copied().unwrap_or(-1),
                downloaded: !file_url(&t.path).is_empty()
                    || a.store.downloads.contains_key(&t.path)
                    || a.store.downloads.contains_key(&a.store.identity_key(t)),
                selected: a.library_view.selected.contains(&a.store.identity_key(t)),
                missing: !crate::services::key_is_remote(&t.path) && file_url(&t.path).is_empty(),
                ..Default::default()
            })
            .collect(),
    );
    crate::track_model::set_home_recommendations(
        w,
        a.home_recommendations
            .iter()
            .map(|track| TrackRow {
                title: track.title.clone().into(),
                artist: track.artist.clone().into(),
                album: track.album.clone().into(),
                path: track.path.clone().into(),
                duration: format_time(track.duration_secs).into(),
                art: a.artwork.get(&track.path).cloned().unwrap_or_default(),
                liked: a.store.is_liked(track),
                downloaded: !file_url(&track.path).is_empty(),
                ..Default::default()
            })
            .collect(),
    );
    refresh_playlist_rows(w, a);
    if let Some(t) = &a.current {
        w.set_current_liked(a.store.is_liked(t));
        w.set_current_disliked(a.store.is_disliked(t));
        let available = !file_url(&t.path).is_empty();
        w.set_current_downloaded(available);
        w.set_current_downloading(a.download_pending.contains(&t.path));
        w.set_current_download_progress(a.download_progress.get(&t.path).copied().unwrap_or(-1));
        w.set_current_local(available);
    }
}
pub(super) fn format_time(s: f64) -> String {
    let s = if s.is_finite() { s.max(0.) as u64 } else { 0 };
    format!("{}:{:02}", s / 60, s % 60)
}
pub(super) fn selected(a: &WebApp, index: i32) -> Option<Track> {
    if index < 0 {
        a.current.clone()
    } else {
        a.visible.get(index as usize).cloned()
    }
}
/// Resolve a track-action index against the list it was opened from: the
/// player's up-next queue and the visible page rows are separate index spaces.
pub(super) fn action_track(a: &WebApp, index: i32, from_queue: bool) -> Option<Track> {
    if from_queue {
        a.queue.tracks.get(index.max(0) as usize).cloned()
    } else {
        selected(a, index)
    }
}
pub(super) fn selected_library_tracks(a: &WebApp) -> Vec<Track> {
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
pub(super) fn apply_artwork(w: &MainWindow, image: slint::Image) {
    w.set_current_art(image);
}
pub(super) fn load_artwork(w: &MainWindow, a: &Rc<RefCell<WebApp>>, track: &Track) {
    if crate::artwork::remote_urls(track).is_empty() {
        return;
    }
    let path = track.path.clone();
    let mut app = a.borrow_mut();
    let priority = app
        .current
        .as_ref()
        .is_some_and(|current| current.path == path);
    if let Some(image) = app.artwork.get(&path).cloned() {
        drop(app);
        if priority {
            apply_artwork(w, image.clone());
        }
        crate::track_model::update_path(w, &path, |row| row.art = image.clone());
        crate::discovery::update_art(w, &path, &image);
        return;
    }
    if app.artwork_pending.contains(&path)
        || app
            .artwork_failed
            .get(&path)
            .is_some_and(|failed| failed.elapsed() < Duration::from_secs(30))
    {
        return;
    }
    if priority {
        // Keep the current recommendations, but discard older selected songs
        // that have not started downloading when the listener skips rapidly.
        let recommended: HashSet<_> = app
            .home_recommendations
            .iter()
            .map(|item| item.path.clone())
            .collect();
        app.artwork_queue
            .retain(|item| item.path == path || recommended.contains(&item.path));
    }
    if let Some(index) = app.artwork_queue.iter().position(|item| item.path == path) {
        if priority {
            app.artwork_queue.remove(index);
        } else {
            return;
        }
    }
    if priority {
        app.artwork_queue.push_front(track.clone());
    } else {
        app.artwork_queue.push_back(track.clone());
    }
    drop(app);
    pump_artwork(w, a);
}

pub(super) fn pump_artwork(w: &MainWindow, state: &Rc<RefCell<WebApp>>) {
    // Match the native loader: two background covers plus one reserved slot
    // for the selected track. Browser canvas readback and Slint upload are
    // main-thread work, so a larger burst can hitch startup on modest devices.
    const MAX_IN_FLIGHT: usize = 2;
    loop {
        let track = {
            let mut app = state.borrow_mut();
            let current_waiting = app.artwork_queue.front().is_some_and(|queued| {
                app.current
                    .as_ref()
                    .is_some_and(|current| current.path == queued.path)
            });
            if app.artwork_pending.len() >= MAX_IN_FLIGHT
                && !(app.artwork_pending.len() == MAX_IN_FLIGHT && current_waiting)
            {
                return;
            }
            let Some(track) = app.artwork_queue.pop_front() else {
                return;
            };
            if app.artwork.contains_key(&track.path)
                || !app.artwork_pending.insert(track.path.clone())
            {
                continue;
            }
            track
        };
        let urls = crate::artwork::remote_urls(&track);
        let path = track.path;
        let weak = w.as_weak();
        let state = state.clone();
        spawn_local(async move {
            let result: Result<slint::Image, String> = async {
                let mut decoded = None;
                for url in &urls {
                    if let Ok(value) =
                        JsFuture::from(fetch_artwork(url, crate::artwork::MAX_BYTES as u32)).await
                    {
                        let bytes = js_sys::Uint8Array::new(&value);
                        let Ok(value) = JsFuture::from(decode_artwork(&bytes, 768)).await else {
                            continue;
                        };
                        let width = js_sys::Reflect::get(&value, &"width".into())
                            .ok()
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0) as u32;
                        let height = js_sys::Reflect::get(&value, &"height".into())
                            .ok()
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0) as u32;
                        let data = js_sys::Reflect::get(&value, &"data".into()).ok();
                        if width == 0 || height == 0 || width > 768 || height > 768 {
                            continue;
                        }
                        if let Some(data) = data {
                            let pixels = js_sys::Uint8ClampedArray::new(&data).to_vec();
                            if pixels.len() == width as usize * height as usize * 4 {
                                decoded = Some((pixels, width, height));
                                break;
                            }
                        }
                    }
                }
                let (pixels, width, height) =
                    decoded.ok_or_else(|| "Artwork request failed".to_string())?;
                let image = slint::Image::from_rgba8(slint::SharedPixelBuffer::clone_from_slice(
                    &pixels, width, height,
                ));
                Ok(image)
            }
            .await;
            let Some(w) = weak.upgrade() else {
                return;
            };
            let mut app = state.borrow_mut();
            app.artwork_pending.remove(&path);
            let is_current = app
                .current
                .as_ref()
                .is_some_and(|current| current.path == path);
            if let Ok(image) = result {
                app.artwork_failed.remove(&path);
                app.artwork.insert(path.clone(), image.clone());
                crate::track_model::update_path(&w, &path, |row| row.art = image.clone());
                crate::discovery::update_art(&w, &path, &image);
                refresh_playlist_rows(&w, &app);
                refresh_queue_view(&w, &app);
                if w.get_catalog_kind() != "" && w.get_active_view() == "explore" {
                    let cur_id = w.get_catalog_current_id().to_string();
                    let avatar_key = if cur_id.is_empty() {
                        format!("artist-avatar:{}", w.get_catalog_title())
                    } else {
                        format!("artist-avatar:{cur_id}")
                    };
                    let matches_avatar = path == avatar_key;
                    let matches_first = w.get_catalog_art().size().width == 0
                        && app.visible.first().is_some_and(|track| track.path == path);
                    if matches_avatar || matches_first {
                        w.set_catalog_art(image.clone());
                    }
                }
                if w.get_active_view() == "library"
                    && matches!(
                        app.library_view.category,
                        LibraryCategory::Albums
                            | LibraryCategory::Artists
                            | LibraryCategory::Playlists
                    )
                {
                    refresh(&w, &mut app);
                }
                if is_current {
                    apply_artwork(&w, image);
                }
            } else {
                app.artwork_failed
                    .retain(|_, failed| failed.elapsed() < Duration::from_secs(30));
                if app.artwork_failed.len() >= 256 {
                    app.artwork_failed.clear();
                }
                app.artwork_failed.insert(path, web_time::Instant::now());
                if is_current {
                    w.set_current_art(slint::Image::default());
                }
            }
            drop(app);
            pump_artwork(&w, &state);
        });
    }
}
