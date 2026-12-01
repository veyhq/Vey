#[path = "core/auth/account.rs"]
mod account;
#[cfg(any(test, not(target_arch = "wasm32")))]
#[path = "lyrics/ambient_motion.rs"]
mod ambient_motion;
#[cfg(not(target_arch = "wasm32"))]
#[path = "lyrics/ambient_native.rs"]
pub mod ambient_native;
#[cfg(not(target_arch = "wasm32"))]
#[path = "core/app/app.rs"]
mod app;
#[path = "core/library/artwork.rs"]
mod artwork;
#[path = "core/audio/audio.rs"]
pub mod audio;
#[path = "lyrics/braccato.rs"]
pub mod braccato;
#[cfg(not(target_arch = "wasm32"))]
#[path = "core/auth/challenge.rs"]
mod challenge;
#[path = "core/library/discovery.rs"]
pub mod discovery;
#[path = "core/library/home.rs"]
pub mod home;
#[path = "themes/i18n.rs"]
pub mod i18n;
#[path = "core/library/library_import.rs"]
pub mod library_import;
#[cfg(not(target_arch = "wasm32"))]
#[path = "core/library/local_sync.rs"]
pub mod local_sync;
#[path = "lyrics/lyric_appearance.rs"]
pub mod lyric_appearance;
#[path = "lyrics/lyrics.rs"]
pub mod lyrics;
#[cfg(not(target_arch = "wasm32"))]
#[path = "lyrics/lyrics_service.rs"]
pub mod lyrics_service;
#[path = "lyrics/lyrics_translation.rs"]
pub mod lyrics_translation;
#[cfg(target_os = "windows")]
#[path = "lyrics/lyrics_webview.rs"]
mod lyrics_webview;
#[cfg(any(test, not(target_os = "android")))]
#[path = "lyrics/lyrics_widget.rs"]
mod lyrics_widget;
#[path = "themes/material.rs"]
mod material;
#[path = "themes/theme_engine.rs"]
pub mod theme_engine;
#[cfg(not(target_arch = "wasm32"))]
#[path = "core/library/media_library.rs"]
mod media_library;
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
#[path = "core/audio/media_session.rs"]
mod media_session;
#[cfg(not(target_arch = "wasm32"))]
#[path = "core/library/music_accounts.rs"]
mod music_accounts;
#[cfg(not(target_arch = "wasm32"))]
#[path = "core/audio/native.rs"]
pub mod native;
#[cfg(not(target_arch = "wasm32"))]
#[path = "lyrics/native_lyric_camera.rs"]
mod native_lyric_camera;
#[cfg(not(target_arch = "wasm32"))]
#[path = "lyrics/native_lyric_focus.rs"]
mod native_lyric_focus;
#[cfg(not(target_arch = "wasm32"))]
#[path = "lyrics/native_lyric_follow.rs"]
mod native_lyric_follow;
#[cfg(not(target_arch = "wasm32"))]
#[path = "lyrics/native_lyric_fonts.rs"]
pub mod native_lyric_fonts;
#[cfg(not(target_arch = "wasm32"))]
#[path = "lyrics/native_lyric_glyphs.rs"]
mod native_lyric_glyphs;
#[cfg(not(target_arch = "wasm32"))]
#[path = "lyrics/native_lyric_masks.rs"]
mod native_lyric_masks;
#[cfg(not(target_arch = "wasm32"))]
#[path = "lyrics/native_lyric_paint.rs"]
mod native_lyric_paint;
#[cfg(not(target_arch = "wasm32"))]
#[path = "lyrics/native_lyrics.rs"]
pub mod native_lyrics;
#[path = "core/platform/navigation_fx.rs"]
pub mod navigation_fx;
#[cfg(not(target_arch = "wasm32"))]
#[path = "core/diagnostics/player_debug.rs"]
mod player_debug;
#[path = "themes/player_themes.rs"]
pub mod player_themes;
#[path = "core/state/preferences.rs"]
mod preferences;
#[cfg(target_arch = "wasm32")]
#[path = "lyrics/renderer.rs"]
mod renderer;
#[path = "core/state/search_index.rs"]
pub mod search_index;
#[path = "core/state/services.rs"]
pub mod services;
#[cfg(not(target_arch = "wasm32"))]
#[path = "core/diagnostics/snapshots.rs"]
mod snapshots;
#[cfg(not(target_arch = "wasm32"))]
#[path = "core/library/spotify_import.rs"]
mod spotify_import;
#[cfg(not(target_arch = "wasm32"))]
#[path = "core/state/storage.rs"]
pub mod storage;
#[path = "themes/theme_colors.rs"]
mod theme_colors;
#[path = "themes/theme_presets.rs"]
pub mod theme_presets;
#[path = "themes/themes.rs"]
pub mod themes;
#[path = "core/state/track_model.rs"]
pub mod track_model;
#[path = "core/audio/video.rs"]
pub mod video;
#[cfg(target_arch = "wasm32")]
#[path = "core/app/web.rs"]
mod web;
#[cfg(not(target_arch = "wasm32"))]
#[path = "core/library/youtube_browser.rs"]
pub mod youtube_browser;
pub use vey_ui::*;
#[cfg(not(target_arch = "wasm32"))]
pub fn run() -> Result<(), slint::PlatformError> {
    app::run()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn run_challenge() -> Result<(), String> {
    challenge::run_helper()
}

#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
#[path = "core/platform/server.rs"]
mod server;
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
pub fn serve_web() -> Result<(), String> {
    server::run()
}

#[cfg(target_os = "android")]
#[path = "core/platform/android.rs"]
mod android;
#[cfg(test)]
#[path = "core/diagnostics/design_tokens.rs"]
mod design_tokens;
#[cfg(not(target_arch = "wasm32"))]
#[path = "core/platform/dialogs.rs"]
mod dialogs;
#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: slint::android::AndroidApp) {
    if let Some(path) = app.internal_data_path() {
        std::env::set_var("PLAYERVF_DATA_DIR", path.join("playervf"));
    }
    android::set_app(Some(app.clone()));
    android::request_notification_permission();
    slint::android::init(app).expect("Android Slint backend");
    let _ = run();
    android::set_app(None);
}
