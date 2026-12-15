use super::*;
pub(super) fn qr_image(uri: &str) -> Option<slint::Image> {
    use qrcode::{Color, EcLevel, QrCode};
    let qr = QrCode::with_error_correction_level(uri.as_bytes(), EcLevel::M).ok()?;
    let modules = qr.width();
    let quiet = 4usize;
    let scale = 4usize;
    let side = (modules + quiet * 2) * scale;
    let mut rgba = vec![255u8; side * side * 4];
    for y in 0..modules {
        for x in 0..modules {
            if qr[(x, y)] == Color::Dark {
                for dy in 0..scale {
                    for dx in 0..scale {
                        let at = (((y + quiet) * scale + dy) * side + (x + quiet) * scale + dx) * 4;
                        rgba[at..at + 3].fill(0);
                    }
                }
            }
        }
    }
    Some(slint::Image::from_rgba8(slint::SharedPixelBuffer::<
        slint::Rgba8Pixel,
    >::clone_from_slice(
        &rgba, side as u32, side as u32
    )))
}
pub(super) fn clear_device_ui(ui: &MainWindow) {
    ui.set_account_verification_url("".into());
    ui.set_account_verification_page("".into());
    ui.set_account_user_code("".into());
    ui.set_account_seconds_left(0);
    ui.set_account_qr(slint::Image::default());
}
pub(super) fn clear_profile_ui(ui: &MainWindow) {
    ui.set_account_nickname("".into());
    ui.set_account_bio("".into());
    ui.set_account_discord("".into());
    ui.set_account_created_at("".into());
    ui.set_account_avatar(slint::Image::default());
}
pub(super) fn apply_profile(session: &mut Session, value: &Value) {
    if let Some(id) = value["id"].as_str() {
        session.id = id.to_owned();
    }
    session.email = value["email"].as_str().unwrap_or_default().to_owned();
    session.name = value["display_name"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    session.nickname = value["nickname"].as_str().unwrap_or_default().to_owned();
    session.bio = value["bio"].as_str().unwrap_or_default().to_owned();
    session.discord = value["discord"].as_str().unwrap_or_default().to_owned();
    session.avatar_url = value["avatar_url"].as_str().unwrap_or_default().to_owned();
    session.share_listening_history = value["share_listening_history"].as_bool().unwrap_or(false);
    session.created_at = value["created_at"].as_str().unwrap_or_default().to_owned();
}
pub(super) fn sync_profile_ui(ui: &MainWindow, session: &Session) {
    ui.set_account_share_history(session.share_listening_history);
    ui.set_account_email(session.email.clone().into());
    ui.set_account_name(session.name.clone().into());
    ui.set_account_nickname(session.nickname.clone().into());
    ui.set_account_bio(session.bio.clone().into());
    ui.set_account_discord(session.discord.clone().into());
    ui.set_account_created_at(session.created_at.clone().into());
}
pub(super) fn set_avatar_image(ui: &MainWindow, image: Option<image::RgbaImage>) {
    let image = image
        .map(|pixels| {
            slint::Image::from_rgba8(
                slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                    pixels.as_raw(),
                    pixels.width(),
                    pixels.height(),
                ),
            )
        })
        .unwrap_or_default();
    ui.set_account_avatar(image);
}

pub fn install(
    w: &MainWindow,
    get: Rc<dyn Fn() -> Store>,
    apply: Rc<dyn Fn(Store)>,
    #[cfg(not(target_arch = "wasm32"))] store_revision: Rc<dyn Fn() -> u64>,
    #[cfg(not(target_arch = "wasm32"))] runtime: std::sync::Arc<tokio::runtime::Runtime>,
) -> slint::Timer {
    struct State {
        session: Session,
        active: bool,
        generation: u64,
        last_snapshot: String,
        device: Option<(String, u64)>,
        open_browser: bool,
        files: Vec<FileInfo>,
        next_poll: u64,
        poll_interval: u64,
        next_sync: u64,
        sync_interval: u64,
        next_ui: u64,
        verified: bool,
        locals: Vec<String>,
        #[cfg(not(target_arch = "wasm32"))]
        last_checked_revision: u64,
        #[cfg(not(target_arch = "wasm32"))]
        match_attempts: BTreeMap<String, u64>,
        #[cfg(not(target_arch = "wasm32"))]
        match_generation: Option<u64>,
    }
    let mut session = load_session();
    if session.api.is_empty()
        || session.api == "https://vey.superstilist.workers.dev"
        || session.api == "https://blueberry-melody.superstilist.workers.dev"
    {
        session.api = "https://vey.superstilist.workers.dev".into();
        session.auto_sync = true;
    }
    if session.expires_at < crate::services::now_ms() {
        session.token.clear();
        session.revision = None;
    }
    w.set_account_api(session.api.clone().into());
    w.set_account_email(session.email.clone().into());
    w.set_account_name(session.name.clone().into());
    w.set_account_nickname(session.nickname.clone().into());
    w.set_account_bio(session.bio.clone().into());
    w.set_account_discord(session.discord.clone().into());
    w.set_account_created_at(session.created_at.clone().into());
    w.set_account_avatar(slint::Image::default());
    w.set_account_current_password("".into());
    w.set_account_new_password("".into());
    w.set_account_signed_in(!session.token.is_empty());
    w.set_account_premium(session.premium);
    w.set_account_auto_sync(session.auto_sync);
    w.set_account_auto_upload(session.auto_upload);
    w.set_account_share_history(session.share_listening_history);
    let state = Rc::new(RefCell::new(State {
        session,
        active: false,
        generation: 0,
        last_snapshot: String::new(),
        device: None,
        open_browser: true,
        files: vec![],
        next_poll: 0,
        poll_interval: 5000,
        next_sync: crate::services::now_ms() + 3000,
        sync_interval: 60_000,
        next_ui: 0,
        verified: false,
        locals: Vec::new(),
        #[cfg(not(target_arch = "wasm32"))]
        last_checked_revision: u64::MAX,
        #[cfg(not(target_arch = "wasm32"))]
        match_attempts: BTreeMap::new(),
        #[cfg(not(target_arch = "wasm32"))]
        match_generation: None,
    }));
    let session_writer = Rc::new(SessionWriter::new());
    let (tx, rx) = std::sync::mpsc::channel::<(u64, Result<Output, String>)>();
    let dispatch: Rc<dyn Fn(u64, Session, Action)> = {
        let tx = tx.clone();
        #[cfg(not(target_arch = "wasm32"))]
        let runtime = runtime.clone();
        Rc::new(move |generation, s, action| {
            let tx = tx.clone();
            let transfer = matches!(
                &action,
                Action::Upload(_) | Action::Auto(_) | Action::Download(_) | Action::UploadAvatar(_)
            );
            #[cfg(not(target_arch = "wasm32"))]
            runtime.spawn(async move {
                let result = work(s, action).await;
                if transfer {
                    TRANSFER_TOTAL.store(0, std::sync::atomic::Ordering::Relaxed);
                }
                let _ = tx.send((generation, result));
            });
            #[cfg(target_arch = "wasm32")]
            wasm_bindgen_futures::spawn_local(async move {
                let result = work(s, action).await;
                if transfer {
                    TRANSFER_TOTAL.store(0, std::sync::atomic::Ordering::Relaxed);
                }
                let _ = tx.send((generation, result));
            });
        })
    };
    let start: Rc<dyn Fn(&MainWindow, Action)> = {
        let state = state.clone();
        let dispatch = dispatch.clone();
        Rc::new(move |ui, action| {
            let (generation, session) = {
                let mut a = state.borrow_mut();
                if a.active {
                    return;
                }
                a.active = true;
                (a.generation, a.session.clone())
            };
            ui.set_account_busy(true);
            ui.set_account_status("З’єднання…".into());
            dispatch(generation, session, action);
        })
    };
    {
        let weak = w.as_weak();
        let state = state.clone();
        let start = start.clone();
        let get = get.clone();
        let dispatch = dispatch.clone();
        let session_writer = session_writer.clone();
        let tx = tx.clone();
        #[cfg(not(target_arch = "wasm32"))]
        let runtime = runtime.clone();
        w.on_account_command(move |command| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let command = command.as_str();
            if command == "share-history" {
                let desired = ui.get_account_share_history();
                let ready = {
                    let mut current = state.borrow_mut();
                    if current.session.token.is_empty() || current.active {
                        Err(current.session.share_listening_history)
                    } else {
                        current.session.share_listening_history = desired;
                        current.active = true;
                        Ok((current.session.clone(), current.generation))
                    }
                };
                let (session, generation) = match ready {
                    Ok(values) => values,
                    Err(share) => {
                        ui.set_account_share_history(share);
                        return;
                    }
                };
                ui.set_account_busy(true);
                let enabled = session.share_listening_history;
                let prior = !enabled;
                let tx = tx.clone();
                #[cfg(not(target_arch = "wasm32"))]
                runtime.spawn(async move {
                    let result = work(session, Action::SetHistoryPrivacy(enabled)).await;
                    let result = result.map_err(|error| format!("{error}\nPRIOR:{prior}"));
                    let _ = tx.send((generation, result));
                });
                #[cfg(target_arch = "wasm32")]
                wasm_bindgen_futures::spawn_local(async move {
                    let result = work(session, Action::SetHistoryPrivacy(enabled)).await;
                    let result = result.map_err(|error| format!("{error}\nPRIOR:{prior}"));
                    let _ = tx.send((generation, result));
                });
                return;
            }
            if command == "website" {
                let url = ui.get_account_verification_url().to_string();
                if !url.is_empty() {
                    open_page(&url);
                }
                return;
            }
            if command == "cancel-login" {
                {
                    let mut a = state.borrow_mut();
                    a.generation += 1;
                    a.device = None;
                    a.active = false;
                }
                ui.set_account_busy(false);
                clear_device_ui(&ui);
                ui.set_account_status("Вхід скасовано".into());
                close_login_page();
                return;
            }
            if command == "cancel" {
                CANCEL_UPLOAD.store(true, std::sync::atomic::Ordering::Relaxed);
                #[cfg(target_arch = "wasm32")]
                browser_cancel();
                ui.set_account_auto_upload(false);
                ui.set_account_status("Скасування завантаження…".into());
                return;
            }
            if state.borrow().active {
                return;
            }
            #[cfg(target_arch = "wasm32")]
            if command == "upload-avatar" {
                let promise = browser_pick_avatar();
                let (session, generation) = {
                    let mut a = state.borrow_mut();
                    a.active = true;
                    (a.session.clone(), a.generation)
                };
                ui.set_account_busy(true);
                ui.set_account_status("Виберіть зображення для аватара".into());
                let tx = tx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let result = async {
                        let value = wasm_bindgen_futures::JsFuture::from(promise)
                            .await
                            .map_err(|e| {
                                e.as_string().unwrap_or_else(|| {
                                    "Не вдалося відкрити вибір зображення".into()
                                })
                            })?;
                        if value.is_null() || value.is_undefined() {
                            return Ok(Output::Unchanged);
                        }
                        let bytes = js_sys::Uint8Array::new(&value).to_vec();
                        if bytes.is_empty() {
                            return Ok(Output::Unchanged);
                        }
                        work(session, Action::UploadAvatar(bytes)).await
                    }
                    .await;
                    let _ = tx.send((generation, result));
                });
                return;
            }
            if command == "logout" {
                let (old, new_session, generation) = {
                    let mut a = state.borrow_mut();
                    let old = a.session.clone();
                    let generation = a.generation;
                    a.generation += 1;
                    a.session = Session {
                        api: old.api.clone(),
                        email: old.email.clone(),
                        ..Session::default()
                    };
                    a.device = None;
                    a.files.clear();
                    a.last_snapshot.clear();
                    (old, a.session.clone(), generation)
                };
                ui.set_account_signed_in(false);
                ui.set_account_premium(false);
                ui.set_account_auto_upload(false);
                ui.set_account_avatar(slint::Image::default());
                ui.set_account_nickname("".into());
                ui.set_account_bio("".into());
                ui.set_account_discord("".into());
                ui.set_account_created_at("".into());
                ui.set_account_current_password("".into());
                ui.set_account_new_password("".into());
                clear_device_ui(&ui);
                ui.set_account_cloud_files(slint::ModelRc::default());
                ui.set_account_status("Ви вийшли з акаунта".into());
                let _ = session_writer.request(&new_session);
                dispatch(generation, old, Action::Logout);
                return;
            }
            if matches!(command, "login" | "register" | "device" | "qr") {
                let url = match base(&ui.get_account_api()) {
                    Ok(v) => v,
                    Err(e) => {
                        ui.set_account_status(e.into());
                        return;
                    }
                };
                let auto_sync = ui.get_account_auto_sync();
                {
                    let mut a = state.borrow_mut();
                    a.generation += 1;
                    a.session = Session {
                        api: url,
                        auto_sync,
                        ..Session::default()
                    };
                    a.last_snapshot.clear();
                    a.device = None;
                    a.open_browser = command == "device";
                    a.files.clear();
                }
                ui.set_account_cloud_files(slint::ModelRc::default());
                ui.set_account_signed_in(false);
                ui.set_account_premium(false);
                ui.set_account_auto_upload(false);
                clear_device_ui(&ui);
            }
            let action = match command {
                "login" | "register" => {
                    let email = ui.get_account_email().to_string();
                    let password = ui.get_account_password().to_string();
                    let name = ui.get_account_name().to_string();
                    ui.set_account_password("".into());
                    Action::Login {
                        email,
                        password,
                        name,
                        register: command == "register",
                    }
                }
                "device" => {
                    if !prepare_login_page() {
                        ui.set_account_status(
                            "Дозвольте відкриття вікна входу або скористайтеся посиланням нижче."
                                .into(),
                        );
                    }
                    Action::Device
                }
                "qr" => Action::Device,
                "logout" => Action::Logout,
                "refresh" => Action::Account,
                "save-profile" => {
                    let email = ui.get_account_email().to_string();
                    let name = ui.get_account_name().to_string();
                    let nickname = ui.get_account_nickname().to_string();
                    let bio = ui.get_account_bio().to_string();
                    let discord = ui.get_account_discord().to_string();
                    let current_password = ui.get_account_current_password().to_string();
                    ui.set_account_current_password("".into());
                    Action::SaveProfile {
                        email,
                        name,
                        nickname,
                        bio,
                        discord,
                        current_password,
                    }
                }
                "change-password" => {
                    let current_password = ui.get_account_current_password().to_string();
                    let new_password = ui.get_account_new_password().to_string();
                    if current_password.is_empty() || new_password.len() < 10 {
                        ui.set_account_status(
                            "Вкажіть поточний пароль і новий пароль від 10 символів".into(),
                        );
                        return;
                    }
                    ui.set_account_current_password("".into());
                    ui.set_account_new_password("".into());
                    Action::ChangePassword {
                        current_password,
                        new_password,
                    }
                }
                #[cfg(not(target_arch = "wasm32"))]
                "upload-avatar" => {
                    let Some(path) = crate::dialogs::FileDialog::new()
                        .add_filter("Image", &["png", "jpg", "jpeg", "webp"])
                        .pick_file()
                    else {
                        return;
                    };
                    Action::UploadAvatar(path.to_string_lossy().into_owned())
                }
                "delete-avatar" => Action::DeleteAvatar,
                "files" => Action::Files,
                "push" => Action::PreparePush(get(), ui.get_account_auto_upload()),
                "pull" => Action::Pull,
                "upload" => {
                    if !state.borrow().session.premium {
                        ui.set_account_status(
                            "Потрібне запрошення Premium для тестувальника або розробника".into(),
                        );
                        return;
                    }
                    let idx = ui.get_account_local_index().max(0) as usize;
                    let path = state.borrow().locals.get(idx).cloned();
                    let Some(path) = path else {
                        ui.set_account_status("Спершу додайте локальну пісню до бібліотеки".into());
                        return;
                    };
                    Action::Upload(path)
                }
                "download" => {
                    let idx = ui.get_account_cloud_index().max(0) as usize;
                    let file = state.borrow().files.get(idx).cloned();
                    let Some(file) = file else {
                        return;
                    };
                    Action::Download(file)
                }
                _ => return,
            };
            CANCEL_UPLOAD.store(false, std::sync::atomic::Ordering::Relaxed);
            start(&ui, action);
        });
    }
    let weak = w.as_weak();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(100),
        move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if let Some(error) = session_writer.take_error() {
                ui.set_account_status(error.into());
            }
            #[cfg(not(target_arch = "wasm32"))]
            let _timing = crate::player_debug::begin_span(&ui, "account_timer_callback");
            let total = TRANSFER_TOTAL.load(std::sync::atomic::Ordering::Relaxed);
            if total > 0 {
                let sent = TRANSFER_DONE.load(std::sync::atomic::Ordering::Relaxed);
                let pct = (sent as u64).saturating_mul(100) / (total as u64);
                ui.set_account_status(format!("Завантаження аудіо · {pct}%").into());
            }
            while let Ok((generation, result)) = rx.try_recv() {
                let (stale, is_local_match) = {
                    let mut a = state.borrow_mut();
                    #[cfg(not(target_arch = "wasm32"))]
                    let is_local_match = matches!(&result, Ok(Output::LocalMatched(..)));
                    #[cfg(target_arch = "wasm32")]
                    let is_local_match = false;
                    #[cfg(not(target_arch = "wasm32"))]
                    if is_local_match && a.match_generation == Some(generation) {
                        a.match_generation = None;
                    }
                    if generation != a.generation {
                        (true, is_local_match)
                    } else {
                        if !is_local_match {
                            a.active = false;
                        }
                        (false, is_local_match)
                    }
                };
                if stale {
                    continue;
                }
                if !is_local_match {
                    ui.set_account_busy(false);
                }
                match result {
                    Ok(Output::PreparedPush(cloud)) => {
                        let (gen, sess) = {
                            let mut a = state.borrow_mut();
                            a.active = true;
                            (a.generation, a.session.clone())
                        };
                        ui.set_account_busy(true);
                        dispatch(gen, sess, Action::Push(cloud));
                        continue;
                    }
                    Ok(Output::PreparedInitialSnapshot(snapshot, auto_upload)) => {
                        let mut a = state.borrow_mut();
                        if a.session.revision.is_none()
                            && a.last_snapshot.is_empty()
                            && a.session.auto_upload == auto_upload
                        {
                            a.last_snapshot = snapshot;
                        }
                        continue;
                    }
                    Ok(Output::Prepared(action, auto_sync, auto_upload, revision)) => {
                        let to_dispatch = {
                            let mut a = state.borrow_mut();
                            if a.session.auto_sync == auto_sync
                                && a.session.auto_upload == auto_upload
                                && a.session.revision == revision
                            {
                                if let Some(action) = action {
                                    #[cfg(not(target_arch = "wasm32"))]
                                    if matches!(&*action, Action::MatchLocal(_)) {
                                        if a.match_generation != Some(a.generation) {
                                            a.match_generation = Some(a.generation);
                                            Some((a.generation, a.session.clone(), *action, false))
                                        } else {
                                            None
                                        }
                                    } else {
                                        a.active = true;
                                        Some((a.generation, a.session.clone(), *action, true))
                                    }
                                    #[cfg(target_arch = "wasm32")]
                                    {
                                        a.active = true;
                                        Some((a.generation, a.session.clone(), *action, true))
                                    }
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        };
                        if let Some((gen, sess, action, set_busy)) = to_dispatch {
                            if set_busy {
                                CANCEL_UPLOAD.store(false, std::sync::atomic::Ordering::Relaxed);
                                ui.set_account_busy(true);
                            }
                            dispatch(gen, sess, action);
                        }
                        continue;
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    Ok(Output::PreparedRestore {
                        store_revision: original,
                        cloud_revision,
                        prior_revision,
                        auto_sync,
                        prior_auto_upload,
                        auto_upload,
                        restored,
                    }) => {
                        let current_rev = store_revision();
                        let ready = {
                            let mut a = state.borrow_mut();
                            if current_rev != original
                                || a.session.revision != prior_revision
                                || a.session.auto_sync != auto_sync
                                || a.session.auto_upload != prior_auto_upload
                                || restored.is_none()
                            {
                                a.session.auto_sync = false;
                                None
                            } else if let Some((store, snapshot)) = restored {
                                a.session.revision = Some(cloud_revision);
                                a.session.auto_upload = auto_upload;
                                a.last_snapshot = snapshot;
                                Some(store)
                            } else {
                                None
                            }
                        };
                        if let Some(store) = ready {
                            ui.set_account_auto_upload(auto_upload);
                            apply(store);
                            ui.set_account_status("Бібліотеку й налаштування відновлено".into());
                        } else {
                            ui.set_account_auto_sync(false);
                            ui.set_account_status("Дані змінилися під час відновлення. Виберіть зберегти або відновити бібліотеку.".into());
                        }
                    }
                    Ok(Output::Privacy(enabled)) => {
                        state.borrow_mut().session.share_listening_history = enabled;
                        ui.set_account_share_history(enabled);
                        ui.set_account_status(
                            if enabled {
                                "Історія Blueberry відкрита у публічному профілі"
                            } else {
                                "Історія Blueberry приватна"
                            }
                            .into(),
                        );
                    }
                    Ok(Output::Unchanged) => {
                        let mut a = state.borrow_mut();
                        a.sync_interval = (a.sync_interval.saturating_mul(2)).min(300_000);
                        a.next_sync = crate::services::now_ms() + a.sync_interval;
                    }
                    Ok(Output::Session(s)) => {
                        let (email, name, premium, share) = {
                            let mut a = state.borrow_mut();
                            a.verified = false;
                            a.sync_interval = 60_000;
                            a.session = s;
                            a.device = None;
                            a.last_snapshot.clear();
                            (
                                a.session.email.clone(),
                                a.session.name.clone(),
                                a.session.premium,
                                a.session.share_listening_history,
                            )
                        };
                        ui.set_account_email(email.into());
                        ui.set_account_name(name.into());
                        clear_profile_ui(&ui);
                        ui.set_account_signed_in(true);
                        ui.set_account_premium(premium);
                        ui.set_account_share_history(share);
                        clear_device_ui(&ui);
                        close_login_page();
                        ui.set_account_status("Вхід виконано. Збережіть дані пристрою або відновіть хмарну бібліотеку.".into());
                    }
                    Ok(Output::Pushed(revision, sent)) => {
                        {
                            let mut a = state.borrow_mut();
                            a.sync_interval = 60_000;
                            a.next_sync = crate::services::now_ms() + a.sync_interval;
                            a.session.revision = Some(revision);
                            a.last_snapshot = sent;
                        }
                        ui.set_account_status("Бібліотеку збережено у хмарі".into());
                    }
                    Ok(Output::CatalogQueued(items, count, failure)) => {
                        {
                            let mut a = state.borrow_mut();
                            a.session.catalog_uploaded.extend(items);
                            if failure.is_some() {
                                a.sync_interval = 120_000;
                                a.next_sync = crate::services::now_ms() + a.sync_interval;
                            } else {
                                a.sync_interval = 60_000;
                            }
                        }
                        ui.set_account_status(
                            match failure {
                                Some(error) => format!("До черги Blueberry додано {count}; решту буде повторено автоматично ({error})"),
                                None => format!("До черги Blueberry додано {count} треків"),
                            }
                            .into(),
                        );
                    }
                    Ok(Output::AnalysisQueued(items, count, model_version, failure)) => {
                        {
                            let mut a = state.borrow_mut();
                            a.session.analysis_uploaded.extend(items);
                            if let Some(version) = model_version {
                                a.session.server_model_version =
                                    a.session.server_model_version.max(version);
                            }
                            if failure.is_some() {
                                a.sync_interval = 120_000;
                                a.next_sync = crate::services::now_ms() + a.sync_interval;
                            } else {
                                a.sync_interval = 60_000;
                                if model_version.is_some() {
                                    a.next_sync = 0;
                                }
                            }
                        }
                        ui.set_account_status(
                            match failure {
                                Some(error) => format!("Пакет аналізу Blueberry не завершено: {error}"),
                                None => format!("Пакет аналізу Blueberry: {count} пісень"),
                            }
                            .into(),
                        );
                    }
                    Ok(Output::MiniModel(value)) => {
                        let mut store = get();
                        if let Some(version) = apply_mini_model(&mut store, &value) {
                            {
                                let mut a = state.borrow_mut();
                                a.session.server_model_version =
                                    a.session.server_model_version.max(version);
                            }
                            apply(store);
                            ui.set_account_status(
                                format!("Оновлено міні-модель рекомендацій (v{version})").into(),
                            );
                        }
                    }
                    Ok(Output::HistoryQueued(items, count, failure)) => {
                        {
                            let mut a = state.borrow_mut();
                            a.session.history_uploaded.extend(items);
                            if failure.is_some() {
                                a.sync_interval = 120_000;
                                a.next_sync = crate::services::now_ms() + a.sync_interval;
                            } else {
                                a.sync_interval = 60_000;
                            }
                        }
                        ui.set_account_status(
                            match failure {
                                Some(error) => format!("Історію Blueberry не синхронізовано повністю: {error}"),
                                None => format!("Історію Blueberry оновлено: {count} записів"),
                            }
                            .into(),
                        );
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    Ok(Output::LocalMatched(source, matched, retry_ms)) => {
                        let auto_sync = {
                            let mut a = state.borrow_mut();
                            if let Some(key) = local_catalog_track(&source) {
                                a.match_attempts
                                    .insert(key.path, crate::services::now_ms() + retry_ms);
                            }
                            a.session.auto_sync
                        };
                        if let Some(matched) =
                            matched.filter(|_| auto_sync && ui.get_account_auto_sync())
                        {
                            let mut store = get();
                            let local_key = local_catalog_track(&source).map(|local| local.path);
                            let source_norm = crate::services::normalize_path(&source.path);
                            let mut updated = false;
                            let apply_match = |track: &mut Track| {
                                track.video_id = matched.video_id.clone();
                                if track.album.trim().is_empty()
                                    && !matched.album.trim().is_empty()
                                {
                                    track.album = matched.album.clone();
                                }
                                if track.thumbnail_url.is_empty()
                                    && !matched.thumbnail_url.is_empty()
                                {
                                    track.thumbnail_url = matched.thumbnail_url.clone();
                                }
                                track.catalog_metadata = Some(crate::services::CatalogMetadata {
                                    title: matched.title.clone(),
                                    artist: matched.artist.clone(),
                                    album: matched.album.clone(),
                                    duration_secs: matched.duration_secs,
                                    thumbnail_url: matched.thumbnail_url.clone(),
                                    local_source_key: local_key.clone(),
                                });
                                if track.clip_video_id.is_none() {
                                    track.clip_video_id = matched.clip_video_id.clone();
                                }
                            };
                            for track in &mut store.tracks {
                                if crate::services::normalize_path(&track.path) == source_norm
                                    && crate::services::track_video_id(track).is_none()
                                    && crate::services::same_track_identity(track, &source)
                                {
                                    apply_match(track);
                                    updated = true;
                                }
                            }
                            for entry in &mut store.history {
                                if crate::services::normalize_path(&entry.track.path) == source_norm
                                    && crate::services::track_video_id(&entry.track).is_none()
                                    && crate::services::same_track_identity(&entry.track, &source)
                                {
                                    apply_match(&mut entry.track);
                                    updated = true;
                                }
                            }
                            if updated {
                                if let Some(id) = matched.video_id.as_deref() {
                                    store
                                        .downloads
                                        .entry(format!("yt://{id}"))
                                        .or_insert_with(|| source.path.clone());
                                }
                                store.migrate_identities();
                                apply(store);
                            }
                        }
                    }
                    Ok(Output::Pulled(revision, cloud, force)) => {
                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            let store = get();
                            let current_rev = store_revision();
                            let (gen, sess, action) = {
                                let mut a = state.borrow_mut();
                                let action = Action::PrepareRestore {
                                    store,
                                    cloud,
                                    cloud_revision: revision,
                                    store_revision: current_rev,
                                    last_snapshot: a.last_snapshot.clone(),
                                    force,
                                };
                                a.active = true;
                                (a.generation, a.session.clone(), action)
                            };
                            ui.set_account_busy(true);
                            dispatch(gen, sess, action);
                            continue;
                        }
                        #[cfg(target_arch = "wasm32")]
                        {
                            let current_snapshot = serde_json::to_string(&CloudLibrary::capture(
                                &get(),
                                ui.get_account_auto_upload(),
                            ))
                            .unwrap_or_default();
                            let conflict_session = {
                                let mut a = state.borrow_mut();
                                if !force && a.last_snapshot != current_snapshot {
                                    a.session.auto_sync = false;
                                    Some(a.session.clone())
                                } else {
                                    None
                                }
                            };
                            if let Some(sess) = conflict_session {
                                ui.set_account_auto_sync(false);
                                ui.set_account_status("Дані змінилися на обох пристроях. Виберіть зберегти або відновити бібліотеку.".into());
                                let _ = session_writer.request(&sess);
                                continue;
                            }
                            let auto_upload = cloud.auto_upload;
                            let mut store = get();
                            cloud.restore(&mut store);
                            apply(store);
                            let (auto_sync, stored_auto_upload) = {
                                let mut a = state.borrow_mut();
                                a.session.revision = Some(revision);
                                a.session.auto_upload = auto_upload;
                                (a.session.auto_sync, a.session.auto_upload)
                            };
                            let next_snapshot = if revision == 0 && auto_sync {
                                String::new()
                            } else {
                                serde_json::to_string(&CloudLibrary::capture(
                                    &get(),
                                    stored_auto_upload,
                                ))
                                .unwrap_or_default()
                            };
                            state.borrow_mut().last_snapshot = next_snapshot;
                            ui.set_account_auto_upload(auto_upload);
                            ui.set_account_status("Бібліотеку й налаштування відновлено".into());
                        }
                    }
                    Ok(Output::Account(value, avatar)) => {
                        let (sess, need_snapshot) = {
                            let mut a = state.borrow_mut();
                            a.verified = true;
                            a.session.premium = value["premium"].as_bool().unwrap_or(false);
                            a.session.share_listening_history =
                                value["share_listening_history"].as_bool().unwrap_or(false);
                            if let Some(version) =
                                value["mini_model_version"].as_u64().and_then(|v| u32::try_from(v).ok())
                            {
                                a.session.server_model_version =
                                    a.session.server_model_version.max(version);
                            }
                            apply_profile(&mut a.session, &value);
                            let need_snapshot =
                                a.session.revision.is_none() && a.last_snapshot.is_empty();
                            (a.session.clone(), need_snapshot)
                        };
                        sync_profile_ui(&ui, &sess);
                        set_avatar_image(&ui, avatar);
                        ui.set_account_premium(sess.premium);
                        ui.set_account_status(
                            if sess.premium {
                                "Premium · доступ розробника або тестувальника"
                            } else {
                                "Базовий акаунт · синхронізація налаштувань, улюбленого та історії"
                            }
                            .into(),
                        );
                        if need_snapshot {
                            let store = get();
                            let to_dispatch = {
                                let mut a = state.borrow_mut();
                                if a.session.revision.is_none()
                                    && a.last_snapshot.is_empty()
                                    && !a.active
                                {
                                    a.active = true;
                                    let action = Action::PrepareInitialSnapshot(
                                        store,
                                        a.session.auto_upload,
                                    );
                                    Some((a.generation, a.session.clone(), action))
                                } else {
                                    None
                                }
                            };
                            if let Some((gen, sess, action)) = to_dispatch {
                                dispatch(gen, sess, action);
                            }
                        }
                    }
                    Ok(Output::Profile(value)) => {
                        let sess = {
                            let mut a = state.borrow_mut();
                            apply_profile(&mut a.session, &value);
                            a.session.clone()
                        };
                        sync_profile_ui(&ui, &sess);
                        ui.set_account_status("Дані акаунта збережено".into());
                    }
                    Ok(Output::Avatar(value, avatar)) => {
                        let sess = {
                            let mut a = state.borrow_mut();
                            apply_profile(&mut a.session, &value);
                            a.session.clone()
                        };
                        sync_profile_ui(&ui, &sess);
                        set_avatar_image(&ui, avatar);
                        ui.set_account_status("Аватар оновлено".into());
                    }
                    Ok(Output::Password) => {
                        ui.set_account_current_password("".into());
                        ui.set_account_new_password("".into());
                        ui.set_account_status("Пароль змінено. Інші Vey-сесії завершено".into());
                    }
                    Ok(Output::Files(files)) => {
                        let labels: Vec<slint::SharedString> = files
                            .iter()
                            .map(|f| format!("{} · {:.1} MiB", f.name, f.size as f64 / 1048576.).into())
                            .collect();
                        state.borrow_mut().files = files;
                        ui.set_account_cloud_files(Rc::new(slint::VecModel::from(labels)).into());
                        ui.set_account_status("Хмарні файли оновлено".into());
                    }
                    Ok(Output::Device(value)) => {
                        let parsed = (
                            value["device_code"].as_str(),
                            value
                                .get("verification_uri_complete")
                                .or_else(|| value.get("verification_uri"))
                                .and_then(Value::as_str),
                            value["user_code"].as_str(),
                        );
                        if let (Some(code), Some(uri), Some(public_code)) = parsed {
                            let trusted = {
                                let a = state.borrow();
                                reqwest::Url::parse(uri)
                                    .ok()
                                    .zip(reqwest::Url::parse(&a.session.api).ok())
                                    .is_some_and(|(u, b)| {
                                        u.origin() == b.origin()
                                            && u.username().is_empty()
                                            && u.password().is_none()
                                    })
                            };
                            if trusted
                                && public_code.len() == 8
                                && public_code.bytes().all(|b| b.is_ascii_hexdigit())
                            {
                                let lifetime = value["expires_in"].as_u64().unwrap_or(600).clamp(1, 600);
                                let open_browser = {
                                    let mut a = state.borrow_mut();
                                    a.device = Some((
                                        code.into(),
                                        crate::services::now_ms() + lifetime * 1000,
                                    ));
                                    a.poll_interval =
                                        value["interval"].as_u64().unwrap_or(5).max(5) * 1000;
                                    a.next_poll = 0;
                                    a.open_browser
                                };
                                ui.set_account_user_code(
                                    format!("{} {}", &public_code[..4], &public_code[4..]).into(),
                                );
                                ui.set_account_seconds_left(lifetime as i32);
                                ui.set_account_verification_page(
                                    value["verification_uri"].as_str().unwrap_or_default().into(),
                                );
                                ui.set_account_qr(qr_image(uri).unwrap_or_default());
                                ui.set_account_verification_url(uri.into());
                                if open_browser {
                                    open_page(uri);
                                }
                                ui.set_account_status("Порівняй код і підтвердь вхід у своєму акаунті Vey.".into());
                            } else {
                                clear_device_ui(&ui);
                                close_login_page();
                                ui.set_account_status("Сервер повернув некоректний код входу".into());
                            }
                        } else {
                            clear_device_ui(&ui);
                            close_login_page();
                            ui.set_account_status("Не вдалося створити код входу".into());
                        }
                    }
                    Ok(Output::Pending(extra)) => {
                        let mut a = state.borrow_mut();
                        a.poll_interval += extra;
                        a.next_poll = crate::services::now_ms() + a.poll_interval;
                    }
                    Ok(Output::Logout) => {
                        {
                            let mut a = state.borrow_mut();
                            a.generation += 1;
                            a.session = Session {
                                api: a.session.api.clone(),
                                email: a.session.email.clone(),
                                ..Session::default()
                            };
                            a.files.clear();
                            a.device = None;
                        }
                        ui.set_account_signed_in(false);
                        ui.set_account_premium(false);
                        ui.set_account_auto_upload(false);
                        ui.set_account_share_history(false);
                        clear_profile_ui(&ui);
                        ui.set_account_status("Ви вийшли з акаунта".into());
                    }
                    Ok(Output::Uploaded(file, path, fingerprint)) => {
                        {
                            let mut a = state.borrow_mut();
                            a.session.uploaded.insert(fingerprint);
                            a.files.push(file.clone());
                        }
                        let mut store = get();
                        add_file(&mut store, &file, path.clone(), Some(&path));
                        apply(store);
                        ui.set_account_status("Аудіофайл збережено у приватній хмарі".into());
                    }
                    Ok(Output::Downloaded(file, path)) => {
                        let mut store = get();
                        add_file(&mut store, &file, path, None);
                        apply(store);
                        ui.set_account_status("Пісню додано до бібліотеки пристрою".into());
                    }
                    Err(error) => {
                        let (token_empty, expired, conflict) = {
                            let mut a = state.borrow_mut();
                            if let Some((_, prior)) = error.rsplit_once("\nPRIOR:") {
                                a.session.share_listening_history = prior == "true";
                            }
                            let expired = error.lines().next().unwrap_or(&error)
                                == "Сесія завершилася. Увійдіть знову.";
                            if expired {
                                a.session.token.clear();
                                a.session.revision = None;
                                a.files.clear();
                            }
                            let conflict = a.session.revision.is_some()
                                && (error.contains("Library changed on another device")
                                    || error.contains("Conflict"));
                            if conflict {
                                a.session.auto_sync = false;
                            }
                            (a.session.token.is_empty(), expired, conflict)
                        };
                        if error.rsplit_once("\nPRIOR:").is_some() {
                            let share = state.borrow().session.share_listening_history;
                            ui.set_account_share_history(share);
                        }
                        if token_empty {
                            close_login_page();
                            clear_device_ui(&ui);
                        }
                        if expired {
                            ui.set_account_signed_in(false);
                            ui.set_account_premium(false);
                            ui.set_account_share_history(false);
                            ui.set_account_cloud_files(slint::ModelRc::default());
                            clear_profile_ui(&ui);
                        }
                        ui.set_account_status(error.lines().next().unwrap_or(&error).into());
                        if conflict {
                            ui.set_account_auto_sync(false);
                        }
                    }
                }
                let sess = state.borrow().session.clone();
                if let Err(error) = session_writer.request(&sess) {
                    ui.set_account_status(error.into());
                }
            }
            let now = crate::services::now_ms();
            let auto_sync_ui = ui.get_account_auto_sync();
            let auto_upload_ui = ui.get_account_auto_upload();
            let (changed_session, device_seconds, expired, poll_action, showing_early) = {
                let mut a = state.borrow_mut();
                let changed = a.session.auto_sync != auto_sync_ui
                    || a.session.auto_upload != auto_upload_ui;
                a.session.auto_sync = auto_sync_ui;
                a.session.auto_upload = auto_upload_ui;
                let changed_session = changed.then(|| a.session.clone());
                let (device_seconds, expired) = if let Some((_, expires)) = a.device.as_ref() {
                    let secs = ((expires.saturating_sub(now) + 999) / 1000) as i32;
                    if now >= *expires {
                        a.generation += 1;
                        a.active = false;
                        a.device = None;
                        (Some(secs), true)
                    } else {
                        (Some(secs), false)
                    }
                } else {
                    (None, false)
                };
                if expired {
                    (changed_session, device_seconds, true, None, false)
                } else if a.active {
                    (changed_session, device_seconds, false, None, true)
                } else if let Some((code, _)) = a.device.clone() {
                    let poll = if now >= a.next_poll {
                        a.next_poll = now + a.poll_interval;
                        a.active = true;
                        Some((a.generation, a.session.clone(), code))
                    } else {
                        None
                    };
                    (changed_session, device_seconds, false, poll, true)
                } else {
                    (changed_session, device_seconds, false, None, false)
                }
            };
            if let Some(sess) = changed_session {
                let _ = session_writer.request(&sess);
            }
            if let Some(secs) = device_seconds {
                ui.set_account_seconds_left(secs);
            }
            if expired {
                ui.set_account_busy(false);
                clear_device_ui(&ui);
                close_login_page();
                ui.set_account_status("Код входу застарів. Почніть знову.".into());
                return;
            }
            if let Some((gen, sess, code)) = poll_action {
                ui.set_account_busy(true);
                dispatch(gen, sess, Action::Poll(code));
                return;
            }
            if showing_early {
                return;
            }
            let showing = (ui.get_active_view() == "settings" || ui.get_dialog() == "settings")
                && ui.get_settings_section() == "account";
            {
                let mut a = state.borrow_mut();
                if now < a.next_sync && now < a.next_ui {
                    return;
                }
                if !showing && a.session.token.is_empty() {
                    a.next_ui = now + 10_000;
                    return;
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            let current_rev = store_revision();
            let (check_due, update_locals, need_prepare) = {
                let mut a = state.borrow_mut();
                let check_due = !a.session.token.is_empty() && now >= a.next_sync;
                #[cfg(not(target_arch = "wasm32"))]
                let store_changed = current_rev != a.last_checked_revision;
                #[cfg(target_arch = "wasm32")]
                let store_changed = true;
                if !showing && !check_due && !store_changed {
                    a.next_ui = now + 10_000;
                    return;
                }
                let update_locals = showing && now >= a.next_ui;
                let need_prepare =
                    !a.session.token.is_empty() && (check_due || store_changed || !a.verified);
                (check_due, update_locals, need_prepare)
            };
            if !update_locals && !need_prepare {
                return;
            }
            let store = get();
            if update_locals {
                let locals: Vec<String> = store
                    .tracks
                    .iter()
                    .filter(|t| !cloud_key(&t.path))
                    .map(|t| t.path.clone())
                    .collect();
                let names: Vec<slint::SharedString> = store
                    .tracks
                    .iter()
                    .filter(|t| !cloud_key(&t.path))
                    .map(|t| slint::SharedString::from(t.title.clone()))
                    .collect();
                {
                    let mut a = state.borrow_mut();
                    a.next_ui = now + 5000;
                    a.locals = locals;
                }
                let model = ui.get_account_local_files();
                if model.row_count() != names.len()
                    || names
                        .iter()
                        .enumerate()
                        .any(|(i, n)| model.row_data(i).as_ref() != Some(n))
                {
                    ui.set_account_local_files(Rc::new(slint::VecModel::from(names)).into());
                }
            }
            if need_prepare {
                let to_dispatch = {
                    let mut a = state.borrow_mut();
                    if a.active || a.session.token.is_empty() {
                        None
                    } else {
                        if check_due {
                            a.next_sync = now + a.sync_interval;
                        }
                        if !showing {
                            a.next_ui = now + 10_000;
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            a.last_checked_revision = current_rev;
                        }
                        let action = Action::Prepare {
                            store,
                            last_snapshot: a.last_snapshot.clone(),
                            verified: a.verified,
                            check_due,
                            #[cfg(not(target_arch = "wasm32"))]
                            match_attempts: a.match_attempts.clone(),
                            #[cfg(not(target_arch = "wasm32"))]
                            match_busy: a.match_generation == Some(a.generation),
                        };
                        a.active = true;
                        Some((a.generation, a.session.clone(), action))
                    }
                };
                if let Some((gen, sess, action)) = to_dispatch {
                    dispatch(gen, sess, action);
                }
            }
        },
    );
    timer
}
pub(super) fn prepare_login_page() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        browser_open_login("");
        true
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        true
    }
}
pub(super) fn close_login_page() {
    #[cfg(target_arch = "wasm32")]
    {
        browser_open_login("#close");
    }
}
pub(super) fn open_page(url: &str) {
    #[cfg(target_arch = "wasm32")]
    browser_open_login(url);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = crate::native::open_url(url);
    }
}
