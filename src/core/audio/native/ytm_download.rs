use super::*;
async fn read_bounded_body(mut res: reqwest::Response, max_bytes: u64) -> Result<Vec<u8>, String> {
    if res.content_length().is_some_and(|len| len > max_bytes) {
        return Err("audio download exceeds size limit".into());
    }
    let mut out = Vec::with_capacity(res.content_length().unwrap_or(0).min(max_bytes) as usize);
    while let Some(chunk) = res.chunk().await.map_err(|e| e.without_url().to_string())? {
        if (out.len() as u64).saturating_add(chunk.len() as u64) > max_bytes {
            return Err("audio download exceeds size limit".into());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

#[cfg(test)]
pub(super) async fn download_audio_bytes(
    client: &reqwest::Client,
    url: &str,
) -> Result<Vec<u8>, String> {
    download_audio_bytes_with_progress(client, url, None).await
}

pub(super) async fn download_audio_bytes_with_progress(
    client: &reqwest::Client,
    url: &str,
    progress: Option<AudioProgress>,
) -> Result<Vec<u8>, String> {
    let end0 = AUDIO_CHUNK_BYTES - 1;
    let res = client
        .get(url)
        .header("User-Agent", audio_user_agent(url))
        .header("Origin", audio_origin(url))
        .header("Referer", format!("{}/", audio_origin(url)))
        .header("Range", format!("bytes=0-{end0}"))
        .send()
        .await
        .map_err(|e| e.without_url().to_string())?;
    let status = res.status();
    if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
        eprintln!("[ytm-dl] range-not-satisfiable on first chunk");
        return Err("audio HTTP 416".to_string());
    }
    if status != reqwest::StatusCode::PARTIAL_CONTENT {
        if status.is_success() {
            // Server ignored Range: treat the body as the whole file.
            let total = res.content_length();
            if total.is_some_and(|size| size == 0 || size > MAX_AUDIO_BYTES) {
                return Err("audio download exceeds size limit".into());
            }
            let mut response = res;
            let mut body = Vec::with_capacity(total.unwrap_or(0).min(MAX_AUDIO_BYTES) as usize);
            while let Some(chunk) = response
                .chunk()
                .await
                .map_err(|e| e.without_url().to_string())?
            {
                if (body.len() as u64).saturating_add(chunk.len() as u64) > MAX_AUDIO_BYTES {
                    return Err("audio download exceeds size limit".into());
                }
                body.extend_from_slice(&chunk);
                report_audio_progress(&progress, body.len() as u64, total);
            }
            if body.is_empty() {
                return Err("audio download too small".to_string());
            }
            eprintln!("[ytm-dl] bytes={} chunks=1 (full body)", body.len());
            return Ok(body);
        }
        eprintln!("[ytm-dl] audio HTTP {status} (first chunk)");
        return Err(format!("audio HTTP {status}"));
    }
    let total = res
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|value| value.to_str().ok())
        .and_then(parse_content_range_total);
    if total.is_some_and(|size| size == 0 || size > MAX_AUDIO_BYTES) {
        return Err("audio download exceeds size limit".into());
    }
    let first = match total {
        Some(total) => audio_chunk(res, 0, end0.min(total - 1), total).await?,
        None => read_bounded_body(res, MAX_AUDIO_BYTES).await?,
    };
    if first.is_empty() {
        return Err("audio download too small".to_string());
    }
    report_audio_progress(&progress, first.len() as u64, total);
    let done = |len: u64| {
        total
            .map(|size| len == size)
            .unwrap_or(first.len() < AUDIO_CHUNK_BYTES as usize)
    };
    if done(first.len() as u64) {
        report_audio_progress(&progress, first.len() as u64, total);
        eprintln!("[ytm-dl] bytes={} chunks=1", first.len());
        return Ok(first);
    }
    let Some(total) = total else {
        // No total to plan parallel ranges against: drain sequentially.
        return download_audio_bytes_sequential(client, url, first, progress).await;
    };
    let mut ranges = Vec::new();
    let mut start = first.len() as u64;
    while start < total {
        let end = (start + AUDIO_CHUNK_BYTES - 1).min(total - 1);
        ranges.push((start, end));
        start = end + 1;
    }
    if ranges.len() + 1 > AUDIO_MAX_CHUNKS {
        return Err(format!(
            "audio download took too many chunks ({} bytes so far)",
            first.len()
        ));
    }
    let mut out = vec![0; total as usize];
    let first_len = first.len();
    out[..first_len].copy_from_slice(&first);
    drop(first);
    let mut received_bytes = first_len as u64;
    let mut received = vec![false; ranges.len()];
    // Refill a free slot immediately; one slow chunk must not stall every
    // request in the next wave. Dropping the set aborts outstanding requests.
    let mut handles: tokio::task::JoinSet<Result<(u64, Vec<u8>), String>> =
        tokio::task::JoinSet::new();
    for &(range_start, range_end) in &ranges {
        if handles.len() >= AUDIO_DL_CONCURRENCY {
            if let Some(part) = handles.join_next().await {
                let (start, bytes) =
                    part.map_err(|e| format!("audio download task failed: {e}"))??;
                received_bytes += bytes.len() as u64;
                store_audio_chunk(&mut out, &ranges, &mut received, start, &bytes)?;
                report_audio_progress(&progress, received_bytes, Some(total));
            }
        }
        let client = client.clone();
        let url = url.to_string();
        handles.spawn(async move {
            let res = client
                .get(&url)
                .header("User-Agent", audio_user_agent(&url))
                .header("Origin", audio_origin(&url))
                .header("Referer", format!("{}/", audio_origin(&url)))
                .header("Range", format!("bytes={range_start}-{range_end}"))
                .send()
                .await
                .map_err(|e| e.without_url().to_string())?;
            if res.status() != reqwest::StatusCode::PARTIAL_CONTENT {
                return Err::<(u64, Vec<u8>), String>(format!(
                    "audio HTTP {} (bytes {range_start}-{range_end})",
                    res.status()
                ));
            }
            let chunk = audio_chunk(res, range_start, range_end, total).await?;
            Ok((range_start, chunk))
        });
    }
    while let Some(part) = handles.join_next().await {
        let (start, bytes) = part.map_err(|e| format!("audio download task failed: {e}"))??;
        received_bytes += bytes.len() as u64;
        store_audio_chunk(&mut out, &ranges, &mut received, start, &bytes)?;
        report_audio_progress(&progress, received_bytes, Some(total));
    }
    if received.iter().any(|complete| !complete) {
        return Err("audio incomplete download".to_string());
    }
    eprintln!("[ytm-dl] bytes={} chunks={}", out.len(), 1 + ranges.len());
    Ok(out)
}

/// Sequential drain used only when the first reply hides the total size, so no
/// parallel plan can be made. Bounded by `AUDIO_MAX_CHUNKS` like before.
pub(super) async fn download_audio_bytes_sequential(
    client: &reqwest::Client,
    url: &str,
    first: Vec<u8>,
    progress: Option<AudioProgress>,
) -> Result<Vec<u8>, String> {
    let mut out = first;
    report_audio_progress(&progress, out.len() as u64, None);
    let mut requests = 1usize;
    loop {
        requests += 1;
        if requests > AUDIO_MAX_CHUNKS {
            return Err(format!(
                "audio download took too many chunks ({} bytes so far)",
                out.len()
            ));
        }
        let start = out.len() as u64;
        let end = start.saturating_add(AUDIO_CHUNK_BYTES - 1);
        let res = client
            .get(url)
            .header("User-Agent", audio_user_agent(url))
            .header("Origin", audio_origin(url))
            .header("Referer", format!("{}/", audio_origin(url)))
            .header("Range", format!("bytes={start}-{end}"))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        match res.status() {
            s if s == reqwest::StatusCode::PARTIAL_CONTENT => {
                let remaining = MAX_AUDIO_BYTES.saturating_sub(out.len() as u64);
                let chunk = read_bounded_body(res, remaining).await?;
                if chunk.is_empty() || chunk.len() < AUDIO_CHUNK_BYTES as usize {
                    out.extend_from_slice(&chunk);
                    report_audio_progress(&progress, out.len() as u64, None);
                    break;
                }
                out.extend_from_slice(&chunk);
                report_audio_progress(&progress, out.len() as u64, None);
            }
            s if s == reqwest::StatusCode::RANGE_NOT_SATISFIABLE => break,
            s if s.is_success() => {
                let remaining = MAX_AUDIO_BYTES.saturating_sub(out.len() as u64);
                let body = read_bounded_body(res, remaining).await?;
                out.extend_from_slice(&body);
                report_audio_progress(&progress, out.len() as u64, None);
                break;
            }
            s => {
                eprintln!(
                    "[ytm-dl] audio HTTP {s} (chunk {requests}, {} bytes so far)",
                    out.len()
                );
                return Err(format!("audio HTTP {s}"));
            }
        }
    }
    if out.is_empty() {
        return Err("audio download too small".to_string());
    }
    eprintln!(
        "[ytm-dl] bytes={} chunks={requests} (sequential)",
        out.len()
    );
    Ok(out)
}

pub(super) fn should_refresh_audio_url(error: &str) -> bool {
    // 403 = expired/rejected signature; 416 = preview-limited URL whose
    // advertised length lies (ranges past the preview are unsatisfiable);
    // 401 = auth-gated fresh response. All three are worth one re-resolve.
    error.contains("HTTP 403")
        || error.contains("HTTP 401")
        || error.contains("HTTP 416")
        || error.contains("range-not-satisfiable")
        || error.contains("invalid Content-Range")
}

/// Cheap container sanity check on the downloaded bytes: an HTML error page
/// or a truncated preview must never be published as a playable cache file
/// (it would decode-fail on every later play until evicted).
pub(super) fn audio_magic_ok(bytes: &[u8], mime: &str) -> bool {
    if mime.contains("audio/mp4") || mime.contains("mp4") {
        // ISO-BMFF: 4-byte box size, then "ftyp" brand.
        bytes.len() >= 8 && &bytes[4..8] == b"ftyp"
    } else if mime.contains("audio/webm") {
        // EBML magic.
        bytes.len() >= 4
            && bytes[0] == 0x1A
            && bytes[1] == 0x45
            && bytes[2] == 0xDF
            && bytes[3] == 0xA3
    } else if mime.contains("audio/mpeg") {
        bytes.len() >= 3
            && (&bytes[..3] == b"ID3" || (bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0))
    } else {
        // Ogg containers (opus etc.) open with the capture pattern.
        bytes.len() >= 4 && &bytes[..4] == b"OggS"
    }
}

/// Mobile-client plain URLs are preview-limited to the first MiB: a 403
/// at a range starting at/after 1 MiB means every remaining candidate
/// will fail the same way, so the walk bails straight to the SABR
/// fallback instead of burning minutes on doomed downloads. Once seen,
/// the cap is remembered for the rest of the process.
static PREVIEW_CAPPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Native extractions currently running (including ones whose prefix is
/// already playing while the rest downloads in the background). The
/// marker is cleared by the background engine itself when it finishes,
/// not when the prefix is handed out — otherwise a duplicate resolve
/// would start a second extraction of the same track.
static NATIVE_INFLIGHT: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// One shared HTTP client for stream resolution/downloads: keeps the
/// connection pool (and TLS sessions) alive across tracks instead of
/// re-handshaking with YouTube on every resolve.
pub fn ytm_http_client() -> reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(Duration::from_secs(60))
                .build()
                .unwrap_or_default()
        })
        .clone()
}

fn native_inflight_begin(id: &str) -> Result<bool, String> {
    let mut set = NATIVE_INFLIGHT.lock().map_err(|e| e.to_string())?;
    if set.iter().any(|x| x == id) {
        Ok(true)
    } else {
        set.push(id.to_string());
        Ok(false)
    }
}

fn native_inflight_end(id: &str) {
    if let Ok(mut set) = NATIVE_INFLIGHT.lock() {
        set.retain(|x| x != id);
    }
}

fn native_inflight_contains(id: &str) -> bool {
    NATIVE_INFLIGHT
        .lock()
        .map(|set| set.iter().any(|x| x == id))
        .unwrap_or(false)
}

pub(super) fn is_preview_capped_error(error: &str) -> bool {
    if !error.contains("HTTP 403") {
        return false;
    }
    let Some(at) = error.find("(bytes ") else {
        return false;
    };
    let rest = &error[at + "(bytes ".len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().is_ok_and(|start| start >= 1_048_576)
}

/// Try candidates in order until one actually downloads *and* looks like
/// its advertised container. A refreshable failure (403/401/416) triggers
/// one full re-resolve and a second walk over fresh URLs not seen before.
pub(super) async fn download_audio_from_candidates(
    client: &reqwest::Client,
    video_id: &str,
    initial: &[YtmAudio],
    progress: Option<AudioProgress>,
) -> Result<(Vec<u8>, YtmAudio), String> {
    let mut seen_urls: HashSet<String> = HashSet::new();
    let mut candidates: Vec<YtmAudio> = initial.to_vec();
    let mut last_error = "audio download retry exhausted".to_string();
    for round in 0..2 {
        for audio in &candidates {
            if !seen_urls.insert(audio.url.clone()) {
                continue;
            }
            match download_audio_bytes_with_progress(client, &audio.url, progress.clone()).await {
                Ok(bytes) if audio_magic_ok(&bytes, &audio.mime) => {
                    return Ok((bytes, audio.clone()));
                }
                Ok(bytes) => {
                    eprintln!(
                        "[ytm-dl] candidate via {} failed container check ({} bytes)",
                        audio.mime,
                        bytes.len()
                    );
                    last_error = "audio container mismatch".to_string();
                }
                Err(error) => {
                    eprintln!("[ytm-dl] candidate failed: {error}");
                    if is_preview_capped_error(&error) {
                        PREVIEW_CAPPED.store(true, std::sync::atomic::Ordering::Relaxed);
                        return Err(error);
                    }
                    last_error = error;
                }
            }
        }
        if round == 0 {
            // Fresh signatures (+ fresh visitor/key) for the second walk —
            // only when the failure is one a re-resolve can actually cure
            // (signature/preview/auth), not e.g. a plain network timeout.
            if !should_refresh_audio_url(&last_error) && last_error != "audio container mismatch" {
                break;
            }
            match ytm_audio_candidates(client, video_id).await {
                Ok(fresh) if !fresh.is_empty() => {
                    candidates = fresh;
                    continue;
                }
                Ok(_) => break,
                Err(error) => {
                    eprintln!("[ytm-dl] re-resolve failed: {error}");
                    break;
                }
            }
        }
    }
    Err(last_error)
}

// A sidecar is written only after a complete download (or an old cache file
// matches the provider's advertised size). It contains no expiring media URL.
#[derive(Serialize, Deserialize)]
pub(super) struct AudioCacheIndex {
    pub(super) video_id: String,
    pub(super) format: String,
    pub(super) byte_len: u64,
    pub(super) duration_secs: u64,
    pub(super) title: String,
    pub(super) artist: String,
}

pub(super) fn cached_audio_from_index(dir: &Path, id: &str) -> Option<YtmCachedTrack> {
    let index_path = dir.join(format!("{id}.meta.json"));
    if std::fs::metadata(&index_path).ok()?.len() > 64 * 1024 {
        return None;
    }
    let index: AudioCacheIndex = serde_json::from_slice(&std::fs::read(index_path).ok()?).ok()?;
    if index.video_id != id
        || !matches!(index.format.as_str(), "m4a" | "mp3" | "webm" | "ogg")
        || !(1024..=MAX_AUDIO_BYTES).contains(&index.byte_len)
    {
        return None;
    }
    let path = dir.join(format!("{id}.{}", index.format));
    let metadata = std::fs::metadata(&path).ok()?;
    if !metadata.is_file() || metadata.len() != index.byte_len {
        return None;
    }
    Some(YtmCachedTrack {
        path: path.to_string_lossy().to_string(),
        duration_secs: index.duration_secs,
        format: index.format,
        title: index.title,
        artist: index.artist,
        stream_path: None,
        upgrade_rx: UpgradeRx(None),
    })
}

pub(super) fn write_audio_cache_index(dir: &Path, id: &str, track: &YtmCachedTrack, byte_len: u64) {
    let index = AudioCacheIndex {
        video_id: id.to_string(),
        format: track.format.clone(),
        byte_len,
        duration_secs: track.duration_secs,
        title: track.title.clone(),
        artist: track.artist.clone(),
    };
    if let Ok(bytes) = serde_json::to_vec(&index) {
        // A missing or partially written index is just a cache miss; media is
        // always published independently by the complete-file rename below.
        let _ = std::fs::write(dir.join(format!("{id}.meta.json")), bytes);
    }
}

pub(super) fn publish_cached_audio(path: &Path, bytes: &[u8]) -> Result<(), String> {
    static CACHE_WRITE_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let serial = CACHE_WRITE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let temporary = path.with_extension(format!("{}.{}.part", std::process::id(), serial));
    let result = std::fs::write(&temporary, bytes).and_then(|_| std::fs::rename(&temporary, path));
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temporary);
        return Err(error.to_string());
    }
    Ok(())
}

/// Publish extracted Ogg bytes into the audio cache and index them.
fn publish_ogg_track(
    dir: &Path,
    id: &str,
    ogg_bytes: &[u8],
    duration_secs: u64,
    title: String,
    artist: String,
) -> Result<YtmCachedTrack, String> {
    let path = dir.join(format!("{id}.ogg"));
    publish_cached_audio(&path, ogg_bytes)?;
    let track = YtmCachedTrack {
        path: path.to_string_lossy().to_string(),
        duration_secs,
        format: "ogg".to_string(),
        title,
        artist,
        stream_path: None,
        upgrade_rx: UpgradeRx(None),
    };
    write_audio_cache_index(dir, id, &track, ogg_bytes.len() as u64);
    Ok(track)
}

/// First attempt: the native SABR engine in yt-rust (no browser).
/// Streams progressively like Metrolist: as soon as the engine has the
/// first 256 KiB assembled, a remuxed prefix file is handed back so
/// playback can start immediately; the full extraction keeps running
/// in the background and publishes the cache file on completion (the
/// player swaps to it seamlessly via `upgrade_rx`). One internal retry
/// on an entitlement stub (fresh session) before giving up.
async fn native_sabr_attempt(
    dir: &Path,
    id: &str,
    duration_hint: u64,
    title: String,
    artist: String,
) -> Result<Option<YtmCachedTrack>, String> {
    // In-flight dedup: concurrent resolves for the same track (double
    // click, workers retry) must not extract twice — the second caller
    // waits for the cache entry the first one publishes. The marker is
    // cleared by the background engine when it finishes; when only the
    // prefix has been handed out, it must stay set (see inner).
    let already = native_inflight_begin(id)?;
    if already {
        // Another caller is already extracting this track (playing it,
        // or a background prefetch). Hand out its prefix the moment it
        // exists instead of blocking on the complete file, and report
        // the finished cache path through a fresh upgrade channel.
        let stream_path = dir.join(format!("{id}.stream.ogg"));
        for _ in 0..1800 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if let Some(track) = cached_audio_from_index(dir, id) {
                return Ok(Some(track));
            }
            let prefix_ready = std::fs::metadata(&stream_path)
                .map(|meta| meta.len() > 1024)
                .unwrap_or(false);
            if prefix_ready {
                let (done_tx, done_rx) = tokio::sync::oneshot::channel::<String>();
                let dir_w = dir.to_path_buf();
                let id_w = id.to_string();
                tokio::spawn(async move {
                    for _ in 0..720 {
                        tokio::time::sleep(Duration::from_millis(250)).await;
                        if let Some(track) = cached_audio_from_index(&dir_w, &id_w) {
                            let _ = done_tx.send(track.path);
                            return;
                        }
                        if !native_inflight_contains(&id_w) {
                            return;
                        }
                    }
                });
                return Ok(Some(YtmCachedTrack {
                    path: stream_path.to_string_lossy().to_string(),
                    duration_secs: duration_hint,
                    format: "ogg".to_string(),
                    title,
                    artist,
                    stream_path: Some(stream_path.to_string_lossy().to_string()),
                    upgrade_rx: UpgradeRx(Some(done_rx)),
                }));
            }
            if !native_inflight_contains(id) {
                break;
            }
        }
        if let Some(track) = cached_audio_from_index(dir, id) {
            return Ok(Some(track));
        }
        return Err("extraction already in progress".to_string());
    }
    let result = native_sabr_attempt_inner(dir, id, duration_hint, title, artist).await;
    let streaming = matches!(&result, Ok(Some(track)) if track.upgrade_rx.0.is_some());
    if !streaming {
        native_inflight_end(id);
    }
    result
}

async fn native_sabr_attempt_inner(
    dir: &Path,
    id: &str,
    duration_hint: u64,
    title: String,
    artist: String,
) -> Result<Option<YtmCachedTrack>, String> {
    let client = ytm_http_client();
    let cookie = playback_session_cookie().map(|(c, _)| c);
    eprintln!(
        "[ytm-play] SABR auth={}",
        if cookie.is_some() { "session" } else { "guest" }
    );
    let stream_path = dir.join(format!("{id}.stream.ogg"));
    let (prefix_tx, prefix_rx) = tokio::sync::oneshot::channel::<String>();
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<String>();
    let dir_c = dir.to_path_buf();
    let id_c = id.to_string();
    let title_c = title.clone();
    let artist_c = artist.clone();
    let stream_path_c = stream_path.clone();
    let mut engine = tokio::spawn(async move {
        let mut prefix_tx = Some(prefix_tx);
        let mut sent = false;
        let mut cb = |prefix: &[u8]| {
            if sent {
                return;
            }
            if let Ok(ogg) = remux_webm_to_ogg(prefix) {
                // Publish atomically: a reader must never see a partial
                // prefix file while it is still being written.
                let tmp_path =
                    stream_path_c.with_extension(format!("stream.ogg.part-{}", std::process::id()));
                let published = std::fs::write(&tmp_path, &ogg)
                    .and_then(|()| std::fs::rename(&tmp_path, &stream_path_c))
                    .is_ok();
                if published {
                    sent = true;
                    if let Some(tx) = prefix_tx.take() {
                        let _ = tx.send(stream_path_c.to_string_lossy().to_string());
                    }
                }
            }
        };
        let mut attempt = 0;
        let result = loop {
            attempt += 1;
            if attempt == 1 && fast_tube_ready() {
                let ft_id = id_c.clone();
                let ft_cookie = cookie.clone();
                let ft_res = tokio::task::block_in_place(|| {
                    fast_tube_extract_audio(&ft_id, ft_cookie.as_deref(), &mut cb)
                });
                if let Some(Ok(ft)) = ft_res {
                    break Ok(yt_rust::sabr::ExtractedWebm {
                        webm: ft.webm,
                        duration_secs: ft.duration_secs,
                        title: String::new(),
                        artist: String::new(),
                        itag: 0,
                        width: 0,
                        height: 0,
                    });
                } else if let Some(Err(ft_err)) = ft_res {
                    eprintln!("[ytm-play] fast-tube fell back to yt-rust ({ft_err})");
                }
            }
            match yt_rust::sabr::extract_audio_webm_progress(
                &client,
                &id_c,
                cookie.as_deref(),
                &mut cb,
            )
            .await
            {
                Ok(w) => break Ok(w),
                Err(e) => {
                    let msg = e.to_string();
                    if attempt == 1 && msg.contains("stubbed") {
                        eprintln!(
                            "[ytm-play] native SABR stubbed once; retrying with fresh session"
                        );
                        continue;
                    }
                    break Err(msg);
                }
            }
        };
        let outcome = match result {
            Ok(w) => {
                let webm = w.webm;
                let ogg = tokio::task::spawn_blocking(move || remux_webm_to_ogg(&webm)).await;
                match ogg {
                    Ok(Ok(ogg)) if ogg.len() >= 1024 && ogg.starts_with(b"OggS") => {
                        let dur = if w.duration_secs > 0 {
                            w.duration_secs
                        } else {
                            duration_hint
                        };
                        match publish_ogg_track(&dir_c, &id_c, &ogg, dur, title_c, artist_c) {
                            Ok(track) => {
                                let _ = done_tx.send(track.path.clone());
                                Ok(track)
                            }
                            Err(e) => Err(e),
                        }
                    }
                    Ok(Ok(_)) => Err("native SABR remux failed".to_string()),
                    Ok(Err(e)) => Err(e),
                    Err(e) => Err(e.to_string()),
                }
            }
            Err(e) => Err(e),
        };
        // The in-flight marker lives until the engine is completely
        // done (prefix hand-out included), so duplicate resolves wait
        // for the published cache instead of extracting a second time.
        native_inflight_end(&id_c);
        outcome
    });
    // Cancels the extraction when the caller drops this future before a
    // result (e.g. it lost a race to the plain download path), clearing
    // the in-flight marker so a later resolve can start fresh instead of
    // waiting on a dead entry. Disarmed once we hand back a prefix or full
    // result: the background engine keeps running to warm the full cache.
    struct AbortGuard {
        abort: tokio::task::AbortHandle,
        id: String,
        armed: bool,
    }
    impl Drop for AbortGuard {
        fn drop(&mut self) {
            if self.armed {
                self.abort.abort();
                native_inflight_end(&self.id);
            }
        }
    }
    let mut guard = AbortGuard {
        abort: engine.abort_handle(),
        id: id.to_string(),
        armed: true,
    };
    let result = tokio::select! {
        biased;
        res = &mut engine => {
            match res {
                Ok(Ok(track)) => Ok(Some(track)),
                Ok(Err(e)) => Err(e),
                Err(e) => Err(e.to_string()),
            }
        }
        prefix = prefix_rx => {
            match prefix {
                Ok(path) => Ok(Some(YtmCachedTrack {
                    path: path.clone(),
                    duration_secs: duration_hint,
                    format: "ogg".to_string(),
                    title,
                    artist,
                    stream_path: Some(path),
                    upgrade_rx: UpgradeRx(Some(done_rx)),
                })),
                Err(_) => match engine.await {
                    Ok(Ok(track)) => Ok(Some(track)),
                    Ok(Err(e)) => Err(e),
                    Err(e) => Err(e.to_string()),
                },
            }
        }
    };
    guard.armed = false;
    result
}

/// Last-resort playback path: every Innertube client was bot-walled, so
/// extract the track through the native SABR engine (yt-rust) instead.
async fn browser_fallback_track(
    dir: &Path,
    id: &str,
    duration_hint: u64,
    title: String,
    artist: String,
) -> Result<Option<YtmCachedTrack>, String> {
    native_sabr_attempt(dir, id, duration_hint, title, artist).await
}

pub async fn ytm_cache_stream(video_id: String) -> Result<Option<YtmCachedTrack>, String> {
    ytm_cache_stream_with_progress(video_id, None).await
}

/// Background warming for tracks the listener is about to hear (the
/// next queue items): run the full resolve+extract pipeline now —
/// watch-page session, PO token mint, solver, range downloads — so a
/// later skip lands on a warm cache or at least a ready prefix.
/// Fire-and-forget: callers spawn it and ignore the outcome. Desktop
/// only; other targets have no native engine to warm.
pub async fn ytm_prefetch_track(video_id: String) {
    {
        let id = video_id.trim().to_string();
        if id.len() != 11
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return;
        }
        static PREFETCHING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        {
            let Ok(mut set) = PREFETCHING.lock() else {
                return;
            };
            if set.iter().any(|x| *x == id) {
                return;
            }
            set.push(id.clone());
        }
        // Wait for the complete file (not just the prefix) so the
        // prefetch marker only clears once the track is fully warm;
        // a skip meanwhile still gets the prefix via in-flight dedup.
        // Go straight to the native engine: duplicating the plain
        // candidate walk here would only double resolve traffic.
        let dir = std::env::temp_dir().join("vey-yt");
        if cached_audio_from_index(&dir, &id).is_none() {
            if let Ok(Some(mut track)) =
                browser_fallback_track(&dir, &id, 0, String::new(), String::new()).await
            {
                if let Some(rx) = track.upgrade_rx.0.take() {
                    let _ = rx.await;
                }
            }
        }
        if let Ok(mut set) = PREFETCHING.lock() {
            set.retain(|x| *x != id);
        }
    }
}

/// Plain Innertube candidates: resolve a direct audio URL, download it in
/// parallel ranges and publish the complete file. Returns Ok(None) when the
/// client walk yields no playable URL (desktop races this against SABR).
async fn plain_stream_attempt(
    dir: &Path,
    id: &str,
    client: &reqwest::Client,
    progress: Option<AudioProgress>,
) -> Result<Option<YtmCachedTrack>, String> {
    let candidates = match ytm_audio_candidates(client, id).await {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[ytm-play] resolve failed ({e}); will try browser extraction");
            Vec::new()
        }
    };
    if candidates.is_empty() {
        return Ok(None);
    }
    let mut audio = candidates[0].clone();
    let mut path = dir.join(format!("{id}.{}", audio_ext_for_mime(&audio.mime)));
    let expected_size = reqwest::Url::parse(&audio.url).ok().and_then(|url| {
        url.query_pairs()
            .find(|(key, _)| key == "clen")
            .and_then(|(_, value)| value.parse::<u64>().ok())
    });
    let (cached_size, fresh) = {
        let dir = dir.to_path_buf();
        let path = path.clone();
        let mime = audio.mime.clone();
        tokio::task::spawn_blocking(move || {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let cached_size = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
            // A pre-existing complete file counts only when its first bytes
            // match the advertised container — poisoned cache entries (HTML
            // error pages, truncated previews) must re-download, not decode-fail.
            let magic_ok = cached_size > 1024
                && std::fs::read(&path)
                    .map(|bytes| audio_magic_ok(&bytes[..bytes.len().min(16)], &mime))
                    .unwrap_or(false);
            let fresh = magic_ok && expected_size.is_none_or(|size| cached_size == size);
            Ok::<_, String>((cached_size, fresh))
        })
        .await
        .map_err(|e| e.to_string())??
    };
    if !fresh {
        let dl_result = if PREVIEW_CAPPED.load(std::sync::atomic::Ordering::Relaxed)
            && expected_size.is_some_and(|size| size > 1_048_576)
        {
            Err("preview capped (session memory)".to_string())
        } else {
            download_audio_from_candidates(client, id, &candidates, progress.clone()).await
        };
        let (bytes, chosen) = match dl_result {
            Ok(v) => v,
            Err(e) => return Err(e),
        };
        audio = chosen;
        path = dir.join(format!("{id}.{}", audio_ext_for_mime(&audio.mime)));
        if bytes.len() < 1024 {
            return Err("audio download too small".to_string());
        }
        let chosen_size = reqwest::Url::parse(&audio.url).ok().and_then(|url| {
            url.query_pairs()
                .find(|(key, _)| key == "clen")
                .and_then(|(_, value)| value.parse::<u64>().ok())
        });
        if chosen_size.is_some_and(|size| bytes.len() as u64 != size) {
            return Err("audio incomplete download".to_string());
        }
        // Publish only a complete file; interruption cannot leave a playable-looking cache entry.
        let publish_path = path.clone();
        tokio::task::spawn_blocking(move || publish_cached_audio(&publish_path, &bytes))
            .await
            .map_err(|e| e.to_string())??;
    }
    let track = YtmCachedTrack {
        path: path.to_string_lossy().to_string(),
        duration_secs: audio.duration_secs,
        format: audio_ext_for_mime(&audio.mime).to_string(),
        title: audio.title,
        artist: audio.artist,
        stream_path: None,
        upgrade_rx: UpgradeRx(None),
    };
    if !fresh || expected_size == Some(cached_size) {
        let meta_dir = dir.to_path_buf();
        let meta_id = id.to_string();
        let meta_path = path;
        let meta_track = track.clone();
        let _ = tokio::task::spawn_blocking(move || {
            if let Ok(metadata) = std::fs::metadata(&meta_path) {
                write_audio_cache_index(&meta_dir, &meta_id, &meta_track, metadata.len());
            }
        })
        .await;
    }
    Ok(Some(track))
}

/// Publish a complete stream downloaded through the Vey Worker into the
/// audio cache and index it.
async fn publish_server_audio(
    dir: &Path,
    id: &str,
    bytes: Vec<u8>,
    format: &str,
) -> Result<Option<YtmCachedTrack>, String> {
    if bytes.len() < 1024 {
        return Err("audio download too small".to_string());
    }
    let path = dir.join(format!("{id}.{format}"));
    let len = bytes.len() as u64;
    let publish = path.clone();
    tokio::task::spawn_blocking(move || publish_cached_audio(&publish, &bytes))
        .await
        .map_err(|error| error.to_string())??;
    let track = YtmCachedTrack {
        path: path.to_string_lossy().to_string(),
        duration_secs: 0,
        format: format.to_string(),
        title: String::new(),
        artist: String::new(),
        stream_path: None,
        upgrade_rx: UpgradeRx(None),
    };
    let meta_dir = dir.to_path_buf();
    let meta_id = id.to_string();
    let meta_track = track.clone();
    let _ = tokio::task::spawn_blocking(move || {
        write_audio_cache_index(&meta_dir, &meta_id, &meta_track, len);
    })
    .await;
    Ok(Some(track))
}

/// Fetch the full audio body through the Vey Worker proxy with an open-ended
/// Range (`bytes=0-`): the worker's VISIONOS upstream returns the whole file
/// in one fast 206 stream, while a range-less request stalls. This costs one
/// request per track instead of one per 512 KiB chunk (important under the
/// worker's per-IP global rate limit).
async fn fetch_server_audio(
    _client: &reqwest::Client,
    url: &str,
    progress: Option<AudioProgress>,
) -> Result<Vec<u8>, String> {
    // Fresh HTTP/1.1 connection per attempt: reusing the pooled keep-alive
    // connection pins every retry to the same Worker isolate/egress IP, which
    // is sometimes bot-walled while another isolate resolves fine. A new
    // connection lets the edge land on a different isolate/egress.
    let fresh = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .http1_only()
        .build()
        .map_err(|e| e.to_string())?;
    let mut res = fresh
        .get(url)
        .header("User-Agent", audio_user_agent(url))
        .header("Range", "bytes=0-")
        .send()
        .await
        .map_err(|e| e.without_url().to_string())?;
    let status = res.status();
    if !status.is_success() {
        return Err(format!("audio HTTP {status}"));
    }
    let total = res.content_length();
    if total.is_some_and(|size| size == 0 || size > MAX_AUDIO_BYTES) {
        return Err("audio download exceeds size limit".into());
    }
    let mut body = Vec::with_capacity(total.unwrap_or(0).min(MAX_AUDIO_BYTES) as usize);
    while let Some(chunk) = res.chunk().await.map_err(|e| e.without_url().to_string())? {
        if (body.len() as u64).saturating_add(chunk.len() as u64) > MAX_AUDIO_BYTES {
            return Err("audio download exceeds size limit".into());
        }
        body.extend_from_slice(&chunk);
        report_audio_progress(&progress, body.len() as u64, total);
    }
    if body.is_empty() {
        return Err("audio download too small".to_string());
    }
    Ok(body)
}

/// Vey Worker fallback: the local network is frequently bot-walled by YouTube
/// while the Vey Worker can still resolve a stream from its own egress. Fetch
/// the same `/api/audio/:id` proxy the web player uses, detect the real
/// container, and publish it into the audio cache. WebM/Opus is remuxed to
/// Ogg/Opus so the desktop player decodes it reliably. The player endpoint is
/// flaky under the bot wall (a first request often answers 404
/// AUDIO_UNAVAILABLE while a retry resolves), so retry a few times before
/// giving up.
async fn server_stream_attempt(
    dir: &Path,
    id: &str,
    client: &reqwest::Client,
    progress: Option<AudioProgress>,
) -> Result<Option<YtmCachedTrack>, String> {
    let Some(base) = crate::account::recommendation_catalog_base() else {
        return Ok(None);
    };
    let url = format!("{}/api/audio/{id}", base.trim_end_matches('/'));
    eprintln!("[ytm-play] trying Vey server stream {url}");
    // Under the YouTube bot wall a worker request can come back empty on one
    // client sweep while a separate request resolves (the worker's egress IP
    // differs between requests). Retry as separate HTTP requests: retries
    // inside a single worker invocation share the same egress and only add
    // latency. Once any request resolves, the worker caches the pick for all
    // later requests.
    const ATTEMPTS: usize = 10;
    let mut last_error = "Vey server stream unavailable".to_string();
    for attempt in 1..=ATTEMPTS {
        let bytes = match fetch_server_audio(client, &url, progress.clone()).await {
            Ok(bytes) => bytes,
            Err(error) => {
                last_error = error;
                if attempt < ATTEMPTS {
                    tokio::time::sleep(Duration::from_millis(120)).await;
                    continue;
                }
                break;
            }
        };
        if bytes.len() >= 8 && &bytes[4..8] == b"ftyp" {
            return publish_server_audio(dir, id, bytes, "m4a").await;
        }
        if bytes.starts_with(b"OggS") {
            return publish_server_audio(dir, id, bytes, "ogg").await;
        }
        if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
            let ogg = tokio::task::spawn_blocking(move || remux_webm_to_ogg(&bytes))
                .await
                .map_err(|error| error.to_string())??;
            return publish_server_audio(dir, id, ogg, "ogg").await;
        }
        if bytes.starts_with(b"ID3") || bytes.first() == Some(&0xFF) {
            return publish_server_audio(dir, id, bytes, "mp3").await;
        }
        return Err("Vey server returned an unsupported audio container".to_string());
    }
    Err(last_error)
}

/// Race the plain Innertube candidate walk against the Vey Worker audio
/// proxy and return whichever yields a playable file first (native SABR has
/// already failed or been ruled out). Falls back to the plain result when
/// neither produces a track, preserving the pre-existing error semantics.
async fn plain_or_server_fallback(
    dir: &Path,
    id: &str,
    client: &reqwest::Client,
    progress: Option<AudioProgress>,
) -> Result<Option<YtmCachedTrack>, String> {
    let plain_fut = plain_stream_attempt(dir, id, client, progress.clone());
    let server_fut = server_stream_attempt(dir, id, client, progress);
    tokio::pin!(plain_fut);
    tokio::pin!(server_fut);
    let mut plain_res: Option<Result<Option<YtmCachedTrack>, String>> = None;
    let mut server_res: Option<Result<Option<YtmCachedTrack>, String>> = None;
    loop {
        tokio::select! {
            res = &mut plain_fut, if plain_res.is_none() => {
                match res {
                    Ok(Some(track)) => return Ok(Some(track)),
                    Err(error) => {
                        eprintln!("[ytm-play] plain candidates failed ({error})");
                        plain_res = Some(Err(error));
                    }
                    other => plain_res = Some(other),
                }
            }
            res = &mut server_fut, if server_res.is_none() => {
                match res {
                    Ok(Some(track)) => return Ok(Some(track)),
                    Ok(None) => server_res = Some(Ok(None)),
                    Err(error) => {
                        eprintln!("[ytm-play] Vey server stream failed ({error})");
                        server_res = Some(Err(error));
                    }
                }
            }
        }
        if plain_res.is_some() && server_res.is_some() {
            return plain_res.take().unwrap();
        }
    }
}

pub(super) async fn ytm_cache_stream_with_progress(
    video_id: String,
    progress: Option<AudioProgress>,
) -> Result<Option<YtmCachedTrack>, String> {
    let id = video_id.trim().to_string();
    if id.len() != 11
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Ok(None);
    }
    let dir = std::env::temp_dir().join("vey-yt");
    let cache_dir = dir.clone();
    let cache_id = id.clone();
    if let Some(track) =
        tokio::task::spawn_blocking(move || cached_audio_from_index(&cache_dir, &cache_id))
            .await
            .map_err(|e| e.to_string())?
    {
        report_audio_progress(&progress, 1, Some(1));
        return Ok(Some(track));
    }
    let client = ytm_http_client();
    {
        // Once this IP/client shape has shown the 1 MiB preview cap, plain
        // candidates are dead weight: go straight to the native engine
        // instead of re-resolving clients and re-downloading a doomed MiB
        // for every track. A native failure still falls through to the
        // candidate walk and the Vey Worker proxy fallback below.
        if PREVIEW_CAPPED.load(std::sync::atomic::Ordering::Relaxed) {
            let native_res =
                match browser_fallback_track(&dir, &id, 0, String::new(), String::new()).await {
                    Ok(Some(track)) => return Ok(Some(track)),
                    Ok(None) => Ok(None),
                    Err(e) => {
                        eprintln!(
                            "[ytm-play] native fast path failed ({e}); trying plain candidates"
                        );
                        Err(e)
                    }
                };
            let fallback = plain_or_server_fallback(&dir, &id, &client, progress).await;
            return match (native_res, fallback) {
                (_, Ok(Some(track))) => Ok(Some(track)),
                (Ok(None), fallback) => fallback,
                (Err(e), _) => Err(e),
                (Ok(Some(track)), _) => Ok(Some(track)),
            };
        }
        // Race the native SABR engine (progressive 64 KiB prefix) against the
        // plain Innertube candidate walk: whichever yields a playable file
        // first wins and the loser's work is cancelled. When the native fast
        // path is already warm (~0.35-0.5s to prefix), give it a longer head
        // start so the plain walk's homepage scrape + player probes don't
        // compete for the connection during the critical session/range
        // requests; if native finishes without a track, the plain walk starts
        // immediately instead of waiting out the rest of the delay.
        let native_dir = dir.clone();
        let native_id = id.clone();
        let native_fut = async move {
            browser_fallback_track(&native_dir, &native_id, 0, String::new(), String::new()).await
        };
        let head_start = if fast_tube_ready() || yt_rust::sabr::fast_path_ready() {
            Duration::from_millis(1200)
        } else {
            Duration::from_millis(450)
        };
        tokio::pin!(native_fut);
        tokio::select! {
            res = &mut native_fut => {
                let native_res = match res {
                    Ok(Some(track)) => return Ok(Some(track)),
                    other => other,
                };
                // Local players failed fast (bot wall / stub): run the plain
                // walk and the Vey Worker proxy fallback concurrently and take
                // whichever yields a playable track first.
                let fallback = plain_or_server_fallback(&dir, &id, &client, progress).await;
                return match (native_res, fallback) {
                    (_, Ok(Some(track))) => Ok(Some(track)),
                    (Ok(None), fallback) => fallback,
                    (Err(e), _) => Err(e),
                    (Ok(Some(track)), _) => Ok(Some(track)),
                };
            }
            _ = tokio::time::sleep(head_start) => {}
        }
        let plain_fut = plain_stream_attempt(&dir, &id, &client, progress.clone());
        tokio::pin!(plain_fut);
        let server_fut = server_stream_attempt(&dir, &id, &client, progress.clone());
        tokio::pin!(server_fut);
        let mut native_res: Option<Result<Option<YtmCachedTrack>, String>> = None;
        let mut plain_res: Option<Result<Option<YtmCachedTrack>, String>> = None;
        let mut server_res: Option<Result<Option<YtmCachedTrack>, String>> = None;
        let mut server_started = true;
        loop {
            tokio::select! {
                res = &mut native_fut, if native_res.is_none() => {
                    match res {
                        Ok(Some(track)) => return Ok(Some(track)),
                        Err(error) => {
                            eprintln!("[ytm-play] native SABR failed ({error})");
                            // Native failed: start the Vey Worker proxy
                            // fallback while the plain walk keeps running.
                            server_started = true;
                            native_res = Some(Err(error));
                        }
                        other => {
                            server_started = true;
                            native_res = Some(other);
                        }
                    }
                }
                res = &mut plain_fut, if plain_res.is_none() => {
                    match res {
                        Ok(Some(track)) => return Ok(Some(track)),
                        other => {
                            server_started = true;
                            plain_res = Some(other);
                        }
                    }
                }
                res = &mut server_fut, if server_started && server_res.is_none() => {
                    match res {
                        Ok(Some(track)) => return Ok(Some(track)),
                        Ok(None) => server_res = Some(Ok(None)),
                        Err(error) => {
                            eprintln!("[ytm-play] Vey server stream failed ({error})");
                            server_res = Some(Err(error));
                        }
                    }
                }
            }
            if native_res.is_some() && plain_res.is_some() && server_res.is_some() {
                let n = native_res.take().unwrap();
                let p = plain_res.take().unwrap();
                return match n {
                    Ok(None) => p,
                    other => other,
                };
            }
        }
    }
}

pub async fn ytm_download_track(
    video_id: String,
    title: String,
    artist: String,
    album: Option<String>,
) -> Result<Option<String>, String> {
    ytm_download_track_with_cover(video_id, title, artist, album, None).await
}

pub async fn ytm_download_track_with_cover(
    video_id: String,
    title: String,
    artist: String,
    album: Option<String>,
    thumbnail: Option<String>,
) -> Result<Option<String>, String> {
    ytm_download_track_with_cover_inner(video_id, title, artist, album, thumbnail, None).await
}

pub async fn ytm_download_track_with_cover_progress(
    video_id: String,
    title: String,
    artist: String,
    album: Option<String>,
    thumbnail: Option<String>,
    progress: impl Fn(u64, Option<u64>) + Send + Sync + 'static,
) -> Result<Option<String>, String> {
    ytm_download_track_with_cover_inner(
        video_id,
        title,
        artist,
        album,
        thumbnail,
        Some(Arc::new(progress)),
    )
    .await
}

pub(super) async fn ytm_download_track_with_cover_inner(
    video_id: String,
    title: String,
    artist: String,
    album: Option<String>,
    thumbnail: Option<String>,
    progress: Option<AudioProgress>,
) -> Result<Option<String>, String> {
    let id = video_id.trim().to_owned();
    #[allow(unused_mut)]
    let Some(mut audio) = ytm_cache_stream_with_progress(id.clone(), progress).await?
    else {
        return Ok(None);
    };
    // A streaming resolve hands back a playable prefix while the full
    // file is still downloading: an explicit download must wait for the
    // complete cache file, never copy the truncated prefix.
    if audio.stream_path.is_some() {
        #[allow(unused_mut)]
        let mut upgraded: Option<YtmCachedTrack> = None;
        if let Some(rx) = audio.upgrade_rx.0.take() {
            match rx.await {
                Ok(_full_path) => {
                    let cache_dir = std::env::temp_dir().join("vey-yt");
                    upgraded = cached_audio_from_index(&cache_dir, &id);
                }
                Err(_) => return Err("streaming extraction failed".to_string()),
            }
        } else {
            let cache_dir = std::env::temp_dir().join("vey-yt");
            for _ in 0..720 {
                tokio::time::sleep(Duration::from_millis(250)).await;
                if let Some(full) = cached_audio_from_index(&cache_dir, &id) {
                    upgraded = Some(full);
                    break;
                }
            }
        }
        match upgraded {
            Some(full) => audio = full,
            None => return Err("streaming extraction failed".to_string()),
        }
    }
    let title = if title.trim().is_empty() {
        audio.title.clone()
    } else {
        title.trim().to_owned()
    };
    let artist = if artist.trim().is_empty() {
        audio.artist.clone()
    } else {
        artist.trim().to_owned()
    };
    let url = thumbnail
        .filter(|url| !url.trim().is_empty())
        .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));
    let fallback = format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg");
    let cover = match crate::media_library::fetch_cover(&url).await {
        Ok(bytes) => bytes,
        Err(_) if url != fallback => crate::media_library::fetch_cover(&fallback).await?,
        Err(error) => return Err(error),
    };
    // Desktop keeps its plain Music/YouTube Music folder.
    let dir = PathBuf::from(get_system_music_folder().ok_or("Music directory unavailable")?)
        .join("YouTube Music");
    tokio::task::spawn_blocking(move || {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let stem = sanitize_filename(&if artist.is_empty() {
            title.clone()
        } else {
            format!("{artist} - {title}")
        });
        // IDs avoid collisions between recordings with identical artist/title metadata.
        let file_name = format!("{stem} [{id}].{}", audio.format);
        let path = dir.join(&file_name);
        let stage = dir.join(format!(
            ".{id}-{}-{}.{}",
            std::process::id(),
            crate::services::now_ms(),
            audio.format
        ));
        let result = (|| {
            std::fs::copy(&audio.path, &stage).map_err(|e| e.to_string())?;
            crate::media_library::write_tags(
                &stage,
                &title,
                &artist,
                album.as_deref().unwrap_or(""),
                Some(&id),
                Some(&cover),
            )?;
            publish_download(
                &stage,
                &path,
                &file_name,
                audio_mime(&audio.format),
                &title,
                &artist,
                album.as_deref().unwrap_or(""),
            )
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(stage);
        }
        result
    })
    .await
    .map_err(|e| e.to_string())?
}

pub(super) fn audio_mime(format: &str) -> &'static str {
    match format {
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/opus",
        _ => "audio/mp4",
    }
}

/// Publish a finished download into the library folder by renaming it out of
/// the private staging directory.
pub(super) fn publish_download(
    stage: &std::path::Path,
    path: &std::path::Path,
    _file_name: &str,
    _mime: &str,
    _title: &str,
    _artist: &str,
    _album: &str,
) -> Result<Option<String>, String> {
    std::fs::rename(stage, path).map_err(|e| e.to_string())?;
    Ok(Some(path.to_string_lossy().to_string()))
}
