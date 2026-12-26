//! YouTube Music browser connection plus public playlist URL imports.
use crate::{
    library_import::{self as import, ImportedPlaylist},
    services::{now_ms, Store},
    MainWindow,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use slint::ComponentHandle;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, OnceLock, RwLock,
    },
    time::Duration,
};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Connection {
    auto: bool,
    owner: String,
    label: String,
    baselines: BTreeMap<String, String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Sessions {
    youtube: Connection,
}

// Only the connected owner identifier crosses into the Home fetch worker.
// Bump the generation on every connection change so a late response from an
// old account cannot replace the current feed.
static HOME_CONNECTION: OnceLock<RwLock<(u64, Option<String>)>> = OnceLock::new();
pub(crate) fn home_connection() -> (u64, Option<String>) {
    HOME_CONNECTION
        .get_or_init(|| RwLock::new((0, None)))
        .read()
        .map(|value| value.clone())
        .unwrap_or_default()
}

fn set_home_connection(connection: &Connection) {
    if let Ok(mut value) = HOME_CONNECTION
        .get_or_init(|| RwLock::new((0, None)))
        .write()
    {
        value.0 = value.0.wrapping_add(1);
        value.1 = (!connection.owner.is_empty()).then(|| connection.owner.clone());
    }
}

fn save(sessions: &Sessions) -> Result<(), String> {
    let dir = crate::storage::data_dir();
    std::fs::create_dir_all(&dir).map_err(|_| "Не вдалося створити сховище підключень")?;
    let path = dir.join("music-accounts.pending.json");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    use std::io::Write;
    let mut file = options
        .open(&path)
        .map_err(|_| "Не вдалося зберегти підключення")?;
    file.write_all(&serde_json::to_vec(sessions).map_err(|_| "Помилка формату підключення")?)
        .and_then(|_| file.sync_all())
        .map_err(|_| "Не вдалося зберегти підключення")?;
    drop(file);
    std::fs::rename(path, dir.join("music-accounts.json"))
        .map_err(|_| "Не вдалося оновити підключення".into())
}

struct SessionWriter {
    sender: Option<std::sync::mpsc::Sender<Sessions>>,
    errors: std::sync::mpsc::Receiver<String>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl SessionWriter {
    fn new() -> Self {
        let (sender, receiver) = std::sync::mpsc::channel::<Sessions>();
        let (error_tx, errors) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            while let Ok(mut sessions) = receiver.recv() {
                while let Ok(newer) = receiver.try_recv() {
                    sessions = newer;
                }
                if let Err(error) = save(&sessions) {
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
    fn request(&self, sessions: &Sessions) -> Result<(), String> {
        self.sender
            .as_ref()
            .ok_or("Збереження підключень зупинено")?
            .send(sessions.clone())
            .map_err(|_| "Не вдалося зберегти підключення".into())
    }
}
impl Drop for SessionWriter {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// Read the current YTM browser connection and remove the retired Spotify OAuth
/// record from older installations. The account file is rewritten without the
/// old tokens; imported playlists and the Spotify-to-YTM ID cache are separate.
fn load() -> (Sessions, Option<String>) {
    let bytes = match std::fs::read(crate::storage::data_dir().join("music-accounts.json")) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (Sessions::default(), None)
        }
        Err(_) => return (
            Sessions::default(),
            Some(
                "Не вдалося прочитати локальні підключення; перевірте доступ до папки даних Vey."
                    .into(),
            ),
        ),
    };
    let raw: Value =
        match serde_json::from_slice(&bytes) {
            Ok(raw) => raw,
            Err(_) => return (
                Sessions::default(),
                Some(
                    "Не вдалося перевірити локальні підключення; старий файл залишився без змін."
                        .into(),
                ),
            ),
        };
    let had_spotify_account = raw.get("spotify").is_some();
    if had_spotify_account {
        crate::spotify_import::migrate_legacy_matches(&raw);
    }
    let sessions =
        match serde_json::from_value(raw) {
            Ok(sessions) => sessions,
            Err(_) => return (
                Sessions::default(),
                Some(
                    "Формат локальних підключень не підтримується; старий файл залишився без змін."
                        .into(),
                ),
            ),
        };
    if had_spotify_account {
        let status = save(&sessions).err().map(|_| {
            "Не вдалося очистити застарілі дані Spotify з локального сховища. Перевірте доступ до папки даних Vey.".to_owned()
        });
        (sessions, status)
    } else {
        (sessions, None)
    }
}

enum Job {
    Public(String),
}

#[derive(Clone)]
struct Output {
    connection: Connection,
    playlists: Vec<ImportedPlaylist>,
    errors: Vec<String>,
    provider_name: String,
}

enum WorkResult {
    Fetched(Result<Output, String>),
    Prepared {
        original: Output,
        output: Output,
        store: Store,
        store_revision: u64,
        changed: bool,
        imported_count: usize,
        track_count: usize,
    },
}

fn prepare_import(mut store: Store, original: Output, store_revision: u64) -> WorkResult {
    let mut output = original.clone();
    let track_count = output
        .playlists
        .iter()
        .map(|playlist| playlist.tracks.len())
        .sum();
    let mut imported_count = 0;
    let mut changed = false;
    for mut playlist in output.playlists.iter().cloned() {
        import::reuse_legacy_spotify_identity(&store, &mut playlist);
        match import::apply(
            &mut store,
            &playlist,
            output
                .connection
                .baselines
                .get(&playlist.id)
                .map(String::as_str),
        ) {
            Ok(hash) => {
                output.connection.baselines.insert(playlist.id, hash);
                imported_count += 1;
                changed = true;
            }
            Err(error) => output.errors.push(error),
        }
    }
    WorkResult::Prepared {
        original,
        output,
        store,
        store_revision,
        changed,
        imported_count,
        track_count,
    }
}

fn cancelled(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Скасовано".into())
    } else {
        Ok(())
    }
}

async fn work(connection: Connection, job: Job, cancel: Arc<AtomicBool>) -> Result<Output, String> {
    match job {
        Job::Public(link) => {
            let (provider, _) = import::playlist_link(&link)?;
            let provider_name = provider.name().to_owned();
            let playlists = vec![crate::native::import_public_playlist(link).await?];
            cancelled(&cancel)?;
            Ok(Output {
                connection,
                playlists,
                errors: vec![],
                provider_name,
            })
        }
    }
}

/// Connection derived from the saved Vey account. The owner is stable across
/// devices (the account id), and baselines survive as long as it matches.
fn connection_from_session(
    prior: &Connection,
    session: &crate::account::SavedAccountSession,
) -> Connection {
    let owner = session.owner();
    let mut connection = Connection {
        auto: prior.auto,
        owner: owner.clone(),
        label: session.label(),
        ..Connection::default()
    };
    if prior.owner == owner {
        connection.baselines = prior.baselines.clone();
    }
    connection
}

struct ExportState {
    rx: std::sync::mpsc::Receiver<crate::ytm_browser_connect::Event>,
    abort: tokio::task::AbortHandle,
    port: u16,
}

/// Older bookmarklet connections stored their cookie only under the account
/// owner key. Library import/sync reads the cached `ytm-account` key, so copy
/// an existing owner credential there once at startup. Playback itself stays
/// guest-only and never reads this credential.
fn sync_cached_account_cookie(owner: &str) {
    if owner.is_empty() || owner == "ytm-account" {
        return;
    }
    if matches!(crate::secure_store::load("ytm-account"), Ok(Some(_))) {
        return;
    }
    let Ok(Some(header)) = crate::secure_store::load(owner) else {
        return;
    };
    if let Some((cookie, _)) = crate::ytm_session::canonical_cookie(&header) {
        let _ = crate::secure_store::save("ytm-account", &cookie);
    }
}

pub fn install(
    w: &MainWindow,
    get: Rc<dyn Fn() -> Store>,
    apply: Rc<dyn Fn(Store)>,
    store_revision: Rc<dyn Fn() -> u64>,
    runtime: Arc<tokio::runtime::Runtime>,
    on_connection_change: Rc<dyn Fn()>,
) -> slint::Timer {
    struct State {
        sessions: Sessions,
        busy: bool,
        generation: u64,
        cancel: Arc<AtomicBool>,
        next: u64,
        pending_sync: bool,
        task: Option<tokio::task::JoinHandle<()>>,
        /// Deadline while waiting for the Vey device login to finish.
        waiting_login: Option<u64>,
        /// Bookmarklet transfer running in the system browser.
        export: Option<ExportState>,
        /// Import generation that should be pushed to the Vey account once
        /// its playlists are applied.
        push_after_import: Option<u64>,
        /// Tokio runtime for spawning async tasks (e.g., native library import).
        runtime: Arc<tokio::runtime::Runtime>,
        /// Channel for manual cookie import results.
        manual_import_tx: Option<std::sync::mpsc::Sender<Result<crate::ytm_export::Export, String>>>,
        manual_import_rx: Option<std::sync::mpsc::Receiver<Result<crate::ytm_export::Export, String>>>,
    }

    let (sessions, migration_status) = load();
    sync_cached_account_cookie(&sessions.youtube.owner);
    set_home_connection(&sessions.youtube);
    w.set_music_supported(true);
    w.set_music_auto_sync(sessions.youtube.auto);
    w.set_youtube_account(sessions.youtube.label.clone().into());
    if let Some(status) = migration_status {
        w.set_music_status(status.into());
    }
    let (manual_import_tx, manual_import_rx) = std::sync::mpsc::channel();
    let state = Rc::new(RefCell::new(State {
        sessions,
        busy: false,
        generation: 0,
        cancel: Arc::new(AtomicBool::new(false)),
        next: now_ms() + 3000,
        pending_sync: false,
        task: None,
        waiting_login: None,
        export: None,
        push_after_import: None,
        runtime: runtime.clone(),
        manual_import_tx: Some(manual_import_tx),
        manual_import_rx: Some(manual_import_rx),
    }));
    let writer = Rc::new(SessionWriter::new());
    let (tx, rx) = std::sync::mpsc::channel();
    let prepare_tx = tx.clone();
    let prepare = {
        let runtime = runtime.clone();
        Rc::new(move |generation, revision, store, output| {
            let tx = prepare_tx.clone();
            runtime.spawn_blocking(move || {
                let prepared = prepare_import(store, output, revision);
                let _ = tx.send((generation, prepared));
            })
        })
    };
    let send = {
        let runtime = runtime.clone();
        Rc::new(move |generation, connection, job, cancel| {
            let tx = tx.clone();
            runtime.spawn(async move {
                let result = work(connection, job, cancel).await;
                let _ = tx.send((generation, WorkResult::Fetched(result)));
            })
        })
    };
    let weak = w.as_weak();
    let shared = state.clone();
    let timer_state = state.clone();
    let dispatch = send.clone();
    let command_writer = writer.clone();
    let connection_changed = on_connection_change.clone();
    let timer_connection_changed = on_connection_change.clone();
    let command_runtime = runtime.clone();
    w.on_music_command(move |command| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        if command == "select" {
            let auto = shared.borrow().sessions.youtube.auto;
            ui.set_music_auto_sync(auto);
            ui.set_music_status("".into());
            return;
        }
        if command == "cancel" {
            let waiting = {
                let mut state = shared.borrow_mut();
                state.cancel.store(true, Ordering::Relaxed);
                if let Some(task) = state.task.take() {
                    task.abort();
                }
                if let Some(export) = state.export.take() {
                    export.abort.abort();
                }
                state.generation += 1;
                state.busy = false;
                state.pending_sync = false;
                state.waiting_login.take().is_some()
            };
            if waiting {
                ui.invoke_account_command("cancel-login".into());
            }
            ui.set_music_busy(false);
            ui.set_music_status("Скасовано".into());
            return;
        }
        if command == "disconnect" {
            let write_result = {
                let mut state = shared.borrow_mut();
                let owner = state.sessions.youtube.owner.clone();
                state.cancel.store(true, Ordering::Relaxed);
                if let Some(task) = state.task.take() {
                    task.abort();
                }
                if let Some(export) = state.export.take() {
                    export.abort.abort();
                }
                if !owner.is_empty() {
                    let _ = crate::secure_store::delete(&owner);
                }
                if owner != "ytm-account" {
                    let _ = crate::secure_store::delete("ytm-account");
                }
                state.generation += 1;
                state.busy = false;
                state.pending_sync = false;
                state.waiting_login = None;
                state.sessions.youtube = Connection::default();
                set_home_connection(&state.sessions.youtube);
                command_writer.request(&state.sessions)
            };
            ui.set_music_busy(false);
            ui.set_youtube_account("".into());
            connection_changed();
            ui.set_music_status(
                match write_result {
                    Ok(()) => {
                        "YouTube Music відключено. Імпортовані плейлісти збережено.".to_string()
                    }
                    Err(error) => error,
                }
                .into(),
            );
            return;
        }
        if command == "auto" {
            let auto = ui.get_music_auto_sync();
            let write_result = {
                let mut state = shared.borrow_mut();
                state.sessions.youtube.auto = auto;
                state.next = now_ms() + 900000;
                command_writer.request(&state.sessions)
            };
            if let Err(error) = write_result {
                ui.set_music_status(error.into());
            }
            return;
        }
        if command == "open-export" {
            let port = shared.borrow().export.as_ref().map(|export| export.port);
            match port {
                Some(port) => {
                    let _ = crate::native::open_url(&format!("http://127.0.0.1:{port}/"));
                }
                None => ui.set_music_status("Спершу натисніть «Підключити».".into()),
            }
            return;
        }
        if command == "paste-cookie" {
            ui.set_music_status("Вставте заголовок Cookie або cURL запиту music.youtube.com (F12 → Network → запит → Copy → Copy as cURL).".into());
            ui.set_dialog("cookie-paste".into());
            return;
        }
        if command == "connect"
            || command == "connect-ytm"
            || command == "sync"
            || command == "sync-all"
        {
            if command == "connect" && ui.get_connection_provider() != 1 {
                ui.set_music_status("Виберіть YouTube Music, щоб підключити його бібліотеку.".into());
                return;
            }
            let (export_tx, export_rx) = std::sync::mpsc::channel();
            match crate::ytm_browser_connect::start(&command_runtime, export_tx) {
                Ok(started) => {
                    eprintln!("[ytm-connect] listening on 127.0.0.1:{}", started.port);
                    let _ = crate::native::open_url("https://music.youtube.com/");
                    let _ = crate::native::open_url(&format!("http://127.0.0.1:{}/", started.port));
                    let mut state = shared.borrow_mut();
                    if let Some(previous) = state.export.replace(ExportState {
                        rx: export_rx,
                        abort: started.abort,
                        port: started.port,
                    }) {
                        previous.abort.abort();
                    }
                    ui.set_music_status(
                        "У браузері: увійдіть у YouTube Music, встановіть букмарклет Vey і натисніть його на сторінці музики."
                            .into(),
                    );
                }
                Err(error) => ui.set_music_status(error.into()),
            }
            return;
        }
        if command == "save-cookie" {
            let pasted = ui.get_cookie_paste_text().to_string();
            let Some(cookie_text) = crate::ytm_session::normalize_cookie_input(&pasted) else {
                ui.set_music_status("Cookie не містить SAPISID. Скопіюйте заголовок Cookie або cURL запиту music.youtube.com.".into());
                return;
            };
            let cookie_text = crate::ytm_session::canonical_cookie(&cookie_text)
                .map(|(cookie, _)| cookie)
                .unwrap_or(cookie_text);
            // Save the cookie header as the active manual/playback session
            let previous_owner = shared.borrow().sessions.youtube.owner.clone();
            match crate::secure_store::save("ytm-account", &cookie_text) {
                Ok(()) => {
                    if !previous_owner.is_empty() && previous_owner != "ytm-account" {
                        let _ = crate::secure_store::delete(&previous_owner);
                    }
                    // Update the connection with manual credentials
                    let mut state = shared.borrow_mut();
                    state.sessions.youtube = Connection {
                        auto: state.sessions.youtube.auto,
                        owner: "ytm-account".to_string(),
                        label: "YouTube Music (manual)".to_string(),
                        baselines: BTreeMap::new(),
                    };
                    set_home_connection(&state.sessions.youtube);
                    let runtime = state.runtime.clone();
                    let manual_import_tx = state.manual_import_tx.clone();
                    drop(state);
                    ui.set_music_status("Cookie збережено. YouTube Music підключено. Імпорт бібліотеки...".into());
                    ui.set_youtube_account("YouTube Music (manual)".into());
                    connection_changed();
                    ui.set_dialog("connections".into());
                    // Trigger native library import using the saved cookie
                    if let Some(tx) = manual_import_tx {
                        runtime.spawn(async move {
                            let Some(cookie) = crate::secure_store::load("ytm-account").unwrap_or(None) else {
                                let _ = tx.send(Err("No cookie stored".to_string()));
                                return;
                            };
                            match crate::ytm_session::library_payload(&cookie).await {
                                Ok(payload) => {
                                    match crate::ytm_export::parse(&payload) {
                                        Ok(export) => {
                                            let _ = tx.send(Ok(export));
                                        }
                                        Err(error) => {
                                            eprintln!("[ytm-manual] parse error: {error}");
                                            let _ = tx.send(Err(error));
                                        }
                                    }
                                }
                                Err(error) => {
                                    eprintln!("[ytm-manual] library_payload error: {error}");
                                    let _ = tx.send(Err(error));
                                }
                            }
                        });
                    }
                }
                Err(error) => {
                    ui.set_music_status(error.into());
                }
            }
            return;
        }
        if command == "connect-account" {
            if let Some(session) = crate::account::saved_account_session() {
                let (label, auto, write_result) = {
                    let mut state = shared.borrow_mut();
                    state.sessions.youtube =
                        connection_from_session(&state.sessions.youtube, &session);
                    state.waiting_login = None;
                    set_home_connection(&state.sessions.youtube);
                    (
                        state.sessions.youtube.label.clone(),
                        state.sessions.youtube.auto,
                        command_writer.request(&state.sessions),
                    )
                };
                ui.set_youtube_account(label.into());
                ui.set_music_auto_sync(auto);
                connection_changed();
                ui.set_music_status(
                    match write_result {
                        Ok(()) => "YouTube Music підключено до акаунта Vey.".to_string(),
                        Err(error) => error,
                    }
                    .into(),
                );
            } else {
                shared.borrow_mut().waiting_login = Some(now_ms() + 600_000);
                ui.set_music_status("Відкрийте браузер і підтвердьте вхід у акаунт Vey.".into());
                ui.invoke_account_command("browser".into());
            }
            return;
        }
        if command != "import" {
            return;
        }
        if shared.borrow().busy {
            return;
        }
        let link = ui.get_music_link();
        let (job, provider_name) = match import::playlist_link(&link) {
            Ok((provider, _)) => (Job::Public(link.to_string()), provider.name()),
            Err(error) => {
                ui.set_music_status(error.into());
                return;
            }
        };
        let (generation, conn, cancel) = {
            let mut state = shared.borrow_mut();
            if state.busy {
                return;
            }
            state.cancel = Arc::new(AtomicBool::new(false));
            state.busy = true;
            state.generation += 1;
            (
                state.generation,
                state.sessions.youtube.clone(),
                state.cancel.clone(),
            )
        };
        ui.set_music_busy(true);
        ui.set_music_status(format!("{provider_name} · Імпорт…").into());
        let task = dispatch(generation, conn, job, cancel);
        let mut state = shared.borrow_mut();
        if state.generation == generation {
            state.task = Some(task);
        } else {
            task.abort();
        }
    });

    let weak = w.as_weak();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(250),
        move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if let Ok(error) = writer.errors.try_recv() {
                ui.set_music_status(error.into());
            }
            // Bookmarklet transfer from the system browser.
            let mut export_events = Vec::new();
            if let Some(export) = timer_state.borrow().export.as_ref() {
                while let Ok(event) = export.rx.try_recv() {
                    export_events.push(event);
                }
            }
            if !export_events.is_empty() {
                timer_state.borrow_mut().export = None;
            }
            for event in export_events {
                match event {
                    crate::ytm_browser_connect::Event::Failed(error) => {
                        eprintln!("[ytm-connect] failed: {error}");
                        ui.set_music_status(error.into());
                    }
                    crate::ytm_browser_connect::Event::Payload(value) => {
                        eprintln!(
                            "[ytm-connect] payload received: library={} cookies={}",
                            value["library"].as_array().map_or(0, Vec::len),
                            value["cookies"].as_array().map_or(0, Vec::len)
                        );
                        match crate::ytm_export::parse(&value) {
                            Ok(export) => {
                                eprintln!(
                                    "[ytm-connect] identity owner=\"{}\" label=\"{}\" playlists={} pages={}",
                                    export.owner,
                                    export.label,
                                    export.playlists.len(),
                                    export.pages
                                );
                                let debug = serde_json::json!({
                                    "owner": &export.owner,
                                    "label": &export.label,
                                    "pages": export.pages,
                                    "storageKeys": export.storage_keys,
                                    "credentials": match &export.credentials {
                                        crate::ytm_export::Credentials::None => "none".to_string(),
                                        crate::ytm_export::Credentials::Unsupported(names) => names.join(", "),
                                        crate::ytm_export::Credentials::Supported(_) => "sapisid".to_string(),
                                    },
                                    "diagnostics": &export.diagnostics,
                                    "playlists": export.playlists.iter().map(|playlist| serde_json::json!({
                                        "id": playlist.id, "tracks": playlist.tracks.len(),
                                    })).collect::<Vec<_>>(),
                                });
                                let debug_dir = crate::storage::data_dir().join("debug");
                                let _ = std::fs::create_dir_all(&debug_dir);
                                let _ = std::fs::write(
                                    debug_dir.join("ytm-import.json"),
                                    serde_json::to_vec_pretty(&debug).unwrap_or_default(),
                                );
                                let prior = timer_state.borrow().sessions.youtube.clone();
                                let same_owner = prior.owner == export.owner;
                                let mut errors = export.errors.clone();
                                let mut cookie_to_store: Option<String> = None;
                                match &export.credentials {
                                    crate::ytm_export::Credentials::None => {
                                        eprintln!("[ytm-connect] no session cookies visible (HttpOnly)");
                                        errors.push(
                                            "Браузер не передав сесійні cookie (вони HttpOnly), тому постійний вхід не збережено; імпортовано доступні дані."
                                                .into(),
                                        )
                                    }
                                    crate::ytm_export::Credentials::Unsupported(names) => {
                                        eprintln!(
                                            "[ytm-connect] visible auth cookies without SAPISID: {}",
                                            names.join(", ")
                                        );
                                        errors.push(format!(
                                            "Видимі cookie {} недостатні для сесії; імпортовано доступні дані.",
                                            names.join(", ")
                                        ))
                                    }
                                    crate::ytm_export::Credentials::Supported(header) => {
                                        cookie_to_store = Some(header.clone());
                                    }
                                }
                                if !prior.owner.is_empty() && !same_owner {
                                    let _ = crate::secure_store::delete(&prior.owner);
                                    if prior.owner != "ytm-account" {
                                        let _ = crate::secure_store::delete("ytm-account");
                                    }
                                }
                                if let Some(header) = cookie_to_store {
                                    eprintln!(
                                        "[ytm-connect] SAPISID visible; storing the cookie header in the OS credential store"
                                    );
                                    // Keep the owner copy for reconnect bookkeeping and
                                    // the cached `ytm-account` copy used by library
                                    // import/sync. Playback stays guest-only.
                                    let saved = crate::secure_store::save(&export.owner, &header)
                                        .and_then(|()| {
                                            crate::secure_store::save("ytm-account", &header)
                                        });
                                    match saved {
                                        Ok(()) => errors.push(
                                            "Сесійні cookie збережено в системному сховищі облікових даних."
                                                .into(),
                                        ),
                                        Err(error) => errors.push(error),
                                    }
                                }
                                let connection = Connection {
                                    auto: prior.auto,
                                    owner: export.owner.clone(),
                                    label: export.label.clone(),
                                    baselines: if same_owner {
                                        prior.baselines.clone()
                                    } else {
                                        BTreeMap::new()
                                    },
                                };
                                timer_state.borrow_mut().sessions.youtube = connection.clone();
                                let output = Output {
                                    connection,
                                    playlists: export.playlists,
                                    errors,
                                    provider_name: "YouTube Music".into(),
                                };
                                let revision = store_revision();
                                let store = get();
                                let generation = {
                                    let mut state = timer_state.borrow_mut();
                                    state.generation += 1;
                                    state.busy = true;
                                    state.push_after_import = Some(state.generation);
                                    state.generation
                                };
                                let task = prepare(generation, revision, store, output);
                                {
                                    let mut state = timer_state.borrow_mut();
                                    if state.generation == generation {
                                        state.task = Some(task);
                                    } else {
                                        task.abort();
                                    }
                                }
                                ui.set_music_busy(true);
                                ui.set_music_status(
                                    format!(
                                        "Імпорт акаунта YouTube Music · сторінок: {} · сховище: {}…",
                                        export.pages, export.storage_keys
                                    )
                                    .into(),
                                );
                            }
                            Err(error) => ui.set_music_status(error.into()),
                        }
                    }
                }
            }
            // Finish the browser-approved Vey login: the account module writes
            // the session, and this timer turns it into the music connection.
            if let Some(deadline) = timer_state.borrow().waiting_login {
                if let Some(session) = crate::account::saved_account_session() {
                    let (label, write_result) = {
                        let mut state = timer_state.borrow_mut();
                        state.sessions.youtube =
                            connection_from_session(&state.sessions.youtube, &session);
                        state.waiting_login = None;
                        set_home_connection(&state.sessions.youtube);
                        (
                            state.sessions.youtube.label.clone(),
                            writer.request(&state.sessions),
                        )
                    };
                    ui.set_youtube_account(label.into());
                    timer_connection_changed();
                    ui.set_music_status(
                        match write_result {
                            Ok(()) => "YouTube Music підключено до акаунта Vey.".to_string(),
                            Err(error) => error,
                        }
                        .into(),
                    );
                } else if now_ms() >= deadline {
                    timer_state.borrow_mut().waiting_login = None;
                    ui.set_music_status("Час входу минув. Спробуйте підключити ще раз.".into());
                }
            }
            // Check for manual cookie import results
            let manual_import_result = {
                let state = timer_state.borrow();
                state.manual_import_rx.as_ref().and_then(|rx| rx.try_recv().ok())
            };
            if let Some(export_result) = manual_import_result {
                match export_result {
                    Ok(export) => {
                        eprintln!(
                            "[ytm-manual] identity owner=\"{}\" label=\"{}\" playlists={} pages={}",
                            export.owner,
                            export.label,
                            export.playlists.len(),
                            export.pages
                        );
                        let playlist_count = export.playlists.len();
                        let output_errors = export.errors.clone();
                        let prior_owner = timer_state.borrow().sessions.youtube.owner.clone();
                        if !prior_owner.is_empty()
                            && prior_owner != "ytm-account"
                            && prior_owner != export.owner
                        {
                            let _ = crate::secure_store::delete(&prior_owner);
                        }
                        let output = Output {
                            connection: Connection {
                                auto: true,
                                owner: export.owner.clone(),
                                label: export.label.clone(),
                                baselines: BTreeMap::new(),
                            },
                            playlists: export.playlists,
                            errors: output_errors,
                            provider_name: "YouTube Music".into(),
                        };
                        let rev = store_revision();
                        let store = get();
                        let generation = {
                            let mut state = timer_state.borrow_mut();
                            state.generation += 1;
                            state.busy = true;
                            state.push_after_import = Some(state.generation);
                            state.generation
                        };
                        let task = prepare(generation, rev, store, output);
                        let mut state = timer_state.borrow_mut();
                        if state.generation == generation {
                            state.task = Some(task);
                        } else {
                            task.abort();
                        }
                        ui.set_music_busy(true);
                        ui.set_music_status(
                            format!(
                                "Імпорт акаунта YouTube Music (manual) · плейлістів: {playlist_count}…"
                            )
                            .into(),
                        );
                    }
                    Err(error) => {
                        ui.set_music_busy(false);
                        ui.set_music_status(format!("Помилка імпорту: {error}").into());
                    }
                }
            }
            while let Ok((generation, result)) = rx.try_recv() {
                if generation != timer_state.borrow().generation {
                    continue;
                }
                match result {
                    WorkResult::Fetched(Err(error)) => {
                        {
                            let mut state = timer_state.borrow_mut();
                            if generation != state.generation {
                                continue;
                            }
                            state.busy = false;
                            state.task = None;
                        }
                        ui.set_music_busy(false);
                        ui.set_music_status(error.into());
                    }
                    WorkResult::Fetched(Ok(mut output)) => {
                        let rev = store_revision();
                        let store = get();
                        {
                            let state = timer_state.borrow();
                            if generation != state.generation {
                                continue;
                            }
                            if output.connection.owner == state.sessions.youtube.owner
                                && output.connection.baselines.is_empty()
                            {
                                output.connection.baselines =
                                    state.sessions.youtube.baselines.clone();
                            }
                        }
                        let task = prepare(generation, rev, store, output);
                        let mut state = timer_state.borrow_mut();
                        if generation == state.generation {
                            state.task = Some(task);
                        } else {
                            task.abort();
                        }
                    }
                    WorkResult::Prepared {
                        original,
                        mut output,
                        store,
                        store_revision: base_revision,
                        changed,
                        imported_count,
                        track_count,
                    } => {
                        let rev = store_revision();
                        if rev != base_revision {
                            // Rebase the same fetched playlists on the latest store.
                            // Never replace edits made while preparation was running.
                            let latest = get();
                            let task = prepare(generation, rev, latest, original);
                            let mut state = timer_state.borrow_mut();
                            if generation == state.generation {
                                state.task = Some(task);
                            } else {
                                task.abort();
                            }
                            continue;
                        }
                        let (write_result, label, auto, push) = {
                            let mut state = timer_state.borrow_mut();
                            if generation != state.generation {
                                continue;
                            }
                            state.busy = false;
                            state.task = None;
                            if state.sessions.youtube.owner == output.connection.owner
                                || state.sessions.youtube.owner.is_empty()
                                || state.sessions.youtube.owner == "ytm-account"
                            {
                                state.sessions.youtube = output.connection;
                            }
                            set_home_connection(&state.sessions.youtube);
                            let push = (state.push_after_import == Some(generation)).then(|| {
                                state.push_after_import = None;
                            });
                            let write_result = writer.request(&state.sessions);
                            (
                                write_result,
                                state.sessions.youtube.label.clone(),
                                state.sessions.youtube.auto,
                                push.is_some(),
                            )
                        };
                        ui.set_music_busy(false);
                        if changed {
                            apply(store);
                        }
                        if push && crate::account::saved_account_session().is_some() {
                            ui.invoke_account_command("push".into());
                        }
                        eprintln!(
                            "[music-import] {}: playlists={imported_count} tracks={track_count} changed={changed}",
                            output.provider_name
                        );
                        if let Err(error) = write_result {
                            output.errors.push(error);
                        }
                        ui.set_youtube_account(label.into());
                        ui.set_music_auto_sync(auto);
                        let provider_name = output.provider_name;
                        let message = if !output.errors.is_empty() {
                            format!(
                                "{provider_name} · імпортовано плейлістів: {imported_count}. {}",
                                output.errors.join(" · ")
                            )
                        } else if imported_count > 0 {
                            format!("{provider_name} · імпортовано плейлістів: {imported_count}; треків: {track_count}.")
                        } else {
                            format!("{provider_name} · нових плейлістів немає.")
                        };
                        ui.set_music_status(message.chars().take(2000).collect::<String>().into());
                    }
                }
            }
            let refresh = {
                let mut state = timer_state.borrow_mut();
                if !state.busy && now_ms() >= state.next {
                    state.next = now_ms() + 900_000;
                    state.pending_sync = state.sessions.youtube.auto;
                }
                if !state.busy && state.pending_sync {
                    state.pending_sync = false;
                    !state.sessions.youtube.owner.is_empty()
                        && crate::account::saved_account_session().is_some()
                } else {
                    false
                }
            };
            if refresh {
                timer_connection_changed();
            }
        },
    );
    timer
}

pub(crate) fn current_connection() -> Option<(String, String, BTreeMap<String, String>)> {
    let (sessions, _) = load();
    if sessions.youtube.owner.is_empty() {
        None
    } else {
        Some((
            sessions.youtube.owner.clone(),
            sessions.youtube.label.clone(),
            sessions.youtube.baselines.clone(),
        ))
    }
}

/// Apply a cloud-synced derived connection: set it only when none exists
/// locally or the owner matches; baselines merge as a union with LOCAL
/// entries taking precedence. Returns true when local state changed.
pub(crate) fn apply_synced_connection(
    owner: &str,
    label: Option<&str>,
    synced_baselines: &BTreeMap<String, String>,
) -> bool {
    if owner.trim().is_empty() {
        return false;
    }
    let (mut sessions, _) = load();
    let local = &mut sessions.youtube;
    let mut changed = false;
    if local.owner.is_empty() {
        local.owner = owner.to_string();
        local.label = label.unwrap_or_default().to_string();
        changed = true;
    } else if local.owner != owner {
        return false;
    } else if local.label.is_empty() {
        if let Some(label) = label.filter(|value| !value.is_empty()) {
            local.label = label.to_string();
            changed = true;
        }
    }
    for (key, value) in synced_baselines {
        if !local.baselines.contains_key(key) {
            local.baselines.insert(key.clone(), value.clone());
            changed = true;
        }
    }
    if changed {
        set_home_connection(local);
        save(&sessions).is_ok()
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::Track;

    #[test]
    fn playlist_preparation_can_rebase_on_newer_library_without_losing_edits() {
        let source = Output {
            connection: Connection::default(),
            playlists: vec![ImportedPlaylist {
                id: "youtube-fixture".into(),
                name: "Imported".into(),
                tracks: vec![Track {
                    path: "yt://abcdefghijk".into(),
                    title: "Song".into(),
                    ..Default::default()
                }],
            }],
            errors: Vec::new(),
            provider_name: "YouTube Music".into(),
        };
        let WorkResult::Prepared {
            original,
            store: first,
            changed,
            imported_count,
            store_revision,
            ..
        } = prepare_import(Store::default(), source, 1)
        else {
            panic!("prepared output expected")
        };
        assert!(changed);
        assert_eq!((imported_count, store_revision), (1, 1));
        assert_eq!(first.playlists.len(), 1);
        let local = Track {
            path: "C:/Music/new.flac".into(),
            title: "New local song".into(),
            ..Default::default()
        };
        let newer = Store {
            tracks: vec![local.clone()],
            ..Default::default()
        };
        let WorkResult::Prepared {
            store: rebased,
            changed,
            store_revision,
            ..
        } = prepare_import(newer, original, 2)
        else {
            panic!("prepared output expected")
        };
        assert!(changed);
        assert_eq!(store_revision, 2);
        assert!(rebased.tracks.iter().any(|track| track.path == local.path));
        assert_eq!(rebased.playlists[0].tracks, ["yt://abcdefghijk"]);
    }
}
