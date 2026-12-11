use super::*;

/// One Innertube player client to try, in order.
pub(super) struct PlayerClient {
    /// Innertube clientName.
    pub(super) name: &'static str,
    /// Pinned clientVersion (dynamic versions get 404/400).
    pub(super) version: &'static str,
    /// x-youtube-client-name header value.
    pub(super) header_name: &'static str,
    /// youtubei host for this client.
    pub(super) host: &'static str,
    /// Origin/Referer base URL.
    pub(super) origin: &'static str,
}

// Public mobile player context, matching NewPipeExtractor's current client.
// Android's plain URLs can be previews that reject ranges beyond 1 MiB.
pub(super) const VISIONOS_UA: &str =
    "com.google.visionos.youtube/1.04(RealityDevice17,1; U; CPU visionOS 26_6_0 like Mac OS X; US)";
pub(super) const AUDIO_PLAYER: PlayerClient = PlayerClient {
    name: "VISIONOS",
    version: "1.04",
    header_name: "101",
    host: "https://youtubei.googleapis.com",
    origin: "https://www.youtube.com",
};

/// WEB_REMIX first (music entities), then ANDROID: pinned release 20.10.38
/// answers OK with plain (non-ciphered) audio URLs where WEB_REMIX answers
/// UNPLAYABLE or cipher-only (e.g. major-label tracks like Training Season).
/// Older Android releases get HTTP 400; TVHTML5 asks for login — both skipped.
pub(super) const PLAYER_CLIENTS: &[PlayerClient] = &[
    PlayerClient {
        name: "WEB_REMIX",
        version: YT_REMIX_VERSION,
        header_name: "67",
        host: "https://music.youtube.com",
        origin: "https://music.youtube.com",
    },
    PlayerClient {
        name: "ANDROID",
        version: YT_ANDROID_VERSION,
        header_name: "3",
        host: "https://www.youtube.com",
        origin: "https://www.youtube.com",
    },
];

pub(super) const FALLBACK_AUDIO_PLAYERS: &[PlayerClient] = &[
    PlayerClient {
        name: "ANDROID_VR",
        version: "1.60.19",
        header_name: "28",
        host: "https://youtubei.googleapis.com",
        origin: "https://www.youtube.com",
    },
    PlayerClient {
        name: "IOS",
        version: "20.10.4",
        header_name: "5",
        host: "https://youtubei.googleapis.com",
        origin: "https://www.youtube.com",
    },
];

const ANDROID_UA: &str = "com.google.android.youtube/20.10.38 (Linux; U; Android 14) gzip";
const ANDROID_VR_UA: &str = "com.google.android.apps.youtube.vr.oculus/1.60.19 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip";
const IOS_UA: &str = "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";

/// Raw player JSON for one client. Ok(None) = this client has no playable
/// response (non-OK playability); try the next client.
pub(super) async fn ytm_player_json(
    client: &reqwest::Client,
    api_key: &str,
    visitor: Option<&str>,
    player: &PlayerClient,
    video_id: &str,
) -> Result<Option<serde_json::Value>, String> {
    let is_web = player.name == "WEB_REMIX";
    let mut body = serde_json::json!({
        "context": innertube_context(player.name, player.version, if is_web { visitor } else { None }),
        "videoId": video_id,
        "contentCheckOk": true,
        "racyCheckOk": true,
    });
    if is_web {
        body["playbackContext"] = serde_json::json!({
            "contentPlaybackContext": {
                "referer": format!("https://music.youtube.com/watch?v={video_id}"),
            }
        });
    }
    let ua = match player.name {
        "VISIONOS" => {
            let context = &mut body["context"]["client"];
            context["deviceMake"] = "Apple".into();
            context["deviceModel"] = "RealityDevice17,1".into();
            context["osName"] = "visionOS".into();
            context["osVersion"] = "26.6.0.23O770".into();
            context["userAgent"] = VISIONOS_UA.into();
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
                .to_le_bytes();
            body["cpn"] = base64::engine::general_purpose::URL_SAFE_NO_PAD
                .encode(&nonce[..12])
                .into();
            VISIONOS_UA
        }
        "ANDROID_VR" => {
            let context = &mut body["context"]["client"];
            context["deviceMake"] = "Oculus".into();
            context["deviceModel"] = "Quest 3".into();
            context["osName"] = "Android".into();
            context["androidSdkVersion"] = 32.into();
            context["userAgent"] = ANDROID_VR_UA.into();
            ANDROID_VR_UA
        }
        "IOS" => {
            let context = &mut body["context"]["client"];
            context["deviceMake"] = "Apple".into();
            context["deviceModel"] = "iPhone16,2".into();
            context["osName"] = "iPhone".into();
            context["osVersion"] = "18.3.2.22D82".into();
            context["userAgent"] = IOS_UA.into();
            IOS_UA
        }
        "ANDROID" => {
            let context = &mut body["context"]["client"];
            context["androidSdkVersion"] = 34.into();
            context["userAgent"] = ANDROID_UA.into();
            ANDROID_UA
        }
        _ => YT_UA,
    };
    let mut req = client
        .post(format!(
            "{}/youtubei/v1/player?key={}&prettyPrint=false&alt=json",
            player.host, api_key
        ))
        .header("User-Agent", ua)
        .header("X-Goog-Api-Format-Version", "2")
        .header("Content-Type", "application/json")
        .header("Origin", player.origin)
        .header("Referer", format!("{}/", player.origin))
        .header("x-youtube-client-name", player.header_name)
        .header("x-youtube-client-version", player.version);
    if is_web {
        req = req.header("sec-ch-ua-full-version", YT_SEC_CH_UA_FULL);
        if let Some(data) = visitor {
            req = req.header("X-Goog-Visitor-Id", data);
        }
    }
    let res = req.json(&body).send().await.map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(format!("player {} HTTP {}", player.name, res.status()));
    }
    let json: serde_json::Value = res.json().await.map_err(|e| e.to_string())?;
    if json
        .pointer("/videoDetails/videoId")
        .and_then(|v| v.as_str())
        .is_some_and(|id| id != video_id)
    {
        return Ok(None);
    }
    if json
        .pointer("/playabilityStatus/status")
        .and_then(|status| status.as_str())
        != Some("OK")
    {
        return Ok(None);
    }
    Ok(Some(json))
}

/// True when the candidate `(mime, bitrate)` beats the current pick under the
/// same rule as `pick_best_audio`: decodable container first, then bitrate.
///
/// The container rank is load-bearing, not a preference: Symphonia (behind
/// rodio's decoder) ships no Opus codec, and the native Opus fallback only
/// reads Ogg — never WebM — so a WebM-Opus pick would fail at load time.
/// Shared here so the per-response pick and the cross-client pick in
/// `ytm_audio_stream` rank streams identically.
pub(super) fn is_better_audio_pick(mime: &str, bitrate: u64, current: &YtmAudio) -> bool {
    let key = (audio_container_rank(mime), std::cmp::Reverse(bitrate));
    key < (
        audio_container_rank(&current.mime),
        std::cmp::Reverse(current.bitrate),
    )
}

/// Best plain-URL audio stream in a player response. Ciphered formats need
/// JS deciphering — skipped natively. Returns the pick plus (total, plain)
/// audio format counts for diagnostics.
pub(super) fn pick_best_audio(json: &serde_json::Value) -> (Option<YtmAudio>, usize, usize) {
    let duration_secs = json
        .pointer("/videoDetails/lengthSeconds")
        .and_then(|value| value.as_str())
        .and_then(|text| text.parse::<u64>().ok())
        .unwrap_or(0);
    let title = json
        .pointer("/videoDetails/title")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    let artist = json
        .pointer("/videoDetails/author")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    let mut best: Option<YtmAudio> = None;
    let mut total = 0usize;
    let mut plain = 0usize;
    for key in ["formats", "adaptiveFormats"] {
        let formats = json
            .pointer(&format!("/streamingData/{key}"))
            .and_then(|value| value.as_array());
        let formats = match formats {
            Some(formats) => formats,
            None => continue,
        };
        for format in formats {
            total += 1;
            let mime = format
                .get("mimeType")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            if !mime.contains("audio/") {
                continue;
            }
            let url = match format.get("url").and_then(|value| value.as_str()) {
                Some(url) => url,
                None => continue,
            };
            plain += 1;
            let bitrate = format
                .get("bitrate")
                .and_then(|value| value.as_u64())
                .unwrap_or(0);
            let better = best
                .as_ref()
                .map(|current: &YtmAudio| is_better_audio_pick(mime, bitrate, current))
                .unwrap_or(true);
            if better {
                best = Some(YtmAudio {
                    url: url.to_string(),
                    mime: mime.split(';').next().unwrap_or(mime).to_string(),
                    bitrate,
                    duration_secs,
                    title: title.clone(),
                    artist: artist.clone(),
                });
            }
        }
    }
    (best, total, plain)
}

/// Prefer the public visionOS audio client; retain the older clients as fallbacks.
pub(super) async fn ytm_audio_stream(
    client: &reqwest::Client,
    video_id: &str,
) -> Result<Option<YtmAudio>, String> {
    let auth = youtube_auth(client).await;
    let visitor = auth.visitor.clone();
    let mut last_error: Option<String> = None;
    let mut best: Option<YtmAudio> = None;
    for player in std::iter::once(&AUDIO_PLAYER)
        .chain(PLAYER_CLIENTS)
        .chain(FALLBACK_AUDIO_PLAYERS)
    {
        match ytm_player_json(client, &auth.api_key, visitor.as_deref(), player, video_id).await {
            Err(error) => {
                eprintln!(
                    "[ytm-player] id={video_id} via={} error={error}",
                    player.name
                );
                last_error = Some(error);
            }
            Ok(None) => {
                eprintln!(
                    "[ytm-player] id={video_id} via={} playability!=OK",
                    player.name
                );
            }
            Ok(Some(json)) => {
                let (pick, total, plain) = pick_best_audio(&json);
                eprintln!(
                    "[ytm-player] id={video_id} via={} formats={total} audio_plain={plain} picked={}",
                    player.name,
                    pick.as_ref().map(|audio| audio.bitrate).unwrap_or(0)
                );
                if let Some(pick) = pick {
                    let is_mp4 =
                        audio_container_rank(&pick.mime) == audio_container_rank("audio/mp4");
                    let better = best
                        .as_ref()
                        .map(|current| is_better_audio_pick(&pick.mime, pick.bitrate, current))
                        .unwrap_or(true);
                    if better {
                        best = Some(pick);
                    }
                    if is_mp4
                        && matches!(player.name, "VISIONOS" | "ANDROID" | "ANDROID_VR" | "IOS")
                    {
                        return Ok(best);
                    }
                }
                // OK playability but cipher-only or webm-only: keep trying fallback clients.
            }
        }
    }
    if best.is_some() {
        return Ok(best);
    }
    // No client yielded a playable stream: surface the last transport
    // error when every attempt failed that way, else a clean miss.
    match last_error {
        Some(error) => Err(error),
        None => Ok(None),
    }
}

/// Best *video* stream in a player response, for the "clip" view.
///
/// Prefers a progressive (muxed video+audio) MP4 from `streamingData.formats`:
/// it plays standalone in a `<video>` element and never needs a separate audio
/// track, which is all a muted looping preview wants. Falls back to an adaptive
/// video-only MP4, which Chromium also plays fine when muted.
///
/// Returns url, mime, and whether the pick carries an audio track. Only a
/// muxed pick does — the UI needs to know, because "play the clip's sound"
/// is impossible for a video-only stream.
pub(super) fn pick_best_video(json: &serde_json::Value) -> Option<(String, String, bool)> {
    let mut best_progressive: Option<(u64, String, String)> = None;
    let mut best_adaptive: Option<(u64, String, String)> = None;
    // `formats` holds muxed streams; `adaptiveFormats` holds video-only ones.
    for (key, progressive) in [("formats", true), ("adaptiveFormats", false)] {
        let formats = json
            .pointer(&format!("/streamingData/{key}"))
            .and_then(|value| value.as_array());
        let Some(formats) = formats else { continue };
        for format in formats {
            let mime = format
                .get("mimeType")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            if !mime.contains("video/") || !mime.contains("mp4") {
                continue;
            }
            let Some(url) = format.get("url").and_then(|value| value.as_str()) else {
                continue;
            };
            let bitrate = format
                .get("bitrate")
                .and_then(|value| value.as_u64())
                .unwrap_or(0);
            let base = mime.split(';').next().unwrap_or(mime).to_string();
            let slot = if progressive {
                &mut best_progressive
            } else {
                &mut best_adaptive
            };
            if slot.as_ref().is_none_or(|(b, _, _)| bitrate > *b) {
                *slot = Some((bitrate, url.to_string(), base));
            }
        }
    }
    let muxed = best_progressive.is_some();
    let (_, url, mime) = best_progressive.or(best_adaptive)?;
    Some((url, mime, muxed))
}

/// Best playable video stream, trying each player client until one yields a
/// plain-URL stream.
pub(super) async fn ytm_video_stream(
    client: &reqwest::Client,
    video_id: &str,
) -> Result<Option<(String, String, bool)>, String> {
    let auth = youtube_auth(client).await;
    let visitor = auth.visitor.clone();
    let mut last_error: Option<String> = None;
    for player in PLAYER_CLIENTS {
        match ytm_player_json(client, &auth.api_key, visitor.as_deref(), player, video_id).await {
            Err(error) => {
                eprintln!(
                    "[ytm-video] id={video_id} via={} error={error}",
                    player.name
                );
                last_error = Some(error);
            }
            Ok(None) => {}
            Ok(Some(json)) => {
                if let Some(pick) = pick_best_video(&json) {
                    return Ok(Some(pick));
                }
            }
        }
    }
    match last_error {
        Some(error) => Err(error),
        None => Ok(None),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YtmVideoStream {
    pub url: String,
    pub mime_type: String,
    /// True only for a muxed (progressive) pick. A video-only adaptive pick
    /// has no sound, so the UI must keep the song audio under it instead of
    /// switching to the clip's.
    pub has_audio: bool,
    pub title: String,
    pub artist: String,
}

/// Progressive/adaptive MP4 URL for a videoId, so the UI can play a real video
/// clip instead of only a still frame. None when the video is audio-only.

pub async fn ytm_video_url(video_id: String) -> Result<Option<YtmVideoStream>, String> {
    let id = video_id.trim().to_string();
    if id.len() != 11
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Ok(None);
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let Some((url, mime, has_audio)) = ytm_video_stream(&client, &id).await? else {
        return Ok(None);
    };
    Ok(Some(YtmVideoStream {
        url,
        mime_type: mime,
        has_audio,
        title: String::new(),
        artist: String::new(),
    }))
}

pub async fn ytm_stream_url(video_id: String) -> Result<Option<YtmStream>, String> {
    let id = video_id.trim().to_string();
    if id.len() != 11
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Ok(None);
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let audio = ytm_audio_stream(&client, &id).await?;
    Ok(audio.map(|audio| YtmStream {
        url: audio.url,
        mime_type: audio.mime,
        bitrate: audio.bitrate,
        duration_secs: audio.duration_secs,
        title: audio.title,
        artist: audio.artist,
    }))
}

/// Container preference for local decode: rodio/symphonia handles MP4/AAC
/// reliably. WebM-Opus is not natively decodable — Symphonia ships no Opus
/// codec, and the opus fallback only reads Ogg, never WebM — so an Opus pick
/// would fail at load time. Rank is checked before bitrate (see
/// `is_better_audio_pick`); do not reorder without a WebM-Opus decode path.
pub(super) fn audio_container_rank(mime: &str) -> u8 {
    if mime.contains("audio/mp4") {
        0
    } else if mime.contains("audio/mpeg") {
        1
    } else if mime.contains("audio/webm") {
        2
    } else {
        3
    }
}

pub(super) fn audio_ext_for_mime(mime: &str) -> &'static str {
    if mime.contains("audio/mp4") {
        "m4a"
    } else if mime.contains("audio/webm") {
        "webm"
    } else if mime.contains("audio/mpeg") {
        "mp3"
    } else {
        "m4a"
    }
}

pub(super) fn sanitize_filename(text: &str) -> String {
    let mut out: String = text
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    while out.contains("  ") {
        out = out.replace("  ", " ");
    }
    let trimmed = out.trim().trim_matches('.').trim().to_string();
    if trimmed.is_empty() {
        return "track".to_string();
    }
    trimmed.chars().take(80).collect()
}

/// googlevideo audio URLs reject full (non-ranged) downloads with HTTP 403
/// and only serve bounded `Range` requests (206). Download in chunks and
/// concatenate, like yt-dlp does.
pub(super) const AUDIO_CHUNK_BYTES: u64 = 512 * 1024;
pub(super) const AUDIO_MAX_CHUNKS: usize = 256;
pub(super) const MAX_AUDIO_BYTES: u64 = AUDIO_CHUNK_BYTES * AUDIO_MAX_CHUNKS as u64;

/// Parse `Content-Range: bytes 0-65535/1234567` → total size.
/// Rejects the `bytes */N` (range-unsatisfied) form.
pub(super) fn parse_content_range_total(header: &str) -> Option<u64> {
    let (range, total) = header.split_once('/')?;
    let range = range.trim();
    let range = range.strip_prefix("bytes").map(str::trim)?;
    if range == "*" {
        return None;
    }
    let (from, to) = range.split_once('-')?;
    from.trim().parse::<u64>().ok()?;
    to.trim().parse::<u64>().ok()?;
    total.trim().parse::<u64>().ok()
}

pub(super) const YT_ANDROID_UA: &str =
    "com.google.android.youtube/20.10.38 (Linux; U; Android 11) gzip";
pub(super) const YT_ANDROID_ORIGIN: &str = "https://www.youtube.com";
pub(super) const YT_ANDROID_REFERER: &str = "https://www.youtube.com/";

/// How many audio range requests fly at once. googlevideo only serves bounded
/// `Range` replies (206); fetching them in parallel turns a tens-of-seconds
/// sequential download into a few seconds.
pub(super) const AUDIO_DL_CONCURRENCY: usize = 4;

pub(super) fn audio_user_agent(url: &str) -> &'static str {
    let client = reqwest::Url::parse(url).ok().and_then(|url| {
        url.query_pairs()
            .find(|(key, _)| key == "c")
            .map(|(_, value)| value.into_owned())
    });
    match client.as_deref() {
        Some("VISIONOS") => VISIONOS_UA,
        Some("ANDROID_VR") => ANDROID_VR_UA,
        Some("IOS") => IOS_UA,
        _ => YT_ANDROID_UA,
    }
}

pub(super) async fn audio_chunk(
    mut res: reqwest::Response,
    start: u64,
    end: u64,
    total: u64,
) -> Result<Vec<u8>, String> {
    let expected = format!("bytes {start}-{end}/{total}");
    if res
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        != Some(expected.as_str())
    {
        return Err(format!("audio invalid Content-Range (expected {expected})"));
    }
    let expected_len = end
        .checked_sub(start)
        .and_then(|d| d.checked_add(1))
        .filter(|&len| len <= MAX_AUDIO_BYTES)
        .ok_or_else(|| format!("audio invalid range (bytes {start}-{end})"))?;
    if res.content_length().is_some_and(|len| len > expected_len) {
        return Err(format!("audio range exceeds limit (bytes {start}-{end})"));
    }
    let mut chunk = Vec::with_capacity(expected_len.min(AUDIO_CHUNK_BYTES) as usize);
    while let Some(part) = res.chunk().await.map_err(|e| e.without_url().to_string())? {
        if (chunk.len() as u64).saturating_add(part.len() as u64) > expected_len {
            return Err(format!("audio range exceeds limit (bytes {start}-{end})"));
        }
        chunk.extend_from_slice(&part);
    }
    if chunk.len() as u64 != expected_len {
        return Err(format!("audio incomplete range (bytes {start}-{end})"));
    }
    Ok(chunk)
}

pub(super) fn store_audio_chunk(
    output: &mut [u8],
    ranges: &[(u64, u64)],
    received: &mut [bool],
    start: u64,
    bytes: &[u8],
) -> Result<(), String> {
    let index = ranges
        .binary_search_by_key(&start, |&(range_start, _)| range_start)
        .map_err(|_| format!("audio unexpected range at byte {start}"))?;
    let end = ranges[index].1;
    if received[index] || bytes.len() as u64 != end - start + 1 {
        return Err(format!("audio invalid or duplicate range at byte {start}"));
    }
    let destination = output
        .get_mut(start as usize..=end as usize)
        .ok_or_else(|| format!("audio range outside file at byte {start}"))?;
    destination.copy_from_slice(bytes);
    received[index] = true;
    Ok(())
}

pub(super) type AudioProgress = Arc<dyn Fn(u64, Option<u64>) + Send + Sync>;

pub(super) fn report_audio_progress(
    progress: &Option<AudioProgress>,
    current: u64,
    total: Option<u64>,
) {
    if let Some(progress) = progress {
        progress(current, total);
    }
}
