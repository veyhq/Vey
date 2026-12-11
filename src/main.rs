#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), slint::PlatformError> {
    if std::env::args().any(|a| a == "--web-server") {
        return vey::serve_web().map_err(Into::into);
    }
    vey::run()
}

#[cfg(target_arch = "wasm32")]
fn main() {}
