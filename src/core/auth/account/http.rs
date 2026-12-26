use super::*;
pub(super) fn base(value: &str) -> Result<String, String> {
    let u = reqwest::Url::parse(value.trim()).map_err(|_| "Укажіть адресу API Vey".to_string())?;
    let local = matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if (u.scheme() != "https" && !(local && u.scheme() == "http"))
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
    {
        return Err("Потрібна HTTPS-адреса API без паролів і параметрів".into());
    }
    Ok(u.as_str().trim_end_matches('/').to_string())
}
pub(crate) fn recommendation_catalog_base() -> Option<String> {
    let session = load_session();
    let api = if session.api.trim().is_empty() {
        "https://vey.superstilist.workers.dev"
    } else {
        session.api.trim()
    };
    base(api).ok()
}
fn error_chain(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(error) = source {
        text.push_str(": ");
        text.push_str(&error.to_string());
        source = error.source();
    }
    text
}
pub(super) async fn request(
    s: &Session,
    path: &str,
    method: &str,
    body: Option<Value>,
) -> Result<Value, String> {
    let url = format!("{}/vey/{}", base(&s.api)?, path);
    {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(45))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| "Не вдалося створити запит".to_string())?;
        let mut req = client.request(
            method.parse().map_err(|_| "Невідомий запит".to_string())?,
            url,
        );
        if !s.token.is_empty() {
            req = req.bearer_auth(&s.token);
        }
        if let Some(data) = body {
            req = req.json(&data);
        }
        let mut response = req.send().await.map_err(|e| {
            let error = error_chain(&e.without_url());
            eprintln!("[account] request failed: {error}");
            format!("Помилка мережі: {error}")
        })?;
        let status = response.status().as_u16();
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| "Відповідь API перервана".to_string())?
        {
            if bytes.len() + chunk.len() > 2 * 1024 * 1024 {
                return Err("Відповідь API завелика".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        let data: Value = serde_json::from_slice(&bytes)
            .map_err(|_| format!("API повернув помилкову відповідь ({status})"))?;
        if status == 401 && !s.token.is_empty() {
            return Err("Сесія завершилася. Увійдіть знову.".into());
        }
        if status == 400
            && path == "oauth/token"
            && matches!(
                data["error"].as_str(),
                Some("authorization_pending" | "slow_down")
            )
        {
            return Ok(data);
        }
        if status >= 300 {
            if let Some(description) = data["error_description"].as_str() {
                return Err(description.into());
            }
            return Err(data["error"]["message"]
                .as_str()
                .unwrap_or("Запит відхилено")
                .to_string());
        }
        Ok(data)
    }
}
pub(super) async fn request_binary_json(
    s: &Session,
    path: &str,
    content_type: &str,
    bytes: &[u8],
) -> Result<Value, String> {
    if bytes.is_empty() || bytes.len() > 2 * 1024 * 1024 {
        return Err("Аватар має бути розміром до 2 MiB".into());
    }
    let url = format!("{}/vey/{}", base(&s.api)?, path);
    {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(45))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| "Не вдалося створити запит".to_string())?;
        let mut req = client
            .put(url)
            .header(reqwest::header::CONTENT_TYPE, content_type);
        if !s.token.is_empty() {
            req = req.bearer_auth(&s.token);
        }
        let mut response = req.body(bytes.to_vec()).send().await.map_err(|e| {
            let error = error_chain(&e.without_url());
            eprintln!("[account] request failed: {error}");
            format!("Помилка мережі: {error}")
        })?;
        let status = response.status().as_u16();
        if response
            .content_length()
            .is_some_and(|len| len > 2 * 1024 * 1024)
        {
            return Err("Відповідь API завелика".into());
        }
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| "Відповідь API перервана".to_string())?
        {
            if body.len().saturating_add(chunk.len()) > 2 * 1024 * 1024 {
                return Err("Відповідь API завелика".into());
            }
            body.extend_from_slice(&chunk);
        }
        let data: Value = serde_json::from_slice(&body)
            .map_err(|_| format!("API повернув помилкову відповідь ({status})"))?;
        if status == 401 {
            return Err("Сесія завершилася. Увійдіть знову.".into());
        }
        if status >= 300 {
            return Err(data["error"]["message"]
                .as_str()
                .unwrap_or("Запит відхилено")
                .to_string());
        }
        Ok(data)
    }
}
pub(super) async fn request_avatar(s: &Session) -> Result<Vec<u8>, String> {
    let url = format!("{}/vey/account/avatar", base(&s.api)?);
    {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(45))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| "Не вдалося створити запит".to_string())?;
        let mut req = client.get(url);
        if !s.token.is_empty() {
            req = req.bearer_auth(&s.token);
        }
        let mut response = req.send().await.map_err(|e| {
            let error = error_chain(&e.without_url());
            eprintln!("[account] request failed: {error}");
            format!("Помилка мережі: {error}")
        })?;
        let status = response.status().as_u16();
        if status == 404 {
            return Ok(Vec::new());
        }
        if status == 401 {
            return Err("Сесія завершилася. Увійдіть знову.".into());
        }
        if status >= 300 {
            return Err("Не вдалося завантажити аватар".into());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| "Відповідь API перервана".to_string())?
        {
            if bytes.len() + chunk.len() > 2 * 1024 * 1024 {
                return Err("Аватар завеликий".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }
}
/// Pragmatic projection equality between a remote library document and the
/// CloudLibrary we sent: playlist ids (with track-id sets), track ids, the
/// likes set, and the settings map. Deserializes the remote document into
/// CloudLibrary so server-side normalization (retained settings keys) does
/// not produce false mismatches.
fn cloud_semantically_matches(remote: &Value, sent: &CloudLibrary) -> bool {
    let Ok(remote_library) = serde_json::from_value::<CloudLibrary>(remote.clone()) else {
        return false;
    };
    let sent_track_ids: std::collections::BTreeSet<&str> =
        sent.tracks.iter().map(|t| t.path.as_str()).collect();
    let remote_track_ids: std::collections::BTreeSet<&str> = remote_library
        .tracks
        .iter()
        .map(|t| t.path.as_str())
        .collect();
    if sent_track_ids != remote_track_ids {
        return false;
    }
    if sent.likes != remote_library.likes {
        return false;
    }
    let mut sent_playlists: std::collections::BTreeMap<&str, std::collections::BTreeSet<&str>> =
        std::collections::BTreeMap::new();
    for playlist in &sent.playlists {
        sent_playlists.insert(
            playlist.id.as_str(),
            playlist.tracks.iter().map(String::as_str).collect(),
        );
    }
    let mut remote_playlists: std::collections::BTreeMap<&str, std::collections::BTreeSet<&str>> =
        std::collections::BTreeMap::new();
    for playlist in &remote_library.playlists {
        remote_playlists.insert(
            playlist.id.as_str(),
            playlist.tracks.iter().map(String::as_str).collect(),
        );
    }
    if sent_playlists != remote_playlists {
        return false;
    }
    let sent_settings = serde_json::to_value(&sent.settings).unwrap_or(Value::Null);
    let remote_settings = serde_json::to_value(&remote_library.settings).unwrap_or(Value::Null);
    // Compare through the same retained-keys projection the sender used.
    fn project(value: &Value) -> Value {
        serde_json::from_value::<CloudLibrary>(value.clone())
            .and_then(|library| serde_json::to_value(&library.settings))
            .unwrap_or(Value::Null)
    }
    project(&sent_settings) == project(&remote_settings)
}

pub(super) fn decode_avatar(bytes: &[u8]) -> Option<image::RgbaImage> {
    if bytes.is_empty() {
        None
    } else {
        crate::artwork::decode(bytes).ok()
    }
}
pub(super) async fn load_account(s: &Session) -> Result<Output, String> {
    let profile = request(s, "account", "GET", None).await?;
    let avatar = if profile["avatar_url"]
        .as_str()
        .is_some_and(|value| !value.is_empty())
    {
        decode_avatar(&request_avatar(s).await?)
    } else {
        None
    };
    Ok(Output::Account(profile, avatar))
}
pub(super) async fn upload_avatar(s: &Session, bytes: Vec<u8>) -> Result<Output, String> {
    let format = image::guess_format(&bytes)
        .map_err(|_| "Оберіть JPEG, PNG або WebP зображення".to_string())?;
    let content_type = match format {
        image::ImageFormat::Jpeg => "image/jpeg",
        image::ImageFormat::Png => "image/png",
        image::ImageFormat::WebP => "image/webp",
        _ => return Err("Оберіть JPEG, PNG або WebP зображення".into()),
    };
    if crate::artwork::decode(&bytes).is_err() {
        return Err("Не вдалося прочитати це зображення".into());
    }
    let profile = request_binary_json(s, "account/avatar", content_type, &bytes).await?;
    let avatar = decode_avatar(&request_avatar(s).await?);
    Ok(Output::Avatar(profile, avatar))
}
pub(super) fn login_result(mut s: Session, value: Value) -> Result<Session, String> {
    s.token = value
        .get("access_token")
        .or_else(|| value.get("token"))
        .and_then(Value::as_str)
        .filter(|v| v.starts_with("vey_"))
        .ok_or("Відсутня сесія")?
        .into();
    s.id = value["user"]["id"]
        .as_str()
        .ok_or("Відсутній акаунт")?
        .into();
    s.email = value["user"]["email"].as_str().unwrap_or_default().into();
    s.name = value["user"]["display_name"]
        .as_str()
        .unwrap_or_default()
        .into();
    s.expires_at = value["expires_at"]
        .as_u64()
        .ok_or("Відсутній термін сесії")?;
    s.premium = value["premium"].as_bool().unwrap_or(false);
    s.revision = None;
    s.uploaded.clear();
    Ok(s)
}
pub(super) fn select_local_youtube_match(local: &Track, candidates: Vec<Track>) -> Option<Track> {
    if recording_type(&local.title) != "unknown" || crate::services::track_video_id(local).is_some()
    {
        return None;
    }
    let mut matches = BTreeMap::new();
    for candidate in candidates {
        let Some(id) = crate::services::track_video_id(&candidate) else {
            continue;
        };
        if recording_type(&candidate.title) == "unknown"
            && crate::services::same_track_identity(local, &candidate)
        {
            matches.entry(id.to_string()).or_insert(candidate);
        }
    }
    (matches.len() == 1)
        .then(|| matches.into_values().next())
        .flatten()
}
/// OAuth authorization-code + PKCE through the system browser. Binds a
/// loopback listener first, opens the Vey site in the user's default browser,
/// waits for the redirect, then exchanges the one-time code for a session.
pub(super) async fn browser_login(s: &Session) -> Result<Value, String> {
    use base64::Engine as _;
    use rand::RngCore as _;
    use sha2::{Digest as _, Sha256};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(600);
    let api = base(&s.api)?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|e| format!("Не вдалося відкрити локальний порт входу: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = format!("http://127.0.0.1:{port}/callback");
    let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let mut verifier_bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut verifier_bytes);
    let verifier = engine.encode(verifier_bytes);
    let challenge = engine.encode(Sha256::digest(verifier.as_bytes()));
    let mut state_bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut state_bytes);
    let state: String = state_bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let mut url = reqwest::Url::parse(&format!("{api}/connect")).map_err(|e| e.to_string())?;
    url.query_pairs_mut()
        .append_pair("vey_oauth", "1")
        .append_pair("client_id", "vey")
        .append_pair("redirect_uri", &redirect)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state);
    crate::native::open_url(url.as_str())?;
    eprintln!("[oauth] opened the Vey authorization page; waiting on 127.0.0.1:{port}");
    let deadline = std::time::Instant::now() + TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            return Err("Час входу минув. Спробуйте ще раз.".into());
        }
        let (mut stream, _) = tokio::time::timeout(remaining, listener.accept())
            .await
            .map_err(|_| "Час входу минув. Спробуйте ще раз.".to_string())?
            .map_err(|e| e.to_string())?;
        let mut buffer = vec![0u8; 16 * 1024];
        let read =
            tokio::time::timeout(std::time::Duration::from_secs(10), stream.read(&mut buffer))
                .await;
        let count = match read {
            Ok(Ok(count)) if count > 0 => count,
            Ok(Ok(_)) => continue,
            Ok(Err(error)) => {
                eprintln!("[oauth] callback read failed: {error}");
                continue;
            }
            Err(_) => continue,
        };
        let request_text = String::from_utf8_lossy(&buffer[..count]);
        let target = request_text
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .unwrap_or_default();
        let Ok(callback) = reqwest::Url::parse(&format!("http://127.0.0.1:{port}{target}")) else {
            continue;
        };
        if callback.path() != "/callback" {
            continue;
        }
        let params: std::collections::HashMap<String, String> =
            callback.query_pairs().into_owned().collect();
        let matched = params.get("state").map(String::as_str) == Some(state.as_str());
        eprintln!("[oauth] browser callback received (state match: {matched})");
        let early = if !matched {
            Some("Стан входу не збігається. Поверніться до Vey і спробуйте ще раз.")
        } else if params.contains_key("error") {
            Some("Вхід скасовано. Поверніться до Vey.")
        } else if !params.contains_key("code") {
            Some("Браузер не повернув код входу.")
        } else {
            None
        };
        let detail = early.unwrap_or("Вхід підтверджено. Поверніться до Vey, щоб завершити вхід.");
        let body = format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>Vey</title></head><body style=\"font-family:sans-serif;padding:2rem\"><h1>Vey</h1><p>{detail}</p></body></html>"
        );
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(response.as_bytes()).await;
        let _ = stream.flush().await;
        if let Some(detail) = early {
            return Err(detail.into());
        }
        let code = params.get("code").expect("code checked above");
        // The app may be in the background while the browser is on top, and
        // some systems pause network for background apps. Retry until the user
        // returns to Vey: the request then succeeds, and the one-time code
        // stays valid for five minutes. Transport errors are retried; a server
        // rejection is final.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(300);
        let last = loop {
            let attempt = request(
                &Session {
                    token: String::new(),
                    ..s.clone()
                },
                "oauth/token",
                "POST",
                Some(json!({
                    "client_id": "vey",
                    "grant_type": "authorization_code",
                    "code": code,
                    "code_verifier": &verifier,
                    "redirect_uri": &redirect,
                })),
            )
            .await;
            match attempt {
                Ok(value) => return Ok(value),
                Err(error) => {
                    let retry =
                        error.starts_with("Помилка мережі") && std::time::Instant::now() < deadline;
                    eprintln!("[oauth] token exchange failed (retry: {retry}): {error}");
                    if !retry {
                        break error;
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
            }
        };
        eprintln!("[oauth] browser login failed: {last}");
        return Err(last);
    }
}

pub(super) async fn work(s: Session, action: Action) -> Result<Output, String> {
    match action {
        Action::PreparePush(store, auto_upload) => Ok(Output::PreparedPush(CloudLibrary::capture(
            &store,
            auto_upload,
        ))),
        Action::PrepareInitialSnapshot(store, auto_upload) => Ok(Output::PreparedInitialSnapshot(
            serde_json::to_string(&CloudLibrary::capture(&store, auto_upload)).unwrap_or_default(),
            auto_upload,
        )),
        Action::PrepareRestore {
            mut store,
            cloud,
            cloud_revision,
            store_revision,
            last_snapshot,
            force,
        } => {
            let auto_upload = cloud.auto_upload;
            let conflict = !force
                && last_snapshot
                    != serde_json::to_string(&CloudLibrary::capture(&store, s.auto_upload))
                        .unwrap_or_default();
            let restored = if conflict {
                None
            } else {
                cloud.restore(&mut store);
                store.migrate_identities();
                let snapshot = if cloud_revision == 0 && s.auto_sync {
                    String::new()
                } else {
                    serde_json::to_string(&CloudLibrary::capture(&store, auto_upload))
                        .unwrap_or_default()
                };
                Some((store, snapshot))
            };
            Ok(Output::PreparedRestore {
                store_revision,
                cloud_revision,
                prior_revision: s.revision,
                auto_sync: s.auto_sync,
                prior_auto_upload: s.auto_upload,
                auto_upload,
                restored,
            })
        }
        Action::Prepare {
            store,
            last_snapshot,
            verified,
            check_due,
            match_attempts,
            match_busy,
        } => {
            let action = if !verified {
                Some(Action::Account)
            } else if s.revision.is_none() && s.auto_sync {
                check_due.then_some(Action::Check)
            } else {
                let changed = if s.auto_sync {
                    let current = CloudLibrary::capture(&store, s.auto_upload);
                    let text = serde_json::to_string(&current).unwrap_or_default();
                    (last_snapshot != text).then_some(Action::Push(current))
                } else {
                    None
                };
                if changed.is_some() {
                    changed
                } else if check_due {
                    let pending = if s.auto_sync {
                        catalog_candidates(&store, &s.catalog_uploaded)
                    } else {
                        Vec::new()
                    };
                    if pending.len() >= 10 {
                        Some(Action::CatalogImport(pending))
                    } else {
                        let analysis = if s.auto_sync {
                            analysis_candidates(&store, &s.analysis_uploaded)
                        } else {
                            Vec::new()
                        };
                        if analysis.len() >= 10 {
                            Some(Action::AnalysisBatch(analysis))
                        } else {
                            let history = if s.auto_sync && s.share_listening_history {
                                history_candidates(&store, &s.history_uploaded)
                            } else {
                                Vec::new()
                            };
                            if history.len() >= 10 {
                                Some(Action::HistoryBatch(history))
                            } else if s.auto_sync
                                && s.server_model_version > store.recommendations.model_version
                            {
                                Some(Action::FetchMiniModel)
                            } else {
                                let fallback = || {
                                    if s.auto_upload && s.premium {
                                        Some(Action::Auto(
                                            store
                                                .tracks
                                                .iter()
                                                .filter(|t| !cloud_key(&t.path))
                                                .map(|t| t.path.clone())
                                                .collect(),
                                        ))
                                    } else if s.auto_sync {
                                        Some(Action::Check)
                                    } else {
                                        None
                                    }
                                };
                                {
                                    let identities = CloudIdentities::new(&store);
                                    let now = crate::services::now_ms();
                                    let local = (s.auto_sync && !match_busy)
                                        .then(|| {
                                            catalog_sources(&store)
                                                .into_iter()
                                                .filter_map(|track| {
                                                    if crate::services::key_is_remote(&track.path)
                                                        || identities
                                                            .identity(&track.path)
                                                            .is_some()
                                                        || !track.duration_secs.is_finite()
                                                        || track.duration_secs <= 0.0
                                                        || recording_type(&track.title) != "unknown"
                                                    {
                                                        return None;
                                                    }
                                                    let key = local_catalog_track(&track)?;
                                                    let retry_at = match_attempts
                                                        .get(&key.path)
                                                        .copied()
                                                        .unwrap_or(0);
                                                    (retry_at <= now).then_some((retry_at, track))
                                                })
                                                .min_by_key(|(retry_at, _)| *retry_at)
                                                .map(|(_, track)| track.clone())
                                        })
                                        .flatten();
                                    local.map(Action::MatchLocal).or_else(fallback)
                                }
                            }
                        }
                    }
                } else {
                    None
                }
            };
            Ok(Output::Prepared(
                action.map(Box::new),
                s.auto_sync,
                s.auto_upload,
                s.revision,
            ))
        }
        Action::MatchLocal(local) => {
            let query = format!("{} {}", local.artist, local.title);
            let results = tokio::time::timeout(
                Duration::from_secs(20),
                crate::native::ytm_match_candidates(query, Some(24)),
            )
            .await;
            let (candidates, mut retry_ms) = match results {
                Ok(Ok(songs)) => (
                    songs
                        .into_iter()
                        .filter(|song| song.kind == "song" && !song.has_video)
                        .map(|song| Track {
                            path: format!("yt://{}", song.video_id),
                            video_id: Some(song.video_id),
                            title: song.title,
                            artist: song.artist,
                            album: song.album,
                            duration_secs: song.duration_secs as f64,
                            thumbnail_url: song.thumbnail_url,
                            clip_video_id: (!song.clip_video_id.is_empty())
                                .then_some(song.clip_video_id),
                            catalog_metadata: None,
                        })
                        .collect(),
                    6 * 60 * 60 * 1000,
                ),
                _ => (Vec::new(), 5 * 60 * 1000),
            };
            let mut matched = select_local_youtube_match(&local, candidates);
            if let Some(candidate) = &matched {
                let id = candidate.video_id.clone().unwrap_or_default();
                let playable = tokio::time::timeout(
                    Duration::from_secs(12),
                    crate::native::ytm_stream_url(id),
                )
                .await;
                if !matches!(playable, Ok(Ok(Some(ref stream))) if stream.duration_secs == 0
                    || (stream.duration_secs as f64 - local.duration_secs).abs() <= 5.0)
                {
                    matched = None;
                    retry_ms = 5 * 60 * 1000;
                }
            }
            Ok(Output::LocalMatched(local, matched, retry_ms))
        }
        Action::Login {
            email,
            password,
            name,
            register,
        } => {
            let value = request(
                &Session {
                    token: String::new(),
                    ..s.clone()
                },
                if register {
                    "auth/register"
                } else {
                    "auth/login"
                },
                "POST",
                Some(json!({"email":email,"password":password,"display_name":name})),
            )
            .await?;
            Ok(Output::Session(login_result(s, value)?))
        }
        Action::Push(data) => {
            let revision = match s.revision {
                Some(r) => r,
                None => request(&s, "library", "GET", None).await?["revision"]
                    .as_u64()
                    .ok_or("Немає версії бібліотеки")?,
            };
            let sent =
                serde_json::to_string(&data).map_err(|_| "Помилка бібліотеки".to_string())?;
            let sent_value =
                serde_json::to_value(&data).map_err(|_| "Помилка бібліотеки".to_string())?;
            let result = request(
                &s,
                "library",
                "PUT",
                Some(json!({"revision":revision,"library":data.clone()})),
            )
            .await;
            // Older Workers reject unknown library fields. Keep ordinary library
            // sync working until the Worker supports recommendation snapshots.
            let v = match result {
                Err(ref e)
                    if e.contains("Unsupported library field")
                        || e.contains("Unsupported setting") =>
                {
                    let mut legacy = serde_json::to_value(&data)
                        .map_err(|_| "Помилка бібліотеки".to_string())?;
                    if let Some(object) = legacy.as_object_mut() {
                        object.remove("recommendations");
                        object.remove("catalogLibraryKeys");
                    }
                    request(
                        &s,
                        "library",
                        "PUT",
                        Some(json!({"revision":revision,"library":legacy})),
                    )
                    .await?
                }
                Err(error) => {
                    // The server can commit a PUT and lose its response. Read
                    // back before treating a retry's revision conflict as a
                    // real two-device edit: success only when the remote is
                    // exactly base+1 and semantically matches what we sent.
                    match request(&s, "library", "GET", None).await {
                        Ok(remote)
                            if remote["revision"].as_u64() == Some(revision + 1)
                                && cloud_semantically_matches(&remote["library"], &data) =>
                        {
                            remote
                        }
                        Ok(remote) if remote["library"] == sent_value => remote,
                        _ => return Err(error),
                    }
                }
                Ok(value) => value,
            };
            Ok(Output::Pushed(
                v["revision"].as_u64().ok_or("Немає версії бібліотеки")?,
                sent,
            ))
        }
        Action::Pull => {
            let v = request(&s, "library", "GET", None).await?;
            let revision = v["revision"].as_u64().ok_or("Немає версії бібліотеки")?;
            if revision == 0 {
                return Err("Хмарна бібліотека порожня. Збережіть дані цього пристрою.".into());
            }
            let data = serde_json::from_value(v["library"].clone())
                .map_err(|_| "Непідтримувана бібліотека".to_string())?;
            Ok(Output::Pulled(revision, data, true))
        }
        Action::Account => load_account(&s).await,
        Action::SetHistoryPrivacy(enabled) => {
            let value = request(
                &s,
                "privacy",
                "PUT",
                Some(json!({"share_listening_history":enabled})),
            )
            .await?;
            Ok(Output::Privacy(
                value["share_listening_history"].as_bool().unwrap_or(false),
            ))
        }
        Action::SaveProfile {
            email,
            name,
            nickname,
            bio,
            discord,
            current_password,
        } => {
            let value = request(
                &s,
                "account",
                "PATCH",
                Some(json!({
                    "email": email,
                    "display_name": name,
                    "nickname": nickname,
                    "bio": bio,
                    "discord": discord,
                    "current_password": current_password,
                })),
            )
            .await?;
            Ok(Output::Profile(value))
        }
        Action::ChangePassword {
            current_password,
            new_password,
        } => {
            request(
                &s,
                "account/password",
                "POST",
                Some(json!({
                    "current_password": current_password,
                    "new_password": new_password,
                })),
            )
            .await?;
            Ok(Output::Password)
        }
        Action::UploadAvatar(path) => {
            let bytes = tokio::task::spawn_blocking(move || {
                let metadata = std::fs::metadata(&path)
                    .map_err(|_| "Не вдалося відкрити зображення".to_string())?;
                if !metadata.is_file() || metadata.len() == 0 || metadata.len() > 2 * 1024 * 1024 {
                    return Err("Аватар має бути розміром до 2 MiB".into());
                }
                std::fs::read(path).map_err(|_| "Не вдалося прочитати зображення".to_string())
            })
            .await
            .map_err(|e| e.to_string())??;
            upload_avatar(&s, bytes).await
        }
        Action::DeleteAvatar => {
            request(&s, "account/avatar", "DELETE", None).await?;
            load_account(&s).await
        }
        Action::Files => {
            let v = request(&s, "files", "GET", None).await?;
            Ok(Output::Files(
                serde_json::from_value(v["items"].clone())
                    .map_err(|_| "Непідтримуваний список файлів".to_string())?,
            ))
        }
        Action::Device => Ok(Output::Device(
            request(
                &Session {
                    token: String::new(),
                    ..s
                },
                "oauth/device_authorization",
                "POST",
                Some(json!({"client_id":"vey","scope":"vey"})),
            )
            .await?,
        )),
        Action::BrowserLogin => {
            let value = browser_login(&s).await?;
            Ok(Output::Session(login_result(s, value)?))
        }
        Action::Poll(code) => {
            let v = request(
                &Session {
                    token: String::new(),
                    ..s.clone()
                },
                "oauth/token",
                "POST",
                Some(json!({"client_id":"vey","grant_type":"urn:ietf:params:oauth:grant-type:device_code","device_code":code})),
            )
            .await?;
            if matches!(
                v["error"].as_str(),
                Some("authorization_pending" | "slow_down")
            ) {
                Ok(Output::Pending(if v["error"] == "slow_down" {
                    5000
                } else {
                    0
                }))
            } else {
                Ok(Output::Session(login_result(s, v)?))
            }
        }
        Action::Logout => {
            request(&s, "auth/logout", "POST", Some(json!({}))).await?;
            Ok(Output::Logout)
        }
        Action::Upload(path) => upload_file(&s, path).await,
        Action::Check => check_library(&s).await,
        Action::Auto(paths) => {
            let next = {
                let uploaded = s.uploaded.clone();
                tokio::task::spawn_blocking(move || {
                    for path in paths {
                        let stamp = fingerprint(&path);
                        if !stamp.is_empty() && !uploaded.contains(&stamp) {
                            return Some(path);
                        }
                    }
                    None
                })
                .await
                .map_err(|e| e.to_string())?
            };
            if let Some(path) = next {
                return upload_file(&s, path).await;
            }
            if s.auto_sync && s.revision.is_some() {
                check_library(&s).await
            } else {
                Ok(Output::Unchanged)
            }
        }
        Action::CatalogImport(items) => {
            let mut acknowledged = Vec::new();
            let mut accepted = 0usize;
            let mut failure = None;
            let mut packed_items: Vec<(usize, String, String, Vec<CatalogImportTrack>)> =
                Vec::with_capacity(items.len());
            for (id, fingerprint, item) in items {
                match split_catalog_track(&item) {
                    Ok(parts) => {
                        let total_size: usize = parts
                            .iter()
                            .map(|p| serde_json::to_vec(p).map(|b| b.len() + 1).unwrap_or(0))
                            .sum();
                        packed_items.push((total_size, id, fingerprint, parts));
                    }
                    Err(error) => {
                        failure = Some(error);
                        break;
                    }
                }
            }
            packed_items.sort_by_key(|(size, _, _, parts)| (parts.len() > 1, *size));
            let padding = packed_items
                .iter()
                .filter_map(|(_, id, fingerprint, parts)| {
                    let mut item = parts.first()?.clone();
                    item.lyrics_text.clear();
                    item.lyrics_tracks.clear();
                    item.lyrics_variants.clear();
                    item.lyrics_provider = None;
                    item.lyrics_sync_type = None;
                    item.lyrics_language = None;
                    item.lyrics_line_count = None;
                    item.lyrics_has_romanization = None;
                    item.lyrics_has_translation = None;
                    Some((id.clone(), fingerprint.clone(), item))
                })
                .collect::<Vec<_>>();
            let max_parts = packed_items
                .iter()
                .map(|(_, _, _, parts)| parts.len())
                .max()
                .unwrap_or(0);
            let mut batches =
                Vec::<(Vec<(String, String, CatalogImportTrack, bool)>, usize)>::new();
            'fragments: for part_index in 0..max_parts {
                for (_, id, fingerprint, parts) in &packed_items {
                    let Some(part) = parts.get(part_index) else {
                        continue;
                    };
                    let size = serde_json::to_vec(part)
                        .map_err(|_| "Помилка каталогу".to_string())?
                        .len()
                        + 1;
                    if size + 32 > 880_000 {
                        failure =
                            Some("Один фрагмент тексту перевищує ліміт пакета каталогу".into());
                        break 'fragments;
                    }
                    let target = batches.iter().position(|(batch, bytes)| {
                        batch.len() < 50
                            && *bytes + size <= 880_000
                            && !batch.iter().any(|(path, _, _, _)| path == id)
                    });
                    let index = target.unwrap_or_else(|| {
                        batches.push((Vec::new(), 32));
                        batches.len() - 1
                    });
                    let batch = &mut batches[index];
                    batch.1 += size;
                    batch.0.push((
                        id.clone(),
                        fingerprint.clone(),
                        part.clone(),
                        part_index + 1 == parts.len(),
                    ));
                }
            }
            for (batch, bytes) in &mut batches {
                for (id, fingerprint, item) in &padding {
                    if batch.len() >= 10 {
                        break;
                    }
                    if batch.iter().any(|(path, _, _, _)| path == id) {
                        continue;
                    }
                    let size = serde_json::to_vec(item)
                        .map_err(|_| "Помилка каталогу".to_string())?
                        .len()
                        + 1;
                    if *bytes + size > 880_000 {
                        continue;
                    }
                    batch.push((id.clone(), fingerprint.clone(), item.clone(), false));
                    *bytes += size;
                }
                if batch.len() < 10 {
                    failure = Some("Для пакета фрагментів потрібно 10 різних пісень".into());
                    break;
                }
            }
            if failure.is_none() {
                for (request_index, (batch, _)) in batches.into_iter().enumerate() {
                    if request_index == 10 {
                        failure =
                            Some("Ліміт 10 пакетів за синхронізацію; решту буде повторено".into());
                        break;
                    }
                    match send_catalog_batch(&s, &batch).await {
                        Ok(()) => {
                            for (id, fingerprint, _, last) in batch {
                                if last {
                                    acknowledged.push((id, fingerprint));
                                    accepted += 1;
                                }
                            }
                        }
                        Err(error) => {
                            failure = Some(error);
                            break;
                        }
                    }
                }
            }
            Ok(Output::CatalogQueued(acknowledged, accepted, failure))
        }
        Action::HistoryBatch(items) => {
            let mut acknowledged = Vec::new();
            let mut accepted = 0usize;
            let mut failure = None;
            let mut packed_items = Vec::with_capacity(items.len());
            for (id, fingerprint, entry) in items {
                let size = serde_json::to_vec(&entry)
                    .map_err(|_| "Помилка пакета історії".to_string())?
                    .len();
                packed_items.push((size, id, fingerprint, entry));
            }
            let batches =
                match pack_batches(packed_items, "Один запис історії перевищує ліміт пакета")
                {
                    Ok(batches) => batches,
                    Err(error) => {
                        failure = Some(error);
                        Vec::new()
                    }
                };
            let mut requests = 0usize;
            if failure.is_none() {
                for (request_index, batch) in batches.into_iter().enumerate() {
                    if request_index == 10 {
                        failure =
                            Some("Ліміт 10 пакетів за синхронізацію; решту буде повторено".into());
                        break;
                    }
                    match send_history_batch(&s, &batch).await {
                        Ok(()) => {
                            requests += 1;
                            for (id, fingerprint, _, _) in batch {
                                acknowledged.push((id, fingerprint));
                                accepted += 1;
                            }
                        }
                        Err(error) => {
                            failure = Some(error);
                            break;
                        }
                    }
                }
                if failure.is_none() && requests == 0 {
                    failure = Some("Очікування ще записів для пакета історії".into());
                }
            }
            Ok(Output::HistoryQueued(acknowledged, accepted, failure))
        }
        Action::AnalysisBatch(items) => {
            let mut acknowledged = Vec::new();
            let mut accepted = 0usize;
            let mut server_model_version = None;
            let mut failure = None;
            let mut packed_items = Vec::with_capacity(items.len());
            for (id, fingerprint, item) in items {
                let size = serde_json::to_vec(&item)
                    .map_err(|_| "Помилка пакета аналізу".to_string())?
                    .len();
                packed_items.push((size, id, fingerprint, item));
            }
            let batches =
                match pack_batches(packed_items, "Одна пісня перевищує ліміт пакета аналізу")
                {
                    Ok(batches) => batches,
                    Err(error) => {
                        failure = Some(error);
                        Vec::new()
                    }
                };
            let mut requests = 0usize;
            if failure.is_none() {
                for (request_index, batch) in batches.into_iter().enumerate() {
                    if request_index == 10 {
                        failure =
                            Some("Ліміт 10 пакетів за синхронізацію; решту буде повторено".into());
                        break;
                    }
                    match send_analysis_batch(&s, &batch).await {
                        Ok(version) => {
                            requests += 1;
                            if let Some(v) = version {
                                server_model_version =
                                    Some(server_model_version.map_or(v, |prev: u32| prev.max(v)));
                            }
                            for (id, fingerprint, _, _) in batch {
                                acknowledged.push((id, fingerprint));
                                accepted += 1;
                            }
                        }
                        Err(error) => {
                            failure = Some(error);
                            break;
                        }
                    }
                }
                if failure.is_none() && requests == 0 {
                    failure = Some("Очікування ще пісень для пакета аналізу".into());
                }
            }
            Ok(Output::AnalysisQueued(
                acknowledged,
                accepted,
                server_model_version,
                failure,
            ))
        }
        Action::FetchMiniModel => {
            let value = request(&s, "model", "GET", None).await?;
            Ok(Output::MiniModel(value))
        }
        Action::Download(file) => {
            {
                tokio::select! {
                    result=download_file(&s,file)=>result,
                    _=async {while !CANCEL_UPLOAD.load(std::sync::atomic::Ordering::Relaxed){tokio::time::sleep(Duration::from_millis(100)).await;}}=>Err("Завантаження скасовано".into())
                }
            }
        }
    }
}
pub(super) fn pack_batches<T>(
    mut items: Vec<(usize, String, String, T)>,
    overflow_error: &str,
) -> Result<Vec<Vec<(String, String, T, bool)>>, String> {
    const MAX_PAYLOAD: usize = 880_000;
    const BASE_OVERHEAD: usize = 32;
    if items
        .iter()
        .any(|(size, ..)| *size + 1 + BASE_OVERHEAD > MAX_PAYLOAD)
    {
        return Err(overflow_error.into());
    }
    items.sort_by_key(|(size, ..)| *size);
    let mut queue = std::collections::VecDeque::from(items);
    let mut batches = Vec::new();
    while queue.len() >= 10 {
        let mut bytes = BASE_OVERHEAD;
        let mut end = 0usize;
        while end < queue.len() && end < 50 && bytes + queue[end].0 + 1 <= MAX_PAYLOAD {
            bytes += queue[end].0 + 1;
            end += 1;
        }
        if end < 10 {
            break;
        }
        let remaining = queue.len() - end;
        if remaining > 0 && remaining < 10 {
            let pull = 10 - remaining;
            if end >= 10 + pull {
                let tail_bytes: usize = queue
                    .iter()
                    .skip(end - pull)
                    .map(|(size, ..)| *size + 1)
                    .sum();
                if BASE_OVERHEAD + tail_bytes <= MAX_PAYLOAD {
                    end -= pull;
                }
            }
        }
        batches.push(
            queue
                .drain(..end)
                .map(|(_, id, fingerprint, item)| (id, fingerprint, item, true))
                .collect(),
        );
    }
    Ok(batches)
}
pub(super) async fn check_library(s: &Session) -> Result<Output, String> {
    let route = match s.revision {
        Some(rev) => format!("library?ifRevision={rev}"),
        None => "library".to_string(),
    };
    let v = request(s, &route, "GET", None).await?;
    if v["unchanged"].as_bool() == Some(true) {
        return Ok(Output::Unchanged);
    }
    let revision = v["revision"].as_u64().ok_or("Відсутня версія бібліотеки")?;
    if Some(revision) == s.revision {
        return Ok(Output::Unchanged);
    }
    let cloud = serde_json::from_value(v["library"].clone())
        .map_err(|_| "Непідтримувана бібліотека".to_string())?;
    Ok(Output::Pulled(revision, cloud, false))
}
pub(super) fn fingerprint(path: &str) -> String {
    use sha1::{Digest, Sha1};
    let Ok(meta) = std::fs::metadata(path) else {
        return String::new();
    };
    if !meta.is_file() {
        return String::new();
    }
    let modified = meta
        .modified()
        .ok()
        .and_then(|v| v.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|v| v.as_millis())
        .unwrap_or(0);
    format!(
        "{:x}",
        Sha1::digest(format!("{path}:{}:{modified}", meta.len()).as_bytes())
    )
}
pub(super) static TRANSFER_DONE: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(super) static TRANSFER_TOTAL: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(super) static CANCEL_UPLOAD: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
pub(crate) fn snapshot(store: &Store) -> Store {
    Store {
        settings: store.settings.clone(),
        tracks: store.tracks.clone(),
        likes: store.likes.clone(),
        playlists: store.playlists.clone(),
        history: store.history.clone(),
        recommendations: store.recommendations.clone(),
        offsets: store.offsets.clone(),
        downloads: store.downloads.clone(),
        library_excluded: store.library_excluded.clone(),
        lyrics_choices: store.lyrics_choices.clone(),
        lyrics_cache: store.lyrics_cache.clone(),
        ..Store::default()
    }
}
