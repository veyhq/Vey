//! Android shared audio access. MediaStore owns discovery; Rust owns metadata/playback.
use jni::{
    objects::{GlobalRef, JClass, JObject, JString, JValue},
    JNIEnv, JavaVM,
};
use slint::android::AndroidApp;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};

static APP: Mutex<Option<AndroidApp>> = Mutex::new(None);
static PERMISSION_PENDING: AtomicBool = AtomicBool::new(false);

pub fn set_app(app: Option<AndroidApp>) {
    if app.is_none() {
        let _ = bridge_call("shutdown", "{}");
    }
    *APP.lock().unwrap() = app;
    PERMISSION_PENDING.store(false, Ordering::Relaxed);
}

static BRIDGE: std::sync::OnceLock<GlobalRef> = std::sync::OnceLock::new();
fn bridge_class(env: &mut JNIEnv, activity: &JObject) -> jni::errors::Result<GlobalRef> {
    if let Some(class) = BRIDGE.get() {
        return Ok(class.clone());
    }
    let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/android-bridge/classes.dex"));
    let data = env.byte_array_from_slice(bytes)?;
    let buffer = env
        .call_static_method(
            "java/nio/ByteBuffer",
            "wrap",
            "([B)Ljava/nio/ByteBuffer;",
            &[JValue::Object(&data)],
        )?
        .l()?;
    let parent = env
        .call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
        .l()?;
    let loader = env.new_object(
        "dalvik/system/InMemoryDexClassLoader",
        "(Ljava/nio/ByteBuffer;Ljava/lang/ClassLoader;)V",
        &[JValue::Object(&buffer), JValue::Object(&parent)],
    )?;
    let name = env.new_string("app.vey.VeyBridge")?;
    let class = env
        .call_method(
            loader,
            "loadClass",
            "(Ljava/lang/String;)Ljava/lang/Class;",
            &[JValue::Object(&name)],
        )?
        .l()?;
    let global = env.new_global_ref(class)?;
    let _ = BRIDGE.set(global);
    // Concurrent startup polls must use the winning loader and its one message queue.
    Ok(BRIDGE.get().unwrap().clone())
}
/// Platform video and media operations run on Android's Java UI thread.
pub fn bridge_call(method: &str, payload: &str) -> Result<(), String> {
    let app = app()?;
    let current = app.clone();
    let method = method.to_owned();
    let payload = payload.to_owned();
    app.run_on_java_main_thread(Box::new(move || {
        let result = with_activity(&current, |env, activity| {
            let class = bridge_class(env, activity)?;
            let class: &JClass = class.as_obj().into();
            let method = env.new_string(method)?;
            let payload = env.new_string(payload)?;
            env.call_static_method(
                class,
                "call",
                "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;)V",
                &[
                    JValue::Object(activity),
                    JValue::Object(&method),
                    JValue::Object(&payload),
                ],
            )?;
            Ok(())
        });
        if result.is_err() {
            eprintln!("Android media/auth host could not initialize");
        }
    }));
    Ok(())
}
/// Launch an external browser with the Activity's identity, rather than a shell process.
pub fn open_url(url: &str) -> Result<(), String> {
    let current = app()?;
    let activity = current.clone();
    let url = url.to_owned();
    current.run_on_java_main_thread(Box::new(move || {
        let result = with_activity(&activity, |env, activity| {
            let url = env.new_string(url)?;
            let uri = env
                .call_static_method(
                    "android/net/Uri",
                    "parse",
                    "(Ljava/lang/String;)Landroid/net/Uri;",
                    &[JValue::Object(&url)],
                )?
                .l()?;
            let action = env.new_string("android.intent.action.VIEW")?;
            let intent = env.new_object(
                "android/content/Intent",
                "(Ljava/lang/String;Landroid/net/Uri;)V",
                &[JValue::Object(&action), JValue::Object(&uri)],
            )?;
            env.call_method(
                activity,
                "startActivity",
                "(Landroid/content/Intent;)V",
                &[JValue::Object(&intent)],
            )?;
            Ok(())
        });
        if result.is_err() {
            eprintln!("Android browser could not open");
        }
    }));
    Ok(())
}

pub fn bridge_poll() -> Result<String, String> {
    with_activity(&app()?, |env, activity| {
        let class = bridge_class(env, activity)?;
        let class: &JClass = class.as_obj().into();
        let value = env
            .call_static_method(class, "poll", "()Ljava/lang/String;", &[])?
            .l()?;
        Ok(env.get_string(&JString::from(value))?.into())
    })
}

pub fn media_update(payload: &str) -> Result<(), String> {
    bridge_call("media", payload)
}

pub fn media_poll() -> Result<String, String> {
    with_activity(&app()?, |env, activity| {
        let class = bridge_class(env, activity)?;
        let class: &JClass = class.as_obj().into();
        let value = env
            .call_static_method(class, "mediaPoll", "()Ljava/lang/String;", &[])?
            .l()?;
        Ok(env.get_string(&JString::from(value))?.into())
    })
}

/// Android 13+ hides the media notification until the user grants it. The
/// system dialog must be requested from the Java main thread.
pub fn request_notification_permission() {
    let Ok(current) = app() else {
        return;
    };
    current.clone().run_on_java_main_thread(Box::new(move || {
        let result = with_activity(&current, |env, activity| {
            let class = bridge_class(env, activity)?;
            let class: &JClass = class.as_obj().into();
            env.call_static_method(
                class,
                "requestNotificationPermission",
                "(Landroid/app/Activity;)Z",
                &[JValue::Object(activity)],
            )?;
            Ok(())
        });
        if let Err(error) = result {
            eprintln!("{error}");
        }
    }));
}

fn app() -> Result<AndroidApp, String> {
    APP.lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "Android activity unavailable".into())
}

fn with_activity<T>(
    app: &AndroidApp,
    f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    // AndroidApp keeps these unowned VM/activity references valid for this call.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let result = env.with_local_frame(32, |env| f(env, &activity));
    if result.is_err() {
        // Do not leave a pending Java exception on a reused native/Java thread.
        let _ = env.exception_clear();
    }
    result.map_err(|e| format!("Android audio library: {e}"))
}

fn permission<'a>(env: &mut JNIEnv<'a>) -> jni::errors::Result<JString<'a>> {
    let sdk = env
        .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
        .i()?;
    env.new_string(if sdk >= 33 {
        "android.permission.READ_MEDIA_AUDIO"
    } else {
        "android.permission.READ_EXTERNAL_STORAGE"
    })
}

pub fn has_audio_permission() -> Result<bool, String> {
    with_activity(&app()?, |env, activity| {
        let name = permission(env)?;
        Ok(env
            .call_method(
                activity,
                "checkSelfPermission",
                "(Ljava/lang/String;)I",
                &[JValue::Object(&name)],
            )?
            .i()?
            == 0)
    })
}

/// Called from a scan action. Never block the Slint thread waiting for a dialog.
pub fn ensure_audio_permission() -> Result<bool, String> {
    if has_audio_permission()? {
        return Ok(true);
    }
    if PERMISSION_PENDING.swap(true, Ordering::Relaxed) {
        return Ok(false);
    }
    let app = app()?;
    let current = app.clone();
    app.run_on_java_main_thread(Box::new(move || {
        let result = with_activity(&current, |env, activity| {
            let name = permission(env)?;
            let permissions = env.new_object_array(1, "java/lang/String", JObject::null())?;
            env.set_object_array_element(&permissions, 0, name)?;
            env.call_method(
                activity,
                "requestPermissions",
                "([Ljava/lang/String;I)V",
                &[JValue::Object(&permissions), JValue::Int(4101)],
            )?;
            Ok(())
        });
        if let Err(error) = result {
            PERMISSION_PENDING.store(false, Ordering::Relaxed);
            eprintln!("{error}");
        }
    }));
    Ok(false)
}

pub fn finish_permission_request() {
    PERMISSION_PENDING.store(false, Ordering::Relaxed);
}

/// Publish a finished download into app-external `Music/Vey`, which needs no
/// storage permission, exposes a real path to the native decoder and is
/// indexed by MediaScanner for the system library and other players.
pub fn publish_audio(
    source: &str,
    file_name: &str,
    mime: &str,
    title: &str,
    artist: &str,
    album: &str,
) -> Result<String, String> {
    let value = with_activity(&app()?, |env, activity| {
        let class = bridge_class(env, activity)?;
        let class: &JClass = class.as_obj().into();
        let source = env.new_string(source)?;
        let file_name = env.new_string(file_name)?;
        let mime = env.new_string(mime)?;
        let title = env.new_string(title)?;
        let artist = env.new_string(artist)?;
        let album = env.new_string(album)?;
        let result = env
            .call_static_method(
                class,
                "publishAudio",
                "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[
                    JValue::Object(activity),
                    JValue::Object(&source),
                    JValue::Object(&file_name),
                    JValue::Object(&mime),
                    JValue::Object(&title),
                    JValue::Object(&artist),
                    JValue::Object(&album),
                ],
            )?
            .l()?;
        let value: String = env.get_string(&JString::from(result))?.into();
        Ok(value)
    })?;
    if let Some(path) = value.strip_prefix("ok:") {
        if !path.is_empty() {
            return Ok(path.to_owned());
        }
    }
    Err(value
        .strip_prefix("error:")
        .unwrap_or("MediaStore export failed")
        .to_owned())
}

pub fn has_window_focus() -> bool {
    app()
        .and_then(|app| {
            with_activity(&app, |env, activity| {
                env.call_method(activity, "hasWindowFocus", "()Z", &[])?.z()
            })
        })
        .unwrap_or(false)
}

/// Music-flagged audio on every external volume. Voice notes, ringtones and
/// other indexed recordings are excluded so the library count matches songs.
/// Android 11+ permits direct file access to media granted by the audio permission.
pub fn audio_paths() -> Result<Vec<String>, String> {
    with_activity(&app()?, |env, activity| {
        let resolver = env
            .call_method(
                activity,
                "getContentResolver",
                "()Landroid/content/ContentResolver;",
                &[],
            )?
            .l()?;
        let projection = env.new_object_array(1, "java/lang/String", JObject::null())?;
        let column = env.new_string("_data")?;
        env.set_object_array_element(&projection, 0, &column)?;
        let selection = env.new_string("is_music != 0")?;
        let null = JObject::null();
        let mut paths = Vec::new();
        if sdk_int(env)? >= 30 {
            // Every external volume, so a removable card is scanned too. The API
            // takes a Context and returns a Set, which has no index accessor: iterate.
            let names = env
                .call_static_method(
                    "android/provider/MediaStore",
                    "getExternalVolumeNames",
                    "(Landroid/content/Context;)Ljava/util/Set;",
                    &[JValue::Object(activity)],
                )?
                .l()?;
            let iter = env
                .call_method(&names, "iterator", "()Ljava/util/Iterator;", &[])?
                .l()?;
            while env.call_method(&iter, "hasNext", "()Z", &[])?.z()? {
                let name = env
                    .call_method(&iter, "next", "()Ljava/lang/Object;", &[])?
                    .l()?;
                if name.is_null() {
                    continue;
                }
                let name = env.auto_local(JString::from(name));
                let volume: String = env.get_string(&name)?.into();
                let volume = env.new_string(volume)?;
                let uri = env
                    .call_static_method(
                        "android/provider/MediaStore$Audio$Media",
                        "getContentUri",
                        "(Ljava/lang/String;)Landroid/net/Uri;",
                        &[JValue::Object(&volume)],
                    )?
                    .l()?;
                collect_audio_paths(
                    env,
                    &resolver,
                    &uri,
                    &projection,
                    &selection,
                    &null,
                    &mut paths,
                )?;
            }
        } else {
            let uri = env
                .get_static_field(
                    "android/provider/MediaStore$Audio$Media",
                    "EXTERNAL_CONTENT_URI",
                    "Landroid/net/Uri;",
                )?
                .l()?;
            collect_audio_paths(
                env,
                &resolver,
                &uri,
                &projection,
                &selection,
                &null,
                &mut paths,
            )?;
        }
        Ok(paths)
    })
}

fn sdk_int(env: &mut JNIEnv) -> jni::errors::Result<i32> {
    Ok(env
        .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
        .i()?)
}

fn collect_audio_paths<'local>(
    env: &mut JNIEnv<'local>,
    resolver: &JObject<'local>,
    uri: &JObject<'local>,
    projection: &JObject<'local>,
    selection: &JObject<'local>,
    null: &JObject<'local>,
    paths: &mut Vec<String>,
) -> jni::errors::Result<()> {
    let cursor = env.call_method(resolver, "query", "(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;", &[
        JValue::Object(uri), JValue::Object(projection), JValue::Object(selection), JValue::Object(null), JValue::Object(null),
    ])?.l()?;
    if cursor.is_null() {
        return Err(jni::errors::Error::NullPtr("MediaStore cursor"));
    }
    let column = env.new_string("_data")?;
    let result: jni::errors::Result<()> = (|| {
        let index = env
            .call_method(
                &cursor,
                "getColumnIndexOrThrow",
                "(Ljava/lang/String;)I",
                &[JValue::Object(&column)],
            )?
            .i()?;
        while env.call_method(&cursor, "moveToNext", "()Z", &[])?.z()? {
            let path = env
                .call_method(
                    &cursor,
                    "getString",
                    "(I)Ljava/lang/String;",
                    &[JValue::Int(index)],
                )?
                .l()?;
            if !path.is_null() {
                let path = env.auto_local(JString::from(path));
                let value: String = env.get_string(&path)?.into();
                if !value.is_empty() {
                    paths.push(value);
                }
            }
        }
        Ok(())
    })();
    // A provider error must not prevent closing the cursor.
    if result.is_err() {
        let _ = env.exception_clear();
    }
    let close = env.call_method(&cursor, "close", "()V", &[]);
    result?;
    close?;
    Ok(())
}
