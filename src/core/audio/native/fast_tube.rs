//! Optional runtime loader for `vey_bridge_dll` (`fast-tube` C11 SABR + BotGuard).
//!
//! Keeps `cargo build --locked` CI-safe with zero new Cargo dependencies:
//! when `vey_bridge_dll.dll` (or `.so`/`.dylib`) sits next to the executable or
//! under `build/bridge_build/Release/`, desktop routes SABR prewarming and
//! progressive extraction through the C11 engine and seamlessly falls back to
//! `yt_rust::sabr` whenever the shared library is absent.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::PathBuf;
use std::sync::OnceLock;

type PrefixFn = extern "C" fn(*const c_void, usize, *mut c_void);

type InitFn = unsafe extern "C" fn(*const c_char) -> c_int;
type PrewarmFn = unsafe extern "C" fn();
type ReadyFn = unsafe extern "C" fn() -> bool;
type ExtractAudioFn = unsafe extern "C" fn(
    *const c_char,
    *const c_char,
    Option<PrefixFn>,
    *mut c_void,
    *mut *mut u8,
    *mut usize,
    *mut u64,
    *mut *mut c_char,
    *mut *mut c_char,
    *mut c_char,
    usize,
) -> c_int;
type BytesFreeFn = unsafe extern "C" fn(*mut u8);
type StringFreeFn = unsafe extern "C" fn(*mut c_char);

struct BridgeApi {
    _lib: usize,
    prewarm: PrewarmFn,
    ready: ReadyFn,
    extract_audio: ExtractAudioFn,
    bytes_free: BytesFreeFn,
    string_free: StringFreeFn,
}

pub struct FastTubeAudio {
    pub webm: Vec<u8>,
    pub duration_secs: u64,
}

static BRIDGE: OnceLock<Option<BridgeApi>> = OnceLock::new();

#[cfg(target_os = "windows")]
mod dynlib {
    use std::path::Path;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(path: *const u16) -> isize;
        fn GetProcAddress(module: isize, name: *const i8) -> *mut core::ffi::c_void;
    }

    pub fn load(path: &Path) -> Option<usize> {
        let wide: Vec<u16> = path
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let h = unsafe { LoadLibraryW(wide.as_ptr()) };
        (h != 0).then_some(h as usize)
    }

    pub unsafe fn sym(handle: usize, name: &[u8]) -> Option<*mut core::ffi::c_void> {
        let ptr = GetProcAddress(handle as isize, name.as_ptr() as *const i8);
        (!ptr.is_null()).then_some(ptr)
    }
}

#[cfg(not(target_os = "windows"))]
mod dynlib {
    use std::path::Path;
    pub fn load(_path: &Path) -> Option<usize> {
        None
    }
    pub unsafe fn sym(_handle: usize, _name: &[u8]) -> Option<*mut core::ffi::c_void> {
        None
    }
}

fn candidate_paths() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let name = if cfg!(target_os = "windows") {
        "vey_bridge_dll.dll"
    } else if cfg!(target_os = "macos") {
        "libvey_bridge_dll.dylib"
    } else {
        "libvey_bridge_dll.so"
    };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join(name));
            out.push(dir.join("bridge_build").join("Release").join(name));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join(name));
        out.push(cwd.join("build").join("bridge_build").join("Release").join(name));
        out.push(
            cwd.join("vey")
                .join("build")
                .join("bridge_build")
                .join("Release")
                .join(name),
        );
    }
    if let Ok(explicit) = std::env::var("VEY_BRIDGE_DLL") {
        if !explicit.trim().is_empty() {
            out.insert(0, PathBuf::from(explicit));
        }
    }
    out
}

fn bridge() -> Option<&'static BridgeApi> {
    BRIDGE
        .get_or_init(|| {
            if std::env::var_os("VEY_DISABLE_FAST_TUBE").is_some() {
                return None;
            }
            let path = candidate_paths().into_iter().find(|p| p.is_file())?;
            let handle = dynlib::load(&path)?;
            unsafe {
                let init: InitFn = std::mem::transmute(dynlib::sym(handle, b"vey_bridge_init\0")?);
                let prewarm: PrewarmFn =
                    std::mem::transmute(dynlib::sym(handle, b"vey_bridge_prewarm\0")?);
                let ready: ReadyFn =
                    std::mem::transmute(dynlib::sym(handle, b"vey_bridge_ytm_ready\0")?);
                let extract_audio: ExtractAudioFn = std::mem::transmute(dynlib::sym(
                    handle,
                    b"vey_bridge_ytm_extract_audio_webm\0",
                )?);
                let bytes_free: BytesFreeFn =
                    std::mem::transmute(dynlib::sym(handle, b"vey_bridge_bytes_free\0")?);
                let string_free: StringFreeFn =
                    std::mem::transmute(dynlib::sym(handle, b"vey_bridge_string_free\0")?);

                let solver_js = CString::new(include_str!(
                    "../../../../third-party/yt-rust/assets/yt_solver_lib.min.js"
                ))
                .ok()?;
                if init(solver_js.as_ptr()) != 0 {
                    return None;
                }
                eprintln!("[fast-tube] loaded {}", path.display());
                Some(BridgeApi {
                    _lib: handle,
                    prewarm,
                    ready,
                    extract_audio,
                    bytes_free,
                    string_free,
                })
            }
        })
        .as_ref()
}

pub fn fast_tube_prewarm() {
    if let Some(api) = bridge() {
        unsafe { (api.prewarm)() };
    }
}

pub fn fast_tube_ready() -> bool {
    bridge().is_some_and(|api| unsafe { (api.ready)() })
}

struct PrefixTrampoline<'a> {
    cb: &'a mut (dyn FnMut(&[u8]) + Send),
}

extern "C" fn on_prefix_c(data: *const c_void, len: usize, user: *mut c_void) {
    if data.is_null() || len == 0 || user.is_null() {
        return;
    }
    let slice = unsafe { std::slice::from_raw_parts(data as *const u8, len) };
    let tramp = unsafe { &mut *(user as *mut PrefixTrampoline<'_>) };
    (tramp.cb)(slice);
}

pub fn fast_tube_extract_audio(
    video_id: &str,
    cookie: Option<&str>,
    on_prefix: &mut (dyn FnMut(&[u8]) + Send),
) -> Option<Result<FastTubeAudio, String>> {
    let api = bridge()?;
    let c_id = CString::new(video_id).ok()?;
    let c_cookie = cookie.and_then(|s| CString::new(s).ok());
    let mut out_webm: *mut u8 = std::ptr::null_mut();
    let mut out_len: usize = 0;
    let mut out_dur: u64 = 0;
    let mut out_title: *mut c_char = std::ptr::null_mut();
    let mut out_artist: *mut c_char = std::ptr::null_mut();
    let mut err_buf = [0u8; 512];
    let mut tramp = PrefixTrampoline { cb: on_prefix };

    let rc = unsafe {
        (api.extract_audio)(
            c_id.as_ptr(),
            c_cookie.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
            Some(on_prefix_c),
            &mut tramp as *mut PrefixTrampoline<'_> as *mut c_void,
            &mut out_webm,
            &mut out_len,
            &mut out_dur,
            &mut out_title,
            &mut out_artist,
            err_buf.as_mut_ptr() as *mut c_char,
            err_buf.len(),
        )
    };

    unsafe {
        if !out_title.is_null() {
            (api.string_free)(out_title);
        }
        if !out_artist.is_null() {
            (api.string_free)(out_artist);
        }
    }

    if rc == 0 && !out_webm.is_null() && out_len > 0 {
        let webm = unsafe { std::slice::from_raw_parts(out_webm, out_len).to_vec() };
        unsafe { (api.bytes_free)(out_webm) };
        Some(Ok(FastTubeAudio {
            webm,
            duration_secs: out_dur,
        }))
    } else {
        if !out_webm.is_null() {
            unsafe { (api.bytes_free)(out_webm) };
        }
        let msg = unsafe { CStr::from_ptr(err_buf.as_ptr() as *const c_char) }
            .to_string_lossy()
            .into_owned();
        Some(Err(if msg.is_empty() {
            format!("fast-tube error {rc}")
        } else {
            msg
        }))
    }
}
