use super::*;
pub(super) fn scan(a: &Shared, w: &MainWindow) {
    let mut a = a.borrow_mut();
    if a.scanning {
        return;
    }
    #[cfg(target_os = "android")]
    match crate::android::ensure_audio_permission() {
        Ok(true) => {
            a.permission_wait_started = None;
            crate::android::finish_permission_request();
        }
        Ok(false) => {
            a.permission_wait_started.get_or_insert_with(Instant::now);
            w.set_status("Дозвольте доступ до музики й аудіо. Якщо доступ вимкнено — увімкніть його в налаштуваннях Android і повторіть сканування.".into());
            return;
        }
        Err(error) => {
            w.set_status(error.into());
            return;
        }
    }
    let sources: Vec<core::LibrarySource> = a
        .store
        .sources
        .iter()
        .map(|s| core::LibrarySource {
            id: s.id.clone(),
            kind: if s.kind == "file" {
                core::LibrarySourceKind::File
            } else {
                core::LibrarySourceKind::Folder
            },
            path: s.path.clone(),
        })
        .collect();
    let mut source_labels: std::collections::HashMap<String, String> = sources
        .iter()
        .map(|source| {
            let label = std::path::Path::new(&source.path)
                .file_name()
                .and_then(|name| name.to_str())
                .filter(|name| !name.is_empty())
                .unwrap_or(&source.path)
                .to_owned();
            (source.id.clone(), label)
        })
        .collect();
    #[cfg(not(target_os = "android"))]
    source_labels.insert("system-music".into(), "Музична папка".into());
    a.scan_generation = a.scan_generation.wrapping_add(1);
    let generation = a.scan_generation;
    let tx = a.tx.clone();
    let downloads = a.store.downloads.clone();
    a.scanning = true;
    w.set_status("Сканування бібліотеки…".into());
    w.set_library_scanning(true);
    let cancellation = Arc::new(std::sync::atomic::AtomicBool::new(false));
    a.scan_cancel = Some(cancellation.clone());
    a.rt.spawn_blocking(move || {
        #[cfg(not(target_os = "android"))]
        let result = core::scan_library_cancellable(sources, cancellation.clone());
        #[cfg(target_os = "android")]
        let result = match core::scan_android_library_cancellable(sources, cancellation.clone()) {
            Ok(result) => result,
            Err(error) => {
                let _ = tx.send(Event::ScanFailed(generation, error));
                return;
            }
        };
        let status = result
            .source_statuses
            .iter()
            .map(|source| {
                let locale = crate::i18n::current();
                let label = source_labels
                    .get(&source.source_id)
                    .map(String::as_str)
                    .unwrap_or("Музичне сховище");
                let label = crate::i18n::translate(locale, label);
                let state = match source.state {
                    core::SourceScanState::Ready => "доступне",
                    core::SourceScanState::Empty => "порожнє",
                    core::SourceScanState::Unavailable => "недоступне",
                };
                let state = crate::i18n::translate(locale, state);
                let count =
                    crate::i18n::translate(locale, &format!("Треків: {}", source.track_count));
                format!("{label}: {state} · {count}")
            })
            .collect::<Vec<_>>()
            .join(" · ");
        let status = if status.is_empty() {
            format!(
                "{} {}",
                crate::i18n::translate(crate::i18n::current(), "Знайдено"),
                crate::i18n::plural(
                    crate::i18n::current(),
                    result.tracks.len() as i32,
                    "композиція",
                    "композиції",
                    "композицій"
                )
            )
        } else {
            status
        };
        let tracks = result
            .tracks
            .into_iter()
            .map(|t| Track {
                path: t.path,
                title: t.title,
                artist: t.artist,
                album: t.album,
                duration_secs: t.duration_secs,
                video_id: t.video_id,
                ..Default::default()
            })
            .collect();
        let missing = downloads
            .into_iter()
            .filter(|(_, path)| !std::path::Path::new(path).is_file())
            .collect();
        let _ = tx.send(Event::Scan(generation, tracks, status, missing));
    });
}
pub(super) fn browse(a: &Shared, w: &MainWindow, query: Option<String>, radio: bool) {
    let mut a = a.borrow_mut();
    a.search_generation += 1;
    a.browse_loading = true;
    a.browse_failed = false;
    w.set_explore_loading(true);
    w.set_explore_failed(false);
    if let Some(task) = a.search_task.take() {
        task.abort();
    }
    let id = a.search_generation;
    let tx = a.tx.clone();
    w.set_status("Завантаження з YouTube Music…".into());
    let video = a.current.as_ref().and_then(|t| t.video_id.clone());
    let radio_profile =
        radio.then(|| crate::home::recommendation_profile(&a.store, a.current.as_ref()));
    if let Some(q) = &query {
        if let Some(rows) = a.search_cache.get(q) {
            let _ = tx.send(Event::Search(id, query, Ok(rows)));
            return;
        }
    }
    let cache_key = query.clone();
    let task = a.rt.spawn(async move {
        let result = if let Some(q) = query {
            core::ytm_search_songs(q, Some(40)).await.map(|songs| {
                songs
                    .into_iter()
                    .filter(|s| {
                        ["song", "video", "top"].contains(&s.kind.as_str())
                            && !s.video_id.is_empty()
                    })
                    .map(|s| Track {
                        path: format!("yt://{}", s.video_id),
                        video_id: Some(s.video_id),
                        clip_video_id: (!s.clip_video_id.is_empty()).then_some(s.clip_video_id),
                        title: s.title,
                        artist: s.artist,
                        album: s.album,
                        duration_secs: s.duration_secs as f64,
                        thumbnail_url: s.thumbnail_url,
                        catalog_metadata: None,
                    })
                    .collect()
            })
        } else {
            let result = if radio {
                core::ytm_recommendations(video, None, Some(40)).await
            } else {
                core::ytm_browse(None, Some(40)).await
            };
            result.map(|songs| {
                let mut tracks: Vec<Track> = songs
                    .into_iter()
                    .filter(|s| !s.video_id.is_empty())
                    .map(|s| Track {
                        path: format!("yt://{}", s.video_id),
                        video_id: Some(s.video_id),
                        clip_video_id: (!s.clip_video_id.is_empty()).then_some(s.clip_video_id),
                        title: s.title,
                        artist: s.artist,
                        album: s.album,
                        duration_secs: s.duration_secs as f64,
                        thumbnail_url: s.thumbnail_url,
                        catalog_metadata: None,
                    })
                    .collect();
                if let Some(profile) = radio_profile {
                    tracks.sort_by(|left, right| {
                        let score = |track: &Track| {
                            let id = track.path.as_str();
                            let artist: String = track
                                .artist
                                .chars()
                                .flat_map(char::to_lowercase)
                                .filter(|c| c.is_alphanumeric())
                                .collect();
                            let t = profile.track_weights.get(id).copied().unwrap_or(0) as f64;
                            let a =
                                profile.artist_weights.get(&artist).copied().unwrap_or(0) as f64;
                            t * 0.18 + a * 0.08 * f64::from(profile.weights.artist_affinity)
                        };
                        score(right).total_cmp(&score(left))
                    });
                }
                tracks
            })
        };
        let _ = tx.send(Event::Search(id, cache_key, result));
    });
    a.search_task = Some(task);
}

pub(super) async fn fetch_home_recommendations(
    profile: crate::home::RecommendationProfile,
) -> Result<(Vec<Track>, bool), String> {
    let blueberry = tokio::spawn(crate::home::blueberry_candidates());
    let resolved = join_all(profile.seeds.iter().cloned().map(|track| async move {
        let video_id = if let Some(id) = crate::services::track_video_id(&track) {
            Some(id.to_string())
        } else if let Some(query) = crate::home::recommendation_query(&track) {
            core::ytm_match_candidates(query, Some(24))
                .await
                .ok()
                .and_then(|songs| {
                    let candidates = songs
                        .into_iter()
                        .map(|song| Track {
                            path: format!("yt://{}", song.video_id),
                            video_id: Some(song.video_id),
                            title: song.title,
                            artist: song.artist,
                            duration_secs: song.duration_secs as f64,
                            ..Default::default()
                        })
                        .collect();
                    crate::home::select_public_seed(&track, candidates)
                })
        } else {
            None
        };
        video_id
    }))
    .await;
    let mut seen_seeds = std::collections::HashSet::new();
    let seed_ids: Vec<_> = resolved
        .into_iter()
        .flatten()
        .filter(|id| seen_seeds.insert(id.clone()))
        .collect();

    let mut batches = join_all(seed_ids.iter().cloned().map(|seed_id| async move {
        core::ytm_recommendations(Some(seed_id.clone()), None, Some(32))
            .await
            .ok()
            .map(|songs| {
                songs
                    .into_iter()
                    .filter(|song| !song.video_id.is_empty() && song.video_id != seed_id)
                    .map(|song| Track {
                        path: format!("yt://{}", song.video_id),
                        title: song.title,
                        artist: song.artist,
                        album: song.album,
                        duration_secs: song.duration_secs as f64,
                        video_id: Some(song.video_id),
                        clip_video_id: (!song.clip_video_id.is_empty())
                            .then_some(song.clip_video_id),
                        thumbnail_url: song.thumbnail_url,
                        catalog_metadata: None,
                    })
                    .collect::<Vec<_>>()
            })
    }))
    .await
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();

    if let Ok(candidates) = blueberry.await {
        if !candidates.is_empty() {
            batches.insert(0, candidates);
        }
    }

    let mut recommendations = crate::home::rank_recommendations(batches, &profile, 12);
    let personalized = !profile.seeds.is_empty() && !recommendations.is_empty();
    if recommendations.is_empty() {
        let songs = core::ytm_recommendations(None, None, Some(40)).await?;
        let general = songs
            .into_iter()
            .filter(|song| !song.video_id.is_empty())
            .map(|song| Track {
                path: format!("yt://{}", song.video_id),
                title: song.title,
                artist: song.artist,
                album: song.album,
                duration_secs: song.duration_secs as f64,
                video_id: Some(song.video_id),
                clip_video_id: (!song.clip_video_id.is_empty()).then_some(song.clip_video_id),
                thumbnail_url: song.thumbnail_url,
                catalog_metadata: None,
            })
            .collect();
        recommendations = crate::home::rank_recommendations(vec![general], &profile, 12);
    }
    Ok((recommendations, personalized))
}

pub(super) fn load_home_recommendations(a: &Shared, w: &MainWindow) {
    let mut a = a.borrow_mut();
    if a.snapshot {
        a.home_recommendation_loaded = true;
        return;
    }
    if a.home_recommendation_loading {
        return;
    }
    a.home_recommendation_generation = a.home_recommendation_generation.wrapping_add(1);
    let generation = a.home_recommendation_generation;
    let profile = crate::home::recommendation_profile(&a.store, a.current.as_ref());
    let tx = a.tx.clone();
    w.set_home_recommendation_loading(true);
    w.set_home_recommendation_failed(false);
    a.home_recommendation_loading = true;
    a.home_recommendation_task = Some(a.rt.spawn(async move {
        let result = fetch_home_recommendations(profile).await;
        let _ = tx.send(Event::HomeRecommendations(generation, result));
    }));
}

pub(super) fn show_saved_recommendations(w: &MainWindow, a: &mut App) {
    a.home_recommendations = a.store.recommendations.tracks.clone();
    w.set_home_recommendation_personalized(a.store.recommendations.personalized);
    let mut local_paths = a.local_paths.clone();
    local_paths.extend(a.store.downloads.values().map(|p| normalize_path(p)));
    crate::track_model::set_home_recommendations(
        w,
        a.home_recommendations
            .iter()
            .map(|t| row(a, t, &local_paths))
            .collect(),
    );
    for track in a.home_recommendations.clone() {
        load_art(a, &track);
    }
}

pub(super) fn load_art(a: &mut App, track: &Track) {
    queue_art(a, track, false);
}

pub(super) fn queue_art(a: &mut App, track: &Track, priority: bool) {
    let keys = art_keys(a, track);
    if let Some(art) = keys.iter().find_map(|key| a.art.get(key).cloned()) {
        let mut added_alias = false;
        for key in keys {
            if let std::collections::hash_map::Entry::Vacant(entry) = a.art.entry(key) {
                entry.insert(art.clone());
                added_alias = true;
            }
        }
        if added_alias {
            let _ = a.tx.send(Event::ArtCached(track.path.clone()));
        }
        return;
    }
    // Different paths can share an identity while only one is in flight.
    // Keep each path queued so its mounted row receives the resolved cover.
    if a.art_pending.contains(&track.path)
        || a.art_failed
            .get(&track.path)
            .is_some_and(|failed| failed.elapsed() < ART_FAILURE_COOLDOWN)
    {
        return;
    }
    for key in &keys {
        a.art_failed.remove(key);
    }
    if a.art_attempts
        .get(&track.path)
        .is_some_and(|attempts| *attempts >= MAX_ART_ATTEMPTS)
    {
        a.art_attempts.remove(&track.path);
    }
    a.art_queue.push(track, priority);
    pump_art(a);
}

// Load several visible covers together and keep one extra slot for playback.
pub(super) const MAX_ART_IN_FLIGHT: usize = 4;
pub(super) const MAX_ART_ATTEMPTS: u8 = 2;
pub(super) const ART_FAILURE_COOLDOWN: Duration = Duration::from_secs(5);
pub(super) const ART_RETRY_DELAY: Duration = Duration::from_millis(650);
pub(super) const ART_METADATA_LOOKUP_TIMEOUT: Duration = Duration::from_secs(8);
pub(super) const ART_NO_MATCH: &str = "No matching artwork";

pub(super) async fn fetch_decoded_cover(url: &str) -> Option<image::RgbaImage> {
    let bytes = crate::media_library::fetch_cover(url).await.ok()?;
    tokio::task::spawn_blocking(move || crate::artwork::decode(&bytes))
        .await
        .ok()?
        .ok()
}

/// A `maxresdefault`/`sddefault` URL for a video without real thumbnails
/// at that size can answer with a tiny placeholder image instead of a
/// 404; serving that as the cover looks broken, so fall through to the
/// next URL whenever a high-res candidate decodes suspiciously small.
pub(super) fn is_placeholder_cover(url: &str, img: &image::RgbaImage) -> bool {
    (url.contains("maxresdefault") || url.contains("sddefault"))
        && img.width().max(img.height()) <= 200
}

pub(super) fn can_start_art(pending: usize, current_waiting: bool) -> bool {
    pending < MAX_ART_IN_FLIGHT || (pending == MAX_ART_IN_FLIGHT && current_waiting)
}

pub(super) fn pump_art(a: &mut App) {
    loop {
        // Keep one extra slot for the selected track when background artwork
        // is slow; never start more than MAX_ART_IN_FLIGHT + 1 requests in total.
        let current_waiting = a.art_queue.entries.front().is_some_and(|queued| {
            a.current
                .as_ref()
                .is_some_and(|current| current.path == queued.path)
        });
        if !can_start_art(a.art_pending.len(), current_waiting) {
            break;
        }
        let Some(track) = a.art_queue.pop() else {
            break;
        };
        let keys = art_keys(a, &track);
        if let Some(art) = keys.iter().find_map(|key| a.art.get(key).cloned()) {
            for key in keys {
                a.art.entry(key).or_insert_with(|| art.clone());
            }
            // A queued alias can become available while another track loads.
            // Its already-mounted row must be notified as well.
            let _ = a.tx.send(Event::ArtCached(track.path.clone()));
            continue;
        }
        if !a.art_pending.insert(track.path.clone()) {
            continue;
        }
        let attempts = a
            .art_attempts
            .get(&track.path)
            .copied()
            .unwrap_or(0)
            .saturating_add(1);
        a.art_attempts.insert(track.path.clone(), attempts);
        let local = local_file(a, &track);
        let cache_key = a.store.identity_key(&track);
        let tx = a.tx.clone();
        a.rt.spawn(async move {
            let key = track.path.clone();
            let result = async {
                let lookup_keys = keys.clone();
                let local_path = local.clone();
                if let Some((img, from_cache)) = tokio::task::spawn_blocking(move || {
                    if let Some(img) = crate::artwork::cached_for_keys(&lookup_keys) {
                        return Some((img, true));
                    }
                    local_path
                        .as_deref()
                        .and_then(crate::artwork::local_decoded)
                        .map(|img| (img, false))
                })
                .await
                .map_err(|e| e.to_string())?
                {
                    return Ok((img, !from_cache));
                }
                let direct_urls = crate::artwork::remote_urls(&track);
                for url in &direct_urls {
                    if let Some(img) = fetch_decoded_cover(&url).await {
                        if !is_placeholder_cover(url, &img) {
                            return Ok((img, true));
                        }
                    }
                }

                // Local files often have neither embedded album art nor a
                // YouTube id. Resolve those in the background from YTM using
                // exact title/artist matching; the bounded outer timeout keeps
                // a slow metadata service from holding the cover queue open.
                if local.is_some() && crate::services::track_video_id(&track).is_none() {
                    let candidate = tokio::time::timeout(
                        ART_METADATA_LOOKUP_TIMEOUT,
                        core::ytm_cover_candidate(&track.title, &track.artist, track.duration_secs),
                    )
                    .await
                    .map_err(|_| "Artwork metadata lookup timed out".to_string())??;
                    if let Some(song) = candidate {
                        let mut matched = track.clone();
                        matched.video_id = Some(song.video_id);
                        matched.thumbnail_url = song.thumbnail_url;
                        for url in crate::artwork::remote_urls(&matched) {
                            if let Some(img) = fetch_decoded_cover(&url).await {
                                if !is_placeholder_cover(&url, &img) {
                                    return Ok((img, true));
                                }
                            }
                        }
                        return Err("Artwork image could not be loaded".to_string());
                    }
                }
                if direct_urls.is_empty() {
                    Err(ART_NO_MATCH.to_string())
                } else {
                    Err("Artwork image could not be loaded".to_string())
                }
            }
            .await;
            match result {
                Ok((img, should_cache)) => {
                    // Paint immediately; compression and disk I/O run afterwards.
                    let cached = should_cache.then(|| img.clone());
                    let _ = tx.send(Event::Art(key.clone(), Ok(img)));
                    if let Some(img) = cached {
                        let _ = tokio::task::spawn_blocking(move || {
                            crate::artwork::store_cached_image(&cache_key, &img);
                            if cache_key != key {
                                crate::artwork::store_cached_image(&key, &img);
                            }
                        })
                        .await;
                    }
                }
                Err(error) => {
                    let _ = tx.send(Event::Art(key, Err(error)));
                }
            }
        });
    }
}
