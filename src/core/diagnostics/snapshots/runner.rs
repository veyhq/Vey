use super::*;
pub(super) struct Shot {
    name: &'static str,
    view: &'static str,
    width: u32,
    height: u32,
    mobile: bool,
    dialog: &'static str,
    section: &'static str,
    setup: fn(&MainWindow),
}

pub(super) const fn shot(
    name: &'static str,
    view: &'static str,
    width: u32,
    height: u32,
    mobile: bool,
    dialog: &'static str,
    section: &'static str,
    setup: fn(&MainWindow),
) -> Shot {
    Shot {
        name,
        view,
        width,
        height,
        mobile,
        dialog,
        section,
        setup,
    }
}

pub(super) const DESKTOP: (u32, u32) = (1440, 900);
pub(super) const PHONE: (u32, u32) = (390, 844);
pub(super) const PHONE_LANDSCAPE: (u32, u32) = (844, 390);
pub(super) const TABLET: (u32, u32) = (900, 900);
pub(super) const TABLET_WIDE: (u32, u32) = (1180, 720);

pub(super) fn shots() -> Vec<Shot> {
    let d = DESKTOP;
    let mut shots = vec![
        // Documented baseline set.
        shot("01-home", "home", d.0, d.1, false, "", "", s_base),
        shot("03-explore", "explore", d.0, d.1, false, "", "", s_base),
        shot("04-library", "library", d.0, d.1, false, "", "", s_library),
        shot("05-liked", "liked", d.0, d.1, false, "", "", s_liked),
        shot("06-search", "search", d.0, d.1, false, "", "", s_search),
        shot(
            "08-settings",
            "settings",
            d.0,
            d.1,
            false,
            "",
            "",
            s_settings,
        ),
        shot(
            "09-playlist",
            "playlist",
            d.0,
            d.1,
            false,
            "",
            "",
            s_playlist,
        ),
        shot(
            "10-nowplaying",
            "lyrics",
            d.0,
            d.1,
            false,
            "",
            "",
            s_nowplaying,
        ),
        shot(
            "11-nowplaying-standard",
            "lyrics",
            d.0,
            d.1,
            false,
            "",
            "",
            s_lyrics_standard,
        ),
        shot(
            "12-nowplaying-tools",
            "lyrics",
            d.0,
            d.1,
            false,
            "",
            "",
            s_lyrics_tools,
        ),
        shot(
            "13-lyrics-stage",
            "lyrics",
            d.0,
            d.1,
            false,
            "",
            "",
            s_lyrics_stage,
        ),
        shot(
            "14-lyrics-instrumental",
            "lyrics",
            d.0,
            d.1,
            false,
            "",
            "",
            s_lyrics_instrumental,
        ),
        shot(
            "15-lyrics-editor",
            "lyrics",
            d.0,
            d.1,
            false,
            "paste",
            "",
            s_lyrics_editor,
        ),
        shot(
            "19-mobile-home",
            "home",
            PHONE.0,
            PHONE.1,
            true,
            "",
            "",
            s_base,
        ),
        shot(
            "20-mobile-library",
            "library",
            PHONE.0,
            PHONE.1,
            true,
            "",
            "",
            s_library,
        ),
        shot(
            "21-mobile-settings",
            "settings",
            PHONE.0,
            PHONE.1,
            true,
            "",
            "",
            s_settings,
        ),
        shot(
            "27-mobile-lyrics",
            "lyrics",
            PHONE.0,
            PHONE.1,
            true,
            "",
            "",
            s_lyrics_standard,
        ),
        // Narrow desktop window: reproduces the cover overflow reported in a
        // browser at 480px. The artwork must shrink instead of cropping.
        shot(
            "28-narrow-player",
            "lyrics",
            480,
            1013,
            false,
            "",
            "",
            s_lyrics_standard,
        ),
        // Narrow desktop pages: the guide is a drawer and content uses the
        // full window width instead of a 200px column beside a 240px sidebar.
        shot("29-narrow-home", "home", 480, 1013, false, "", "", s_base),
        shot(
            "29-narrow-explore",
            "explore",
            480,
            1013,
            false,
            "",
            "",
            s_base,
        ),
        shot(
            "29-narrow-search",
            "search",
            480,
            1013,
            false,
            "",
            "",
            s_search,
        ),
        shot(
            "29-narrow-liked",
            "liked",
            480,
            1013,
            false,
            "",
            "",
            s_liked,
        ),
        shot(
            "29-narrow-queue",
            "queue",
            480,
            1013,
            false,
            "",
            "",
            s_queue,
        ),
        shot(
            "29-narrow-playlist",
            "playlist",
            480,
            1013,
            false,
            "",
            "",
            s_playlist,
        ),
        shot(
            "30-narrow-menu",
            "home",
            480,
            1013,
            false,
            "",
            "",
            s_narrow_menu,
        ),
        shot(
            "30-narrow-dialog",
            "home",
            480,
            1013,
            false,
            "create",
            "",
            s_base,
        ),
        shot(
            "29-narrow-library",
            "library",
            480,
            1013,
            false,
            "",
            "",
            s_library,
        ),
        shot(
            "29-narrow-settings",
            "settings",
            480,
            1013,
            false,
            "",
            "",
            s_settings,
        ),
        shot(
            "25-tablet-home",
            "home",
            TABLET.0,
            TABLET.1,
            false,
            "",
            "",
            s_base,
        ),
        // Home and discovery.
        shot(
            "30-home-playing",
            "home",
            d.0,
            d.1,
            false,
            "",
            "",
            s_playing,
        ),
        shot(
            "31-explore-catalog",
            "explore",
            d.0,
            d.1,
            false,
            "",
            "",
            s_catalog,
        ),
        shot(
            "32-home-layout-1",
            "home",
            d.0,
            d.1,
            false,
            "",
            "",
            s_home_layout_1,
        ),
        // Library categories.
        shot(
            "33-library-albums",
            "library",
            d.0,
            d.1,
            false,
            "",
            "",
            s_library_albums,
        ),
        shot(
            "34-library-artists",
            "library",
            d.0,
            d.1,
            false,
            "",
            "",
            s_library_artists,
        ),
        shot(
            "35-library-playlists",
            "library",
            d.0,
            d.1,
            false,
            "",
            "",
            s_library_playlists,
        ),
        shot(
            "36-library-downloads",
            "library",
            d.0,
            d.1,
            false,
            "",
            "",
            s_library_downloads,
        ),
        shot(
            "37-library-selection",
            "library",
            d.0,
            d.1,
            false,
            "",
            "",
            s_library_selection,
        ),
        shot("38-queue", "queue", d.0, d.1, false, "", "", s_queue),
        shot(
            "39-queue-mobile",
            "queue",
            PHONE.0,
            PHONE.1,
            true,
            "",
            "",
            s_queue,
        ),
        // Settings sections.
        shot(
            "40-settings-account",
            "settings",
            d.0,
            d.1,
            false,
            "",
            "account",
            s_account,
        ),
        shot(
            "41-settings-language",
            "settings",
            d.0,
            d.1,
            false,
            "",
            "language",
            s_language,
        ),
        shot(
            "42-settings-appearance",
            "settings",
            d.0,
            d.1,
            false,
            "",
            "appearance",
            s_appearance,
        ),
        shot(
            "43-settings-appearance-static",
            "settings",
            d.0,
            d.1,
            false,
            "",
            "appearance",
            s_appearance_static,
        ),
        shot(
            "44-settings-audio",
            "settings",
            d.0,
            d.1,
            false,
            "",
            "audio",
            s_audio,
        ),
        shot(
            "45-settings-lyrics",
            "settings",
            d.0,
            d.1,
            false,
            "",
            "lyrics",
            s_lyrics_settings,
        ),
        shot(
            "46-settings-library",
            "settings",
            d.0,
            d.1,
            false,
            "",
            "library",
            s_library_settings,
        ),
        shot(
            "47-settings-data",
            "settings",
            d.0,
            d.1,
            false,
            "",
            "data",
            s_data,
        ),
        shot(
            "48-settings-about",
            "settings",
            d.0,
            d.1,
            false,
            "",
            "about",
            s_about,
        ),
        // Player variants.
        shot(
            "49-lyrics-expanded",
            "lyrics",
            d.0,
            d.1,
            false,
            "",
            "",
            s_lyrics_expanded,
        ),
        shot(
            "50-mobile-explore",
            "explore",
            PHONE.0,
            PHONE.1,
            true,
            "",
            "",
            s_base,
        ),
        shot(
            "51-mobile-liked",
            "liked",
            PHONE.0,
            PHONE.1,
            true,
            "",
            "",
            s_liked,
        ),
        shot(
            "52-mobile-search",
            "search",
            PHONE.0,
            PHONE.1,
            true,
            "",
            "",
            s_search,
        ),
        shot(
            "53-mobile-settings-account",
            "settings",
            PHONE.0,
            PHONE.1,
            true,
            "",
            "account",
            s_account,
        ),
        shot(
            "54-mobile-settings-appearance",
            "settings",
            PHONE.0,
            PHONE.1,
            true,
            "",
            "appearance",
            s_appearance,
        ),
        shot(
            "55-mobile-settings-data",
            "settings",
            PHONE.0,
            PHONE.1,
            true,
            "",
            "data",
            s_data,
        ),
        shot(
            "56-mobile-playlist",
            "playlist",
            PHONE.0,
            PHONE.1,
            true,
            "",
            "",
            s_playlist,
        ),
        shot(
            "57-mobile-lyrics-tools",
            "lyrics",
            PHONE.0,
            PHONE.1,
            true,
            "",
            "",
            s_lyrics_tools,
        ),
        shot(
            "58-mobile-lyrics-editor",
            "lyrics",
            PHONE.0,
            PHONE.1,
            true,
            "paste",
            "",
            s_lyrics_editor,
        ),
        shot(
            "59-mobile-library-albums",
            "library",
            PHONE.0,
            PHONE.1,
            true,
            "",
            "",
            s_library_albums,
        ),
        // Landscape phone.
        shot(
            "60-landscape-home",
            "home",
            PHONE_LANDSCAPE.0,
            PHONE_LANDSCAPE.1,
            true,
            "",
            "",
            s_base,
        ),
        shot(
            "61-landscape-library",
            "library",
            PHONE_LANDSCAPE.0,
            PHONE_LANDSCAPE.1,
            true,
            "",
            "",
            s_library,
        ),
        shot(
            "62-landscape-settings",
            "settings",
            PHONE_LANDSCAPE.0,
            PHONE_LANDSCAPE.1,
            true,
            "",
            "data",
            s_data,
        ),
        shot(
            "63-landscape-lyrics",
            "lyrics",
            PHONE_LANDSCAPE.0,
            PHONE_LANDSCAPE.1,
            true,
            "",
            "",
            s_lyrics_standard,
        ),
        // Tablet.
        shot(
            "64-tablet-library",
            "library",
            TABLET.0,
            TABLET.1,
            false,
            "",
            "",
            s_library,
        ),
        shot(
            "65-tablet-settings",
            "settings",
            TABLET.0,
            TABLET.1,
            false,
            "",
            "",
            s_settings,
        ),
        shot(
            "66-tablet-lyrics",
            "lyrics",
            TABLET.0,
            TABLET.1,
            false,
            "",
            "",
            s_lyrics_standard,
        ),
        shot(
            "67-tablet-wide-home",
            "home",
            TABLET_WIDE.0,
            TABLET_WIDE.1,
            false,
            "",
            "",
            s_base,
        ),
        shot(
            "68-tablet-wide-settings",
            "settings",
            TABLET_WIDE.0,
            TABLET_WIDE.1,
            false,
            "",
            "account",
            s_account,
        ),
        // Dialogs, desktop.
        shot(
            "70-dialog-add",
            "library",
            d.0,
            d.1,
            false,
            "add",
            "",
            s_dialog_add,
        ),
        shot(
            "72-dialog-bulk-add",
            "library",
            d.0,
            d.1,
            false,
            "bulk-add",
            "",
            s_dialog_bulk_add,
        ),
        shot(
            "73-dialog-confirm-delete-playlist",
            "playlist",
            d.0,
            d.1,
            false,
            "confirm-delete-playlist",
            "",
            s_playlist,
        ),
        shot(
            "74-dialog-confirm-library-remove",
            "library",
            d.0,
            d.1,
            false,
            "confirm-library-remove",
            "",
            s_dialog_confirm_library_remove,
        ),
        shot(
            "75-dialog-connections",
            "settings",
            d.0,
            d.1,
            false,
            "connections",
            "account",
            s_dialog_connections,
        ),
        shot(
            "76-dialog-create",
            "library",
            d.0,
            d.1,
            false,
            "create",
            "",
            s_dialog_create,
        ),
        shot(
            "77-dialog-home-layout",
            "home",
            d.0,
            d.1,
            false,
            "home-layout",
            "",
            s_dialog_home_layout,
        ),
        shot(
            "78-dialog-lyric-style",
            "settings",
            d.0,
            d.1,
            false,
            "lyric-style",
            "appearance",
            s_dialog_lyric_style,
        ),
        shot(
            "79-dialog-match",
            "library",
            d.0,
            d.1,
            false,
            "match",
            "",
            s_dialog_match,
        ),
        shot(
            "80-dialog-music-import",
            "settings",
            d.0,
            d.1,
            false,
            "music-import",
            "",
            s_dialog_music_import,
        ),
        shot(
            "81-dialog-paste",
            "lyrics",
            d.0,
            d.1,
            false,
            "paste",
            "",
            s_dialog_paste,
        ),
        shot(
            "82-dialog-rename-playlist",
            "playlist",
            d.0,
            d.1,
            false,
            "rename-playlist",
            "",
            s_dialog_rename_playlist,
        ),
        shot(
            "83-dialog-source",
            "library",
            d.0,
            d.1,
            false,
            "source",
            "",
            s_dialog_source,
        ),
        shot(
            "84-dialog-track-actions",
            "library",
            d.0,
            d.1,
            false,
            "track-actions",
            "",
            s_dialog_track_actions,
        ),
        // Dialogs, phone.
        shot(
            "85-mobile-dialog-add",
            "library",
            PHONE.0,
            PHONE.1,
            true,
            "add",
            "",
            s_dialog_add,
        ),
        shot(
            "86-mobile-dialog-track-actions",
            "library",
            PHONE.0,
            PHONE.1,
            true,
            "track-actions",
            "",
            s_dialog_track_actions,
        ),
        shot(
            "87-mobile-dialog-create",
            "library",
            PHONE.0,
            PHONE.1,
            true,
            "create",
            "",
            s_dialog_create,
        ),
        shot(
            "88-mobile-dialog-confirm-remove",
            "library",
            PHONE.0,
            PHONE.1,
            true,
            "confirm-library-remove",
            "",
            s_dialog_confirm_library_remove,
        ),
        shot(
            "89-mobile-dialog-lyric-style",
            "settings",
            PHONE.0,
            PHONE.1,
            true,
            "lyric-style",
            "appearance",
            s_dialog_lyric_style,
        ),
        shot(
            "90-mobile-dialog-home-layout",
            "home",
            PHONE.0,
            PHONE.1,
            true,
            "home-layout",
            "",
            s_dialog_home_layout,
        ),
        shot(
            "91-mobile-dialog-source",
            "library",
            PHONE.0,
            PHONE.1,
            true,
            "source",
            "",
            s_dialog_source,
        ),
        shot(
            "92-mobile-dialog-music-import",
            "settings",
            PHONE.0,
            PHONE.1,
            true,
            "music-import",
            "",
            s_dialog_music_import,
        ),
        shot(
            "93-mobile-dialog-rename-playlist",
            "playlist",
            PHONE.0,
            PHONE.1,
            true,
            "rename-playlist",
            "",
            s_dialog_rename_playlist,
        ),
    ];
    shots.retain(|s| {
        std::env::var("VEY_SCREENSHOT_ONLY")
            .ok()
            .and_then(|filter| {
                if filter.is_empty() {
                    None
                } else {
                    Some(filter)
                }
            })
            .map_or(true, |filter| s.name.contains(&filter))
    });
    shots
}

pub(super) fn s_home_layout_1(w: &MainWindow) {
    base(w);
    w.set_home_layout(1);
}

/// Mirrors the `changed tracks` handler in `ui/main.slint` so a shot's page gets
/// its rows even when the previous shot already published the same model.
pub(super) fn propagate_tracks(w: &MainWindow, view: &str) {
    let tracks = w.get_tracks();
    match view {
        "home" => w.set_home_page_tracks(tracks),
        "explore" => w.set_explore_page_tracks(tracks),
        "library" => w.set_library_page_tracks(tracks),
        "liked" => w.set_liked_page_tracks(tracks),
        "playlist" => w.set_playlist_page_tracks(tracks),
        "queue" => w.set_queue_page_tracks(tracks),
        "search" => w.set_search_page_tracks(tracks),
        "settings" => w.set_settings_page_tracks(tracks),
        _ => {}
    }
}

pub fn schedule<T>(w: &MainWindow, _: T) {
    let preview = std::env::args().any(|a| a == "--widget-preview");
    let all = shots();
    let shots = if preview {
        all.into_iter()
            .filter(|s| s.name == "11-nowplaying-standard")
            .collect::<Vec<_>>()
    } else {
        all
    };
    let dir = std::env::var("VEY_SCREENSHOT_DIR").unwrap_or_else(|_| "docs/screenshots".into());
    let weak = w.as_weak();
    let index = Rc::new(Cell::new(0usize));
    let tick: Rc<RefCell<Option<slint::Timer>>> = Rc::new(RefCell::new(None));
    let keep = tick.clone();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(600),
        move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let i = index.get();
            if i >= shots.len() * 2 {
                keep.borrow_mut().take();
                if !preview {
                    let _ = slint::quit_event_loop();
                }
                return;
            }
            let shot = &shots[i / 2];
            if i % 2 == 0 {
                w.window().set_fullscreen(false);
                w.window().set_maximized(false);
                w.window().set_size(slint::LogicalSize::new(
                    shot.width as f32,
                    shot.height as f32,
                ));
                w.set_mobile(shot.mobile);
                (shot.setup)(&w);
                if shot.section.is_empty() {
                    w.set_settings_section("".into());
                } else {
                    w.set_settings_section(shot.section.into());
                }
                w.set_active_view(shot.view.into());
                propagate_tracks(&w, shot.view);
                w.set_dialog(shot.dialog.into());
            } else {
                match w.window().take_snapshot() {
                    Ok(buffer) => {
                        let _ = std::fs::create_dir_all(&dir);
                        let path = std::path::Path::new(&dir).join(format!("{}.png", shot.name));
                        if let Err(e) = image::save_buffer(
                            &path,
                            buffer.as_bytes(),
                            buffer.width(),
                            buffer.height(),
                            image::ColorType::Rgba8,
                        ) {
                            eprintln!("Screenshot failed: {e}");
                        }
                    }
                    Err(e) => eprintln!("Screenshot failed: {e}"),
                }
            }
            index.set(i + 1);
        },
    );
    *tick.borrow_mut() = Some(timer);
}
