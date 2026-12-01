#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), slint::PlatformError> {
    if std::env::args().any(|a| a == "--lyrics-challenge") {
        return vey::run_challenge().map_err(Into::into);
    }
    if std::env::args().any(|a| a == "--web-server") {
        return vey::serve_web().map_err(Into::into);
    }
    if std::env::args().any(|a| a == "--lyrics-auth-check") {
        let runtime = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
        runtime.block_on(vey::lyrics_service::prewarm_authentication())?;
        println!("Lyrics JWT cached and valid");
        return Ok(());
    }
    vey::run()
}

#[cfg(target_arch = "wasm32")]
fn main() {}
