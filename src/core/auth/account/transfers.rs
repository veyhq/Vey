use super::*;
pub(super) fn load_session() -> Session {
    #[cfg(not(target_arch = "wasm32"))]
    let text =
        std::fs::read_to_string(crate::storage::data_dir().join("account-session.json")).ok();
    #[cfg(target_arch = "wasm32")]
    let text = web_sys::window()
        .and_then(|w| w.session_storage().ok().flatten())
        .and_then(|s| s.get_item("vey.account.session").ok().flatten());
    if let Some(session) = text.and_then(|s| serde_json::from_str::<Session>(&s).ok()) {
        return session;
    }
    #[cfg(target_arch = "wasm32")]
    {
        // Website GUI stores the raw token in localStorage; adopt it with the
        // current origin as the API base so the web player shares the session.
        if let Some(token) = web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|s| s.get_item("vey_account_token").ok().flatten())
            .filter(|value| !value.trim().is_empty())
        {
            let api = web_sys::window()
                .and_then(|w| w.location().origin().ok())
                .filter(|value| !value.is_empty() && value != "null")
                .unwrap_or_else(|| "https://vey.superstilist.workers.dev".to_string());
            return Session {
                token,
                api,
                ..Session::default()
            };
        }
    }
    Session::default()
}
pub(super) fn save_session(s: &Session) -> Result<(), String> {
    let text = serde_json::to_string(s).map_err(|_| "Не вдалося зберегти сесію".to_string())?;
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::io::Write;
        let dir = crate::storage::data_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("account-session.pending.json");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut f = options.open(&path).map_err(|e| e.to_string())?;
        f.write_all(text.as_bytes())
            .and_then(|_| f.sync_all())
            .map_err(|e| e.to_string())?;
        std::fs::rename(path, dir.join("account-session.json")).map_err(|e| e.to_string())?;
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = web_sys::window().and_then(|w| w.session_storage().ok().flatten()) {
        storage
            .set_item("vey.account.session", &text)
            .map_err(|_| "Не вдалося зберегти сесію".to_string())?;
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        // Keep the website GUI in sync: raw token under its well-known key.
        let _ = storage.set_item("vey_account_token", &s.token);
    }
    Ok(())
}

// Account writes are ordered and coalesced on one worker; filesystem sync must
// never stall playback. Closing the app flushes the last queued state.
#[cfg(not(target_arch = "wasm32"))]
pub(super) struct SessionWriter {
    pub(super) sender: Option<std::sync::mpsc::Sender<Session>>,
    pub(super) errors: std::sync::mpsc::Receiver<String>,
    pub(super) worker: Option<std::thread::JoinHandle<()>>,
}
#[cfg(not(target_arch = "wasm32"))]
impl SessionWriter {
    pub(super) fn new() -> Self {
        let (sender, receiver) = std::sync::mpsc::channel::<Session>();
        let (error_tx, errors) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            while let Ok(mut session) = receiver.recv() {
                while let Ok(newer) = receiver.try_recv() {
                    session = newer;
                }
                if let Err(error) = save_session(&session) {
                    let _ = error_tx.send(error);
                }
            }
        });
        Self {
            sender: Some(sender),
            errors,
            worker: Some(worker),
        }
    }
    pub(super) fn request(&self, session: &Session) -> Result<(), String> {
        self.sender
            .as_ref()
            .ok_or("Збереження сесії зупинено")?
            .send(session.clone())
            .map_err(|_| "Не вдалося зберегти сесію".into())
    }
    pub(super) fn take_error(&self) -> Option<String> {
        self.errors.try_recv().ok()
    }
}
#[cfg(not(target_arch = "wasm32"))]
impl Drop for SessionWriter {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
#[cfg(target_arch = "wasm32")]
pub(super) struct SessionWriter;
#[cfg(target_arch = "wasm32")]
impl SessionWriter {
    pub(super) fn new() -> Self {
        Self
    }
    pub(super) fn request(&self, session: &Session) -> Result<(), String> {
        save_session(session)
    }
    pub(super) fn take_error(&self) -> Option<String> {
        None
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn upload_file(s: &Session, path: String) -> Result<Output, String> {
    let api = base(&s.api)?;
    let read_path = path.clone();
    let (file, len, name, fingerprint) = tokio::task::spawn_blocking(move || {
        let file = std::fs::File::open(&read_path)
            .map_err(|_| "Не вдалося відкрити аудіофайл".to_string())?;
        let meta = file.metadata().map_err(|e| e.to_string())?;
        if !meta.is_file() || meta.len() == 0 || meta.len() > 512 * 1024 * 1024 {
            return Err("Потрібен аудіофайл розміром до 512 MiB".into());
        }
        let name = std::path::Path::new(&read_path)
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or("Некоректне ім’я файлу")?
            .to_string();
        let fingerprint = fingerprint(&read_path);
        Ok::<_, String>((file, meta.len(), name, fingerprint))
    })
    .await
    .map_err(|e| e.to_string())??;
    if s.uploaded.contains(&fingerprint) {
        return Err("Цю версію файлу вже збережено у хмарі".into());
    }
    TRANSFER_DONE.store(0, std::sync::atomic::Ordering::Relaxed);
    TRANSFER_TOTAL.store(len as usize, std::sync::atomic::Ordering::Relaxed);
    let start = request(s, "uploads", "POST", Some(json!({"name":name,"size":len}))).await?;
    let id = start["id"]
        .as_str()
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 128
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
        .ok_or("Відсутній ID завантаження")?
        .to_string();
    let part_size = start["part_size"]
        .as_u64()
        .filter(|v| *v == 5 * 1024 * 1024)
        .ok_or("Непідтримуваний розмір частини")? as usize;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|e| e.to_string())?;
    let result = async {
        let mut file = file;
        let mut remaining = len;
        let mut part = 1;
        while remaining > 0 {
            if CANCEL_UPLOAD.load(std::sync::atomic::Ordering::Relaxed) {
                return Err("Завантаження скасовано".to_string());
            }
            let count = remaining.min(part_size as u64) as usize;
            let (next_file, buffer) = tokio::task::spawn_blocking(move || {
                use std::io::Read;
                let mut buffer = vec![0u8; count];
                file.read_exact(&mut buffer)
                    .map_err(|_| "Читання аудіо перервано".to_string())?;
                Ok::<_, String>((file, buffer))
            })
            .await
            .map_err(|e| e.to_string())??;
            file = next_file;
            let response = client
                .put(format!("{api}/vey/uploads/{id}/parts/{part}"))
                .bearer_auth(&s.token)
                .header("Content-Type", "application/octet-stream")
                .body(buffer)
                .send()
                .await
                .map_err(|e| e.without_url().to_string())?;
            if !response.status().is_success() {
                return Err(format!("Частину файлу відхилено ({})", response.status()));
            }
            remaining -= count as u64;
            TRANSFER_DONE.store(
                (len - remaining) as usize,
                std::sync::atomic::Ordering::Relaxed,
            );
            part += 1;
        }
        let value = request(
            s,
            &format!("uploads/{id}/complete"),
            "POST",
            Some(json!({})),
        )
        .await?;
        serde_json::from_value::<FileInfo>(value).map_err(|_| "Некоректні дані файлу".to_string())
    }
    .await;
    if result.is_err() {
        let _ = request(s, &format!("files/{id}"), "DELETE", None).await;
    }
    Ok(Output::Uploaded(result?, path, fingerprint))
}
#[cfg(target_arch = "wasm32")]
pub(super) async fn upload_file(s: &Session, path: String) -> Result<Output, String> {
    let api = base(&s.api)?;
    let value = wasm_bindgen_futures::JsFuture::from(browser_upload(&api, &s.token, &path))
        .await
        .map_err(|e| {
            e.as_string()
                .unwrap_or_else(|| "Завантаження не вдалося".into())
        })?;
    let file: FileInfo = serde_json::from_str(&value.as_string().unwrap_or_default())
        .map_err(|_| "Некоректні дані файлу".to_string())?;
    Ok(Output::Uploaded(file, path.clone(), path))
}
#[cfg(not(target_arch = "wasm32"))]
pub(super) struct PartialFile(Option<std::path::PathBuf>);
#[cfg(not(target_arch = "wasm32"))]
impl Drop for PartialFile {
    fn drop(&mut self) {
        let Some(path) = self.0.take() else {
            return;
        };
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn_blocking(move || {
                let _ = std::fs::remove_file(path);
            });
        } else {
            let _ = std::fs::remove_file(path);
        }
    }
}
pub(super) async fn download_file(s: &Session, file: FileInfo) -> Result<Output, String> {
    if file.id.len() != 36 || !file.id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return Err("Некоректний файл".into());
    }
    let api = base(&s.api)?;
    #[cfg(not(target_arch = "wasm32"))]
    {
        use sha1::{Digest, Sha1};
        if file.size > 512 * 1024 * 1024 {
            return Err("Файл завеликий".to_string());
        }
        let scope = format!("{:x}", Sha1::digest(format!("{api}:{}", s.id).as_bytes()));
        let dir = crate::storage::data_dir().join("cloud-audio").join(scope);
        let ext = std::path::Path::new(&file.name)
            .extension()
            .and_then(|v| v.to_str())
            .filter(|s| s.len() <= 8 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
            .unwrap_or("audio");
        let path = dir.join(format!("{}.{}", file.id, ext));
        let pending = path.with_extension("pending");
        let mut cleanup = PartialFile(Some(pending.clone()));
        TRANSFER_DONE.store(0, std::sync::atomic::Ordering::Relaxed);
        TRANSFER_TOTAL.store(file.size as usize, std::sync::atomic::Ordering::Relaxed);
        let result: Result<String, String> = async {
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(300))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|e| e.to_string())?;
            let mut response = client
                .get(format!("{api}/vey/files/{}", file.id))
                .bearer_auth(&s.token)
                .send()
                .await
                .map_err(|e| e.without_url().to_string())?
                .error_for_status()
                .map_err(|e| e.without_url().to_string())?;
            let mut output = tokio::task::spawn_blocking({
                let dir = dir.clone();
                let pending = pending.clone();
                move || {
                    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                    let mut options = std::fs::OpenOptions::new();
                    options.write(true).create(true).truncate(true);
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::OpenOptionsExt;
                        options.mode(0o600);
                    }
                    options.open(&pending).map_err(|e| e.to_string())
                }
            })
            .await
            .map_err(|e| e.to_string())??;
            let mut received = 0;
            while let Some(chunk) = response
                .chunk()
                .await
                .map_err(|_| "Завантаження перервано".to_string())?
            {
                received += chunk.len() as u64;
                TRANSFER_DONE.store(received as usize, std::sync::atomic::Ordering::Relaxed);
                if received > file.size {
                    return Err("Невірний розмір файлу".into());
                }
                output = tokio::task::spawn_blocking(move || {
                    use std::io::Write;
                    output.write_all(&chunk).map_err(|e| e.to_string())?;
                    Ok::<_, String>(output)
                })
                .await
                .map_err(|e| e.to_string())??;
            }
            if received != file.size {
                return Err("Неповний аудіофайл".into());
            }
            let pending_path = pending.clone();
            let final_path = path.clone();
            tokio::task::spawn_blocking(move || {
                output.sync_all().map_err(|e| e.to_string())?;
                drop(output);
                std::fs::rename(&pending_path, &final_path).map_err(|e| e.to_string())
            })
            .await
            .map_err(|e| e.to_string())??;
            Ok(path.to_string_lossy().to_string())
        }
        .await;
        if result.is_err() {
            let pending_path = pending.clone();
            let _ = tokio::task::spawn_blocking(move || std::fs::remove_file(&pending_path)).await;
        }
        cleanup.0 = None;
        Ok(Output::Downloaded(file, result?))
    }
    #[cfg(target_arch = "wasm32")]
    {
        wasm_bindgen_futures::JsFuture::from(browser_download(&api, &s.token, &file.id))
            .await
            .map_err(|e| {
                e.as_string()
                    .unwrap_or_else(|| "Завантаження не вдалося".into())
            })?;
        let key = format!("cloud://{}", file.id);
        Ok(Output::Downloaded(file, key))
    }
}

pub(super) fn add_file(store: &mut Store, file: &FileInfo, path: String, source: Option<&str>) {
    let key = format!("cloud://{}", file.id);
    let mut track = source
        .or(Some(key.as_str()))
        .and_then(|old| store.tracks.iter().find(|t| t.path == old).cloned())
        .unwrap_or_default();
    track.path = key.clone();
    track.video_id = None;
    track.clip_video_id = None;
    if track.title.is_empty() {
        track.title = file.name.clone();
    }
    if let Some(old) = source {
        store.tracks.retain(|t| t.path != old);
        if store.likes.remove(old) {
            store.likes.insert(key.clone());
        }
        for p in &mut store.playlists {
            for t in &mut p.tracks {
                if t == old {
                    *t = key.clone();
                }
            }
        }
        for h in &mut store.history {
            if h.track.path == old {
                h.track = track.clone();
            }
        }
        if let Some(choice) = store.lyrics_choices.remove(old) {
            store.lyrics_choices.insert(key.clone(), choice);
        }
        if let Some(offset) = store.offsets.remove(old) {
            store.offsets.insert(key.clone(), offset);
        }
    }
    store.tracks.retain(|t| t.path != key);
    store.tracks.push(track);
    store.downloads.insert(key, path);
}
