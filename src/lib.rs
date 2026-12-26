#[path = "core/auth/account.rs"]
mod account;
#[path = "lyrics/ambient_motion.rs"]
mod ambient_motion;
#[path = "lyrics/ambient_native.rs"]
pub mod ambient_native;
#[path = "core/app/app.rs"]
mod app;
#[path = "core/library/artwork.rs"]
mod artwork;
#[path = "core/audio/audio.rs"]
pub mod audio;
#[path = "core/library/discovery.rs"]
pub mod discovery;
#[path = "core/library/home.rs"]
pub mod home;
#[path = "themes/i18n.rs"]
pub mod i18n;
#[path = "core/library/library_import.rs"]
pub mod library_import;
#[path = "core/library/local_sync.rs"]
pub mod local_sync;
#[path = "lyrics/lyric_appearance.rs"]
pub mod lyric_appearance;
#[path = "lyrics/lyrics.rs"]
pub mod lyrics;
#[path = "lyrics/lyrics_service.rs"]
pub mod lyrics_service;
#[path = "lyrics/lyrics_translation.rs"]
pub mod lyrics_translation;
#[path = "themes/material.rs"]
mod material;
#[path = "core/library/media_library.rs"]
mod media_library;
#[path = "core/audio/media_session.rs"]
mod media_session;
#[path = "core/library/music_accounts.rs"]
mod music_accounts;
#[path = "core/audio/native.rs"]
pub mod native;
#[path = "lyrics/native_lyric_camera.rs"]
mod native_lyric_camera;
#[path = "lyrics/native_lyric_focus.rs"]
mod native_lyric_focus;
#[path = "lyrics/native_lyric_follow.rs"]
mod native_lyric_follow;
#[path = "lyrics/native_lyric_fonts.rs"]
pub mod native_lyric_fonts;
#[path = "lyrics/native_lyric_glyphs.rs"]
mod native_lyric_glyphs;
#[path = "lyrics/native_lyric_masks.rs"]
mod native_lyric_masks;
#[path = "lyrics/native_lyric_paint.rs"]
mod native_lyric_paint;
#[path = "lyrics/native_lyrics.rs"]
pub mod native_lyrics;
#[path = "core/platform/navigation_fx.rs"]
pub mod navigation_fx;
#[path = "core/diagnostics/player_debug.rs"]
mod player_debug;
#[path = "themes/player_themes.rs"]
pub mod player_themes;
#[path = "core/state/preferences.rs"]
mod preferences;
#[path = "core/state/search_index.rs"]
pub mod search_index;
#[path = "core/library/secure_store.rs"]
mod secure_store;
#[path = "core/state/services.rs"]
pub mod services;
#[path = "core/diagnostics/snapshots.rs"]
mod snapshots;
#[path = "core/library/spotify_import.rs"]
mod spotify_import;
#[path = "core/state/storage.rs"]
pub mod storage;
#[path = "themes/theme_colors.rs"]
mod theme_colors;
#[path = "themes/theme_engine.rs"]
pub mod theme_engine;
#[path = "themes/theme_presets.rs"]
pub mod theme_presets;
#[path = "themes/themes.rs"]
pub mod themes;
#[path = "core/state/track_model.rs"]
pub mod track_model;
#[path = "lyrics/vey_lrc.rs"]
pub mod vey_lrc_core;
#[path = "core/audio/video.rs"]
pub mod video;
#[path = "core/library/ytm_browser_connect.rs"]
mod ytm_browser_connect;
#[path = "core/library/ytm_export.rs"]
mod ytm_export;
#[path = "core/library/ytm_session.rs"]
mod ytm_session;
pub use vey_ui::*;
pub fn run() -> Result<(), slint::PlatformError> {
    app::run()
}

#[cfg(test)]
#[path = "core/diagnostics/design_tokens.rs"]
mod design_tokens;
#[path = "core/platform/dialogs.rs"]
mod dialogs;
