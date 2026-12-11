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
        .header("Origin", YT_ANDROID_ORIGIN)
        .header("Referer", YT_ANDROID_REFERER)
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
                .header("Origin", YT_ANDROID_ORIGIN)
                .header("Referer", YT_ANDROID_REFERER)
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
            .header("Origin", YT_ANDROID_ORIGIN)
            .header("Referer", YT_ANDROID_REFERER)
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
    error.contains("HTTP 403")
}

/// A googlevideo signature can be rejected once even when the player response
/// is fresh. Refresh the Innertube player URL once before surfacing a 403.
pub(super) async fn download_audio_with_fresh_stream(
    client: &reqwest::Client,
    video_id: &str,
    initial_audio: &YtmAudio,
    progress: Option<AudioProgress>,
) -> Result<Vec<u8>, String> {
    let mut audio = initial_audio.clone();
    for attempt in 0..2 {
        match download_audio_bytes_with_progress(client, &audio.url, progress.clone()).await {
            Ok(bytes) => return Ok(bytes),
            Err(error) if attempt == 0 && should_refresh_audio_url(&error) => {
                eprintln!("[ytm-dl] refreshing stream URL after {error}");
                audio = match ytm_audio_stream(client, video_id).await? {
                    Some(fresh_audio) => fresh_audio,
                    None => return Err(error),
                };
            }
            Err(error) => return Err(error),
        }
    }
    Err("audio download retry exhausted".to_string())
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
        || !matches!(index.format.as_str(), "m4a" | "mp3" | "webm")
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

pub async fn ytm_cache_stream(video_id: String) -> Result<Option<YtmCachedTrack>, String> {
    ytm_cache_stream_with_progress(video_id, None).await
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
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    let audio = match ytm_audio_stream(&client, &id).await? {
        Some(audio) => audio,
        None => return Ok(None),
    };
    let path = dir.join(format!("{id}.{}", audio_ext_for_mime(&audio.mime)));
    let expected_size = reqwest::Url::parse(&audio.url).ok().and_then(|url| {
        url.query_pairs()
            .find(|(key, _)| key == "clen")
            .and_then(|(_, value)| value.parse::<u64>().ok())
    });
    let (cached_size, fresh) = {
        let dir = dir.clone();
        let path = path.clone();
        tokio::task::spawn_blocking(move || {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let cached_size = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
            let fresh = cached_size > 1024 && expected_size.is_none_or(|size| cached_size == size);
            Ok::<_, String>((cached_size, fresh))
        })
        .await
        .map_err(|e| e.to_string())??
    };
    if !fresh {
        let bytes =
            download_audio_with_fresh_stream(&client, &id, &audio, progress.clone()).await?;
        if bytes.len() < 1024 {
            return Err("audio download too small".to_string());
        }
        if expected_size.is_some_and(|size| bytes.len() as u64 != size) {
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
    };
    if !fresh || expected_size == Some(cached_size) {
        let meta_dir = dir;
        let meta_id = id;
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
    let Some(audio) = ytm_cache_stream_with_progress(id.clone(), progress).await? else {
        return Ok(None);
    };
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
    // Android stages inside app storage, then hands the finished file to
    // MediaStore so the public Music collection and other players see it.
    // Desktop keeps its plain Music/YouTube Music folder.
    #[cfg(target_os = "android")]
    let dir = crate::storage::data_dir().join("downloads");
    #[cfg(not(target_os = "android"))]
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

/// Desktop publishes by rename; Android must go through MediaStore because a
/// private app directory is invisible to the library and other players.
#[cfg(not(target_os = "android"))]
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

#[cfg(target_os = "android")]
pub(super) fn publish_download(
    stage: &std::path::Path,
    _path: &std::path::Path,
    file_name: &str,
    mime: &str,
    title: &str,
    artist: &str,
    album: &str,
) -> Result<Option<String>, String> {
    let published = crate::android::publish_audio(
        &stage.to_string_lossy(),
        file_name,
        mime,
        title,
        artist,
        album,
    )?;
    let _ = std::fs::remove_file(stage);
    Ok(Some(published))
}
