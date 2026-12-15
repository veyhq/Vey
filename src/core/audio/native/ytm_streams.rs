use super::*;

/// One Innertube player client to try, in order.
#[derive(Clone, Copy)]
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
    PlayerClient {
        name: "ANDROID",
        version: "20.42.32",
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
    PlayerClient {
        name: "ANDROID_VR",
        version: "1.65.10",
        header_name: "28",
        host: "https://youtubei.googleapis.com",
        origin: "https://www.youtube.com",
    },
    PlayerClient {
        name: "IOS",
        version: "20.42.5",
        header_name: "5",
        host: "https://youtubei.googleapis.com",
        origin: "https://www.youtube.com",
    },
    // Extra anonymous identities: bot-wall enforcement is per-client-shape
    // and rotates, so more distinct shipped versions widen the chance one
    // of them still gets plain (non-ciphered) URLs for a given track/IP.
    PlayerClient {
        name: "ANDROID",
        version: "20.47.33",
        header_name: "3",
        host: "https://www.youtube.com",
        origin: "https://www.youtube.com",
    },
    PlayerClient {
        name: "ANDROID",
        version: "21.19.38",
        header_name: "3",
        host: "https://www.youtube.com",
        origin: "https://www.youtube.com",
    },
    PlayerClient {
        name: "IOS",
        version: "20.47.6",
        header_name: "5",
        host: "https://youtubei.googleapis.com",
        origin: "https://www.youtube.com",
    },
    PlayerClient {
        name: "ANDROID_VR",
        version: "1.79.19",
        header_name: "28",
        host: "https://youtubei.googleapis.com",
        origin: "https://www.youtube.com",
    },
    PlayerClient {
        name: "WEB",
        version: YT_WEB_VERSION,
        header_name: "1",
        host: "https://www.youtube.com",
        origin: "https://www.youtube.com",
    },
];

const ANDROID_VR_UA: &str = "com.google.android.apps.youtube.vr.oculus/1.60.19 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip";
const IOS_UA: &str =
    "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";

/// Raw player JSON for one client. Ok(None) = this client has no playable
/// response (non-OK playability); try the next client.
pub(super) async fn ytm_player_json(
    client: &reqwest::Client,
    api_key: &str,
    visitor: Option<&str>,
    player: &PlayerClient,
    video_id: &str,
) -> Result<Option<serde_json::Value>, String> {
    let is_web = matches!(player.name, "WEB_REMIX" | "WEB");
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
    // UA strings are built per client *version*: a UA naming a different
    // release than `clientVersion` is a bot-detection tell (400/LOGIN).
    let ua_owned: String;
    let ua: &str = match player.name {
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
            ua_owned = format!(
                "com.google.android.apps.youtube.vr.oculus/{} (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
                player.version
            );
            context["userAgent"] = ua_owned.clone().into();
            &ua_owned
        }
        "IOS" => {
            let context = &mut body["context"]["client"];
            context["deviceMake"] = "Apple".into();
            context["deviceModel"] = "iPhone16,2".into();
            context["osName"] = "iPhone".into();
            context["osVersion"] = "18.3.2.22D82".into();
            ua_owned = format!(
                "com.google.ios.youtube/{} (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
                player.version
            );
            context["userAgent"] = ua_owned.clone().into();
            &ua_owned
        }
        "ANDROID" => {
            let context = &mut body["context"]["client"];
            context["androidSdkVersion"] = 34.into();
            ua_owned = format!(
                "com.google.android.youtube/{} (Linux; U; Android 14) gzip",
                player.version
            );
            context["userAgent"] = ua_owned.clone().into();
            &ua_owned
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
        // Authenticated web requests lift the "Sign in to confirm you're not
        // a bot" wall that anonymous calls hit from flagged IPs (verified
        // live: WEB_REMIX + SAPISIDHASH flips LOGIN_REQUIRED -> OK). Mobile
        // clients ignore cookie auth for the bot check, so this only applies
        // to web clients. Formats stay ciphered there, so this is a bonus
        // path, never a replacement for the plain-URL mobile clients.
        let session = yt_session_auth();
        if let Some(sapisid) = session.sapisid.as_deref() {
            req = req.header(
                "Authorization",
                format!("SAPISIDHASH {}", sapisid_hash(sapisid, player.origin)),
            );
            if let Some(cookie) = session.cookie.as_deref() {
                req = req.header("Cookie", cookie);
            }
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

/// Order and deduplicate per-client picks best-first: decodable container
/// (mp4 > mp3 > webm) first, then bitrate. The empty-URL and duplicate-URL
/// entries never reach a download.
pub(super) fn rank_audio_candidates(picks: Vec<YtmAudio>) -> Vec<YtmAudio> {
    let mut seen = std::collections::HashSet::new();
    let mut ranked: Vec<YtmAudio> = picks
        .into_iter()
        .filter(|pick| !pick.url.is_empty() && seen.insert(pick.url.clone()))
        .collect();
    ranked.sort_by(|a, b| {
        (audio_container_rank(&a.mime), std::cmp::Reverse(a.bitrate))
            .cmp(&(audio_container_rank(&b.mime), std::cmp::Reverse(b.bitrate)))
    });
    ranked
}

async fn collect_audio_candidates(
    client: &reqwest::Client,
    api_key: &str,
    visitor: Option<&str>,
    video_id: &str,
) -> (Vec<YtmAudio>, Option<String>) {
    let clients: Vec<PlayerClient> = std::iter::once(AUDIO_PLAYER)
        .chain(PLAYER_CLIENTS.iter().copied())
        .chain(FALLBACK_AUDIO_PLAYERS.iter().copied())
        .collect();
    let mut picks: Vec<YtmAudio> = Vec::new();
    let mut last_error: Option<String> = None;
    // Player probes are independent HTTP calls: run them in small parallel
    // batches instead of paying one round-trip per client shape. Results
    // are still applied in client order, and the early exit below keeps the
    // common case (decodable mp4 + a spare candidate) to the first batches.
    for chunk in clients.chunks(4) {
        let mut set: tokio::task::JoinSet<(
            usize,
            &'static str,
            Result<Option<serde_json::Value>, String>,
        )> = tokio::task::JoinSet::new();
        for (offset, player) in chunk.iter().enumerate() {
            let client = client.clone();
            let api_key = api_key.to_string();
            let visitor = visitor.map(str::to_string);
            let video_id = video_id.to_string();
            let player = *player;
            set.spawn(async move {
                (
                    offset,
                    player.name,
                    ytm_player_json(&client, &api_key, visitor.as_deref(), &player, &video_id)
                        .await,
                )
            });
        }
        let mut results = Vec::new();
        while let Some(part) = set.join_next().await {
            match part {
                Ok(result) => results.push(result),
                Err(error) => {
                    eprintln!("[ytm-player] id={video_id} task failed: {error}");
                }
            }
        }
        results.sort_by_key(|(offset, _, _)| *offset);
        for (_, name, result) in results {
            match result {
                Err(error) => {
                    eprintln!("[ytm-player] id={video_id} via={name} error={error}");
                    last_error = Some(error);
                }
                Ok(None) => {
                    eprintln!("[ytm-player] id={video_id} via={name} playability!=OK");
                }
                Ok(Some(json)) => {
                    let (pick, total, plain) = pick_best_audio(&json);
                    eprintln!(
                        "[ytm-player] id={video_id} via={name} formats={total} audio_plain={plain} picked={}",
                        pick.as_ref().map(|audio| audio.bitrate).unwrap_or(0)
                    );
                    if let Some(pick) = pick {
                        picks.push(pick);
                    }
                }
            }
        }
        // Stop early once we hold a decodable mp4 from a mobile client plus
        // at least one more independent candidate: extra clients only add
        // latency in the common case, and the downloader verifies each
        // candidate before trusting it anyway.
        let ranked = rank_audio_candidates(picks.clone());
        let has_mp4 = ranked
            .first()
            .is_some_and(|top| audio_container_rank(&top.mime) == 0);
        if has_mp4 && ranked.len() >= 2 {
            return (ranked, last_error);
        }
    }
    (rank_audio_candidates(picks), last_error)
}

/// All playable candidates for one video, best first. Unlike the old
/// first-hit behaviour, a candidate whose download later fails (expired
/// signature, 1 MiB preview, per-client 403) no longer sinks the whole
/// track: the caller walks the list until one actually downloads.
pub(super) async fn ytm_audio_candidates(
    client: &reqwest::Client,
    video_id: &str,
) -> Result<Vec<YtmAudio>, String> {
    let auth = youtube_auth(client).await;
    let (ranked, last_error) =
        collect_audio_candidates(client, &auth.api_key, auth.visitor.as_deref(), video_id).await;
    if !ranked.is_empty() {
        return Ok(ranked);
    }
    // Nothing playable with the cached homepage context: one full retry
    // with a freshly scraped visitor/key before giving up (a stale or
    // failed first scrape used to poison the whole process).
    let fresh = youtube_auth_fresh(client).await;
    let (ranked, fresh_error) =
        collect_audio_candidates(client, &fresh.api_key, fresh.visitor.as_deref(), video_id).await;
    if !ranked.is_empty() {
        return Ok(ranked);
    }
    match fresh_error.or(last_error) {
        Some(error) => Err(error),
        None => Ok(Vec::new()),
    }
}

/// Prefer the public visionOS audio client; retain the older clients as fallbacks.
pub(super) async fn ytm_audio_stream(
    client: &reqwest::Client,
    video_id: &str,
) -> Result<Option<YtmAudio>, String> {
    let mut candidates = ytm_audio_candidates(client, video_id).await?;
    Ok(if candidates.is_empty() {
        None
    } else {
        Some(candidates.remove(0))
    })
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
#[allow(dead_code)] // exercised by live tests; production uses the subsets
pub(super) async fn ytm_video_stream(
    client: &reqwest::Client,
    video_id: &str,
) -> Result<Option<(String, String, bool)>, String> {
    let players: Vec<PlayerClient> = std::iter::once(AUDIO_PLAYER)
        .chain(PLAYER_CLIENTS.iter().copied())
        .chain(FALLBACK_AUDIO_PLAYERS.iter().copied())
        .collect();
    ytm_video_stream_with(client, video_id, &players).await
}

/// [`ytm_video_stream`] over an explicit client subset, so callers can try
/// the fast first client, fall back to SABR, and only then sweep the rest.
pub(super) async fn ytm_video_stream_with(
    client: &reqwest::Client,
    video_id: &str,
    players: &[PlayerClient],
) -> Result<Option<(String, String, bool)>, String> {
    let auth = youtube_auth(client).await;
    let visitor = auth.visitor.clone();
    let mut last_error: Option<String> = None;
    for player in players {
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
    ytm_video_url_q(video_id, None).await
}

/// Like [`ytm_video_url`], with an explicit quality cap from the picker
/// (`Some(240|360|480)`); `None` is auto — best completed cache entry,
/// then the height cap implied by the last measured download speed.
pub async fn ytm_video_url_q(
    video_id: String,
    quality_cap: Option<u32>,
) -> Result<Option<YtmVideoStream>, String> {
    let id = video_id.trim().to_string();
    if id.len() != 11
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Ok(None);
    }
    let client = ytm_http_client();
    let plain = |url: String, mime: String, has_audio: bool| YtmVideoStream {
        url,
        mime_type: mime,
        has_audio,
        title: String::new(),
        artist: String::new(),
    };
    // Instant path: a completed SABR clip on disk needs no network at all
    // (exact quality for a manual cap, best available for auto).
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    if let Some(local) = sabr_cached_path(&id, quality_cap) {
        return Ok(Some(plain(local, "video/mp4".to_string(), false)));
    }
    // Fast path first (auto only): VISIONOS answers plain (non-ciphered)
    // URLs for most non-music videos. Sweeping every client before falling
    // back cost seconds on the ciphered-only music videos that dominate
    // clip mode. A manual cap means "at most this quality", which a plain
    // URL of unknown height cannot guarantee, so SABR goes first there.
    if quality_cap.is_none() {
        match ytm_video_stream_with(&client, &id, &[AUDIO_PLAYER]).await {
            Ok(Some((url, mime, has_audio))) => return Ok(Some(plain(url, mime, has_audio))),
            Ok(None) => {}
            Err(error) => eprintln!("[ytm-video] id={id} VISIONOS plain failed: {error}"),
        }
    }
    // Real music videos usually only resolve through WEB_REMIX, whose
    // format URLs are ciphered: plain GETs against them answer 403 (even
    // cookie-bearing ones), which is why clip mode found nothing to play.
    // The SABR engine that extracts audio can reassemble a low-res MP4
    // from the same session; cache it locally and hand ffmpeg the file.
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    if let Some(local) = sabr_video_file(&client, &id, quality_cap).await {
        return Ok(Some(plain(local, "video/mp4".to_string(), false)));
    }
    // Last resort: sweep the plain clients (all of them for a manual cap,
    // the not-yet-tried remainder for auto).
    let sweep: Vec<PlayerClient> = if quality_cap.is_some() {
        std::iter::once(AUDIO_PLAYER)
            .chain(PLAYER_CLIENTS.iter().copied())
            .chain(FALLBACK_AUDIO_PLAYERS.iter().copied())
            .collect()
    } else {
        PLAYER_CLIENTS
            .iter()
            .chain(FALLBACK_AUDIO_PLAYERS.iter())
            .copied()
            .collect()
    };
    match ytm_video_stream_with(&client, &id, &sweep).await {
        Ok(Some((url, mime, has_audio))) => Ok(Some(plain(url, mime, has_audio))),
        Ok(None) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Manual picker value → SABR height cap (`None` = auto by network).
pub fn video_quality_cap(quality: &str) -> Option<u32> {
    match quality {
        "240" => Some(240),
        "360" => Some(360),
        "480" => Some(480),
        _ => None,
    }
}

/// Last measured SABR video throughput (bytes/sec); 0 = unmeasured.
/// Auto quality reads it to cap downloads on slow networks.
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
static VIDEO_BPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
fn network_hint_height() -> u32 {
    match VIDEO_BPS.load(std::sync::atomic::Ordering::Relaxed) {
        0 => 480,
        bps if bps < 300_000 => 240,
        bps if bps < 1_000_000 => 360,
        _ => 480,
    }
}

/// Path of a completed SABR clip in the temp cache, if its `.done` size
/// marker matches the file on disk. A manual cap looks up its exact
/// `{id}-{cap}` stem; auto takes the best completed quality available
/// (including pre-quality `{id}` legacy files).
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
fn sabr_cached_path(id: &str, quality_cap: Option<u32>) -> Option<String> {
    let dir = std::env::temp_dir().join("vey-vid");
    let complete = |stem: &str| -> Option<String> {
        let recorded: u64 = std::fs::read_to_string(dir.join(format!("{stem}.mp4.done")))
            .ok()?
            .trim()
            .parse()
            .ok()?;
        let path = dir.join(format!("{stem}.mp4"));
        (recorded > 1024 * 1024 && std::fs::metadata(&path).is_ok_and(|m| m.len() == recorded))
            .then(|| path.to_string_lossy().into_owned())
    };
    match quality_cap {
        Some(cap) => complete(&format!("{id}-{cap}")),
        None => [480u32, 360, 240]
            .iter()
            .find_map(|cap| complete(&format!("{id}-{cap}")))
            .or_else(|| complete(id)),
    }
}

/// Keep the temp clip cache bounded: evict oldest completed/partial
/// clips (never the one just finished) once the total passes ~512 MB.
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
fn prune_video_cache(dir: &std::path::Path, keep_id: &str) {
    const MAX_TOTAL: u64 = 512 * 1024 * 1024;
    let mut entries: Vec<(std::time::SystemTime, std::path::PathBuf, u64)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "mp4") {
                if let Ok(meta) = entry.metadata() {
                    entries.push((
                        meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH),
                        path,
                        meta.len(),
                    ));
                }
            }
        }
    }
    let mut total: u64 = entries.iter().map(|(_, _, len)| len).sum();
    if total <= MAX_TOTAL {
        return;
    }
    entries.sort_by_key(|(modified, _, _)| *modified);
    for (_, path, len) in entries {
        if total <= MAX_TOTAL {
            break;
        }
        if path.file_stem().is_some_and(|stem| stem == keep_id) {
            continue;
        }
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(format!("{}.done", path.display()));
        total = total.saturating_sub(len);
    }
}

/// Stream a <=480p MP4 for `id` through SABR into the temp video cache
/// and return its path as soon as the first chunks land. The effective
/// height cap comes from the manual picker value, or the measured-network
/// hint in auto mode; cache files are keyed `{id}-{cap}` so qualities
/// coexist. These MP4s are faststart (`moov` first), so the ffmpeg adapter
/// can start decoding the growing file while the rest downloads in the
/// background; a `{stem}.mp4.done` marker holding the final size is
/// written on completion and is what makes a cache entry reusable,
/// distinguishing it from a partial file left by an interrupted download.
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
async fn sabr_video_file(
    client: &reqwest::Client,
    id: &str,
    quality_cap: Option<u32>,
) -> Option<String> {
    use std::io::Write as _;
    let effective_cap = quality_cap.unwrap_or_else(network_hint_height);
    let stem = format!("{id}-{effective_cap}");
    let dir = std::env::temp_dir().join("vey-vid");
    let path = dir.join(format!("{stem}.mp4"));
    let done_path = dir.join(format!("{stem}.mp4.done"));
    if let Some(cached) = sabr_cached_path(id, Some(effective_cap)) {
        return Some(cached);
    }
    // A partial file touched moments ago is a download already in flight
    // (the background task outlives the resolve that started it); hand it
    // to the video surface instead of downloading the same clip twice.
    if let Ok(meta) = std::fs::metadata(&path) {
        let recent = meta
            .modified()
            .map(|t| t.elapsed().is_ok_and(|d| d < Duration::from_secs(180)))
            .unwrap_or(false);
        if meta.len() >= 512 * 1024 && recent {
            return Some(path.to_string_lossy().into_owned());
        }
    }
    std::fs::create_dir_all(&dir).ok()?;
    let file = std::fs::File::create(&path).ok()?;
    let _ = std::fs::remove_file(&done_path);
    let cookie = yt_session_auth().cookie;
    let client = client.clone();
    let (first_tx, mut first_rx) = tokio::sync::oneshot::channel::<()>();
    let (fin_tx, mut fin_rx) = tokio::sync::oneshot::channel::<Result<(), String>>();

    struct StreamWriter {
        file: std::fs::File,
        written: usize,
        warned: bool,
    }
    let writer = std::sync::Arc::new(std::sync::Mutex::new(StreamWriter {
        file,
        written: 0,
        warned: false,
    }));
    let cb_writer = writer.clone();
    let mut first_tx = Some(first_tx);
    let cb = move |prefix: &[u8]| {
        let mut w = cb_writer.lock().unwrap_or_else(|p| p.into_inner());
        if prefix.len() > w.written {
            let start = w.written;
            if w.file.write_all(&prefix[start..]).is_err() {
                if !w.warned {
                    w.warned = true;
                    eprintln!("[ytm-video] streaming write to clip cache failed");
                }
            } else {
                w.written = prefix.len();
                let _ = w.file.flush();
            }
        }
        if w.written >= 512 * 1024 {
            if let Some(tx) = first_tx.take() {
                let _ = tx.send(());
            }
        }
    };

    let task_id = id.to_string();
    let task_stem = stem.clone();
    let task_path = path.clone();
    let task_done_path = done_path.clone();
    let task_writer = writer.clone();
    tokio::spawn(async move {
        let started = std::time::Instant::now();
        let result = yt_rust::sabr::extract_video_mp4_progress(
            &client,
            &task_id,
            cookie.as_deref(),
            effective_cap,
            cb,
        )
        .await;
        if let Ok(video) = &result {
            let secs = started.elapsed().as_secs_f64();
            if secs > 0.05 {
                let bps = (video.mp4.len() as f64 / secs) as u64;
                VIDEO_BPS.store(bps, std::sync::atomic::Ordering::Relaxed);
            }
        }
        let fin = match result {
            Ok(video) => {
                if video.mp4.get(4..8) != Some(b"ftyp") {
                    Err(format!(
                        "SABR returned a non-MP4 payload ({} B)",
                        video.mp4.len()
                    ))
                } else {
                    let mut w = task_writer.lock().unwrap_or_else(|p| p.into_inner());
                    let mut ok = true;
                    if w.written < video.mp4.len() {
                        let start = w.written;
                        ok = w.file.write_all(&video.mp4[start..]).is_ok();
                        if ok {
                            w.written = video.mp4.len();
                        }
                    }
                    let _ = w.file.flush();
                    let _ = w.file.sync_all();
                    drop(w);
                    if ok {
                        let _ = std::fs::write(&task_done_path, video.mp4.len().to_string());
                        if let Some(parent) = task_path.parent() {
                            prune_video_cache(parent, &task_stem);
                        }
                        eprintln!(
                            "[ytm-video] id={} SABR clip itag={} {}x{} complete ({} B){}",
                            task_id,
                            video.itag,
                            video.width,
                            video.height,
                            video.mp4.len(),
                            if task_path.exists() {
                                ""
                            } else {
                                " (path missing)"
                            }
                        );
                        Ok(())
                    } else {
                        Err("clip cache write failed".to_string())
                    }
                }
            }
            Err(error) => Err(error.to_string()),
        };
        if let Err(error) = &fin {
            eprintln!("[ytm-video] id={task_id} SABR streaming failed: {error}");
        }
        let _ = fin_tx.send(fin);
    });

    // Return as soon as the first ~512 KiB are on disk (the download keeps
    // running in the background); only wait for completion when the whole
    // clip is smaller than that or the stream fails early.
    let outcome = tokio::time::timeout(Duration::from_secs(30), async {
        tokio::select! {
            first = &mut first_rx => match first {
                Ok(()) => true,
                Err(_) => matches!(fin_rx.await, Ok(Ok(()))),
            },
            fin = &mut fin_rx => matches!(fin, Ok(Ok(()))),
        }
    })
    .await;
    match outcome {
        Ok(true) => Some(path.to_string_lossy().into_owned()),
        Ok(false) => None,
        Err(_) => {
            // Still streaming after 30 s: usable if a meaningful prefix
            // has landed; the surface retries spawns as the file grows.
            let usable = std::fs::metadata(&path).is_ok_and(|m| m.len() >= 512 * 1024);
            usable.then(|| path.to_string_lossy().into_owned())
        }
    }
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

/// Optional logged-in YouTube session for authenticated web-client calls.
/// Sources, in order: `VEY_YT_SAPISID` env, `VEY_YT_COOKIES_FILE` env
/// (Netscape cookies.txt), `<data_dir>/yt-cookies.txt`, `<data_dir>/yt-sapisid.txt`.
/// Loaded once per process; absent everywhere on a stock install.
#[derive(Debug, Clone, Default)]
pub(crate) struct YtSessionAuth {
    pub(super) sapisid: Option<String>,
    pub(super) cookie: Option<String>,
}

impl YtSessionAuth {
    pub(crate) fn from_sapisid(sapisid: String) -> Self {
        Self {
            sapisid: Some(sapisid),
            cookie: None,
        }
    }
}

pub(super) static YT_SESSION: std::sync::Mutex<Option<YtSessionAuth>> = std::sync::Mutex::new(None);

pub(super) fn parse_netscape_cookies(text: &str) -> YtSessionAuth {
    let mut sapisid: Option<String> = None;
    let mut pairs: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 7 {
            continue;
        }
        let (name, value) = (fields[5], fields[6]);
        if name == "SAPISID" {
            sapisid = Some(value.to_string());
        }
        if fields[0].contains("youtube.com") || fields[0].contains("google.com") {
            pairs.push(format!("{name}={value}"));
        }
    }
    YtSessionAuth {
        sapisid,
        cookie: if pairs.is_empty() {
            None
        } else {
            Some(pairs.join("; "))
        },
    }
}

pub(super) fn load_yt_session_auth() -> YtSessionAuth {
    if let Ok(raw) = std::env::var("VEY_YT_SAPISID") {
        let sapisid = raw.trim().to_string();
        if !sapisid.is_empty() {
            return YtSessionAuth {
                sapisid: Some(sapisid),
                cookie: None,
            };
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(path) = std::env::var("VEY_YT_COOKIES_FILE") {
        candidates.push(PathBuf::from(path));
    }
    let data_dir = crate::storage::data_dir();
    candidates.push(data_dir.join("yt-cookies.txt"));
    for path in &candidates {
        if let Ok(text) = std::fs::read_to_string(path) {
            let auth = parse_netscape_cookies(&text);
            if auth.sapisid.is_some() {
                return auth;
            }
        }
    }
    if let Ok(raw) = std::fs::read_to_string(data_dir.join("yt-sapisid.txt")) {
        let sapisid = raw.trim().to_string();
        if !sapisid.is_empty() {
            return YtSessionAuth {
                sapisid: Some(sapisid),
                cookie: None,
            };
        }
    }
    YtSessionAuth::default()
}

pub(super) fn yt_session_auth() -> YtSessionAuth {
    if let Ok(guard) = YT_SESSION.lock() {
        if let Some(cached) = guard.as_ref() {
            return cached.clone();
        }
    }
    let loaded = load_yt_session_auth();
    if let Ok(mut guard) = YT_SESSION.lock() {
        *guard = Some(loaded.clone());
    }
    loaded
}

/// Netscape-format rendering of a session (one `.google.com` line per pair),
/// persisted so a probed browser session survives restarts without
/// re-reading the browser stores.
pub(super) fn session_to_netscape(auth: &YtSessionAuth) -> String {
    let mut out = String::from("# Netscape HTTP Cookie File\n");
    if let Some(cookie) = auth.cookie.as_deref() {
        for pair in cookie.split("; ") {
            if let Some((name, value)) = pair.split_once('=') {
                out.push_str(&format!(".google.com\tTRUE\t/\tTRUE\t0\t{name}\t{value}\n"));
            }
        }
    }
    if out.lines().count() <= 1 {
        if let Some(sapisid) = auth.sapisid.as_deref() {
            out.push_str(&format!(
                ".google.com\tTRUE\t/\tTRUE\t0\tSAPISID\t{sapisid}\n"
            ));
        }
    }
    out
}

/// Install a freshly probed session: cache it, persist for next launches,
/// and drop the cached Innertube visitor/key so the next resolve re-scrapes.
pub(crate) fn set_yt_session_auth(auth: YtSessionAuth) {
    if auth.sapisid.is_none() {
        return;
    }
    let _ = std::fs::write(
        crate::storage::data_dir().join("yt-cookies.txt"),
        session_to_netscape(&auth),
    );
    if let Ok(mut guard) = YT_SESSION.lock() {
        *guard = Some(auth);
    }
    invalidate_youtube_auth();
}

/// Explicit browser-profile pairing: copies the running browsers' cookie
/// stores aside, reads the YouTube/Google session out of them, and installs
/// it as the Vey-paired YouTube Music session when a SAPISID is present.
/// Invoked only from the explicit "connect" action in settings — never
/// automatically — after the user signs in in the default browser.
pub fn probe_and_store_browser_session(force: bool) -> bool {
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    {
        use std::sync::Mutex as StdMutex;
        static LAST_PROBE: StdMutex<Option<std::time::Instant>> = StdMutex::new(None);
        let due = force
            || LAST_PROBE
                .lock()
                .map(|guard| {
                    guard.is_none_or(|at| at.elapsed() >= std::time::Duration::from_secs(60))
                })
                .unwrap_or(false);
        if !due {
            return false;
        }
        if let Ok(mut guard) = LAST_PROBE.lock() {
            *guard = Some(std::time::Instant::now());
        }
        match extract_browser_cookies() {
            Ok(auth) if auth.sapisid.is_some() => match validate_yt_session(&auth) {
                Ok(identity) => {
                    let changed = yt_session_auth().sapisid != auth.sapisid;
                    set_yt_session_auth(auth);
                    // Cache the validated identity so the cookie-probe caller can
                    // synthesize a Connection without a second network call.
                    if let Ok(mut guard) = crate::music_accounts::probe_identity_cache().lock() {
                        *guard = Some(identity);
                    }
                    changed || yt_session_auth().sapisid.is_some()
                }
                Err(reason) => {
                    eprintln!("[yt-cookies] browser probe rejected (validation): {reason}");
                    false
                }
            },
            Ok(_) => false,
            Err(error) => {
                eprintln!("[yt-cookies] browser probe found no session: {error}");
                false
            }
        }
    }
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    {
        false
    }
}

/// Validate a candidate session with one authenticated account_menu call
/// (mirrors assets/youtube-browser.js `accountMenu` natively: WEB_REMIX
/// context + SAPISIDHASH + Cookie). Returns the (owner, label) identity on
/// success so callers can synthesize a Connection; Err(reason) otherwise.
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
pub(super) fn validate_yt_session(auth: &YtSessionAuth) -> Result<(String, String), String> {
    let sapisid = auth
        .sapisid
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or("no SAPISID to validate")?;
    let run = async {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;
        let yt_auth = youtube_auth(&client).await;
        let body = serde_json::json!({
            "context": innertube_context("WEB_REMIX", YT_REMIX_VERSION, yt_auth.visitor.as_deref()),
        });
        let mut req = client
            .post(format!(
                "https://music.youtube.com/youtubei/v1/account/account_menu?prettyPrint=false&key={}",
                yt_auth.api_key
            ))
            .header("User-Agent", YT_UA)
            .header("Content-Type", "application/json")
            .header("Origin", "https://music.youtube.com")
            .header("Referer", "https://music.youtube.com/")
            .header("x-youtube-client-name", "67")
            .header("x-youtube-client-version", YT_REMIX_VERSION)
            .header("sec-ch-ua-full-version", YT_SEC_CH_UA_FULL)
            .header(
                "Authorization",
                format!(
                    "SAPISIDHASH {}",
                    sapisid_hash(sapisid, "https://music.youtube.com")
                ),
            );
        if let Some(cookie) = auth.cookie.as_deref() {
            req = req.header("Cookie", cookie);
        }
        if let Some(visitor) = yt_auth.visitor.as_deref() {
            req = req.header("X-Goog-Visitor-Id", visitor);
        }
        let res = req
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("account_menu transport: {e}"))?;
        let status = res.status();
        let text = res.text().await.map_err(|e| e.to_string())?;
        if status.as_u16() == 401 {
            return Err("LOGIN_REQUIRED (HTTP 401)".to_string());
        }
        if !status.is_success() {
            return Err(format!("account_menu HTTP {status}"));
        }
        let json: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("account_menu JSON: {e}"))?;
        if let Some(error) = json
            .pointer("/error/details/0/error")
            .and_then(|v| v.as_str())
        {
            if error.contains("LOGIN_REQUIRED") {
                return Err("LOGIN_REQUIRED".to_string());
            }
        }
        // activeAccountHeaderRenderer -> accountName / channelHandle (same
        // fields the browser script reads).
        fn find_header<'a>(value: &'a serde_json::Value) -> Option<&'a serde_json::Value> {
            match value {
                serde_json::Value::Object(map) => {
                    if let Some(header) = map.get("activeAccountHeaderRenderer") {
                        return Some(header);
                    }
                    map.values().find_map(find_header)
                }
                serde_json::Value::Array(items) => items.iter().find_map(find_header),
                _ => None,
            }
        }
        let header = find_header(&json)
            .ok_or("account_menu response has no account header (LOGIN_REQUIRED?)")?;
        let label = ytm_text(
            header
                .get("accountName")
                .unwrap_or(&serde_json::Value::Null),
        )
        .trim()
        .to_string();
        let owner = ytm_text(
            header
                .get("channelHandle")
                .unwrap_or(&serde_json::Value::Null),
        )
        .trim()
        .to_string();
        let owner = if owner.is_empty() {
            label.clone()
        } else {
            owner
        };
        if label.is_empty() || owner.is_empty() {
            return Err("account_menu identity empty".to_string());
        }
        Ok((
            owner.chars().take(512).collect(),
            label.chars().take(160).collect(),
        ))
    };
    // probe_and_store_browser_session is synchronous (spawn_blocking caller);
    // drive the async validation on a fresh runtime when needed.
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => handle.block_on(run),
        Err(_) => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?
            .block_on(run),
    }
}

/// Validate and return the identity of a candidate session without
/// persisting it (used by the CDP harvest path). None on failure.
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
pub(crate) fn validated_identity(auth: &YtSessionAuth) -> Option<(String, String)> {
    validate_yt_session(auth).ok()
}

/// `SAPISIDHASH <ts>_<sha1(ts + " " + SAPISID + " " + origin)>` credential
/// value for one request. Timestamp has seconds resolution per spec.
pub(super) fn sapisid_hash(sapisid: &str, origin: &str) -> String {
    use sha1::{Digest, Sha1};
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let digest = format!(
        "{:x}",
        Sha1::digest(format!("{ts} {sapisid} {origin}").as_bytes())
    );
    format!("{ts}_{digest}")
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
