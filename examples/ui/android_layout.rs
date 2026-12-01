//! Native Slint layout smoke with synthetic Android bars/cutouts; no device claim.
use playervf::{LyricRow, MainWindow, PlaylistRow, TrackRow};
use slint::{
    platform::{PointerEventButton, WindowEvent},
    ComponentHandle, LogicalPosition, ModelRc, VecModel,
};
use std::{cell::Cell, rc::Rc, time::Duration};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "docs/screenshots".into());
    std::fs::create_dir_all(&output)?;
    let window = MainWindow::new()?;
    playervf::i18n::install(&window);
    playervf::player_themes::install(&window);
    playervf::lyric_appearance::install(&window);
    let presets = playervf::theme_presets::all();
    let theme = playervf::themes::from_settings(&playervf::services::Settings::default());
    playervf::theme_presets::install(&window, "uk", presets[0].css, &theme);
    window.set_lyric_theme_source(presets[0].css.into());
    window.set_lyric_theme_applied(presets[0].css.into());
    window.set_player_theme_style(playervf::player_themes::resolve(&theme, false));
    window.set_player_theme_draft(playervf::player_themes::resolve(&theme, true));
    playervf::lyric_appearance::preview(&window);
    window.set_android_platform(true);
    window.set_lyrics_reduced_motion(true);
    window.set_color_hue(210.);
    window.set_current_title("Android library fixture".into());
    window.set_current_artist("Local audio".into());
    window.set_current_album("Fixture album".into());
    window.set_playlist_destinations(
        Rc::new(VecModel::from(
            (0..12)
                .map(|index| PlaylistRow {
                    id: format!("playlist-{index}").into(),
                    name: format!(
                        "Мій список {} — довга назва для перевірки відступів",
                        index + 1
                    )
                    .into(),
                    detail: format!("{} композицій", index + 3).into(),
                    art: Default::default(),
                })
                .collect::<Vec<_>>(),
        ))
        .into(),
    );
    let rows: ModelRc<TrackRow> = Rc::new(VecModel::from(vec![
        TrackRow {
            title: "Music from device storage".into(),
            artist: "Fixture artist".into(),
            album: "Fixture album".into(),
            path: "/storage/emulated/0/Music/test.wav".into(),
            duration: "0:30".into(),
            ..Default::default()
        };
        8
    ]))
    .into();
    let long_library: ModelRc<TrackRow> = Rc::new(VecModel::from(
        (0..32)
            .map(|i| TrackRow {
                title: format!("Library song {:02}", i + 1).into(),
                artist: "Fixture artist".into(),
                path: format!("/storage/emulated/0/Music/fixture-{i}.wav").into(),
                ..Default::default()
            })
            .collect::<Vec<_>>(),
    ))
    .into();
    let selected = Rc::new(Cell::new(-1));
    window.on_select_track({
        let selected = selected.clone();
        move |index| selected.set(index)
    });
    let queue_rows: ModelRc<TrackRow> = Rc::new(VecModel::from(
        (0..8)
            .map(|index| TrackRow {
                title: format!("Queue fixture {}", index + 1).into(),
                artist: "Fixture artist".into(),
                album: "Queue preview".into(),
                path: format!("/storage/emulated/0/Music/queue-{index}.wav").into(),
                duration: "3:24".into(),
                ..Default::default()
            })
            .collect::<Vec<_>>(),
    ))
    .into();
    let empty_queue: ModelRc<TrackRow> = Rc::new(VecModel::from(Vec::<TrackRow>::new())).into();
    window.set_tracks(rows.clone());
    window.set_library_page_tracks(rows.clone());
    window.set_home_page_tracks(rows.clone());
    window.set_explore_page_tracks(rows.clone());
    window.set_search_page_tracks(rows.clone());
    window.set_liked_page_tracks(rows.clone());
    window.set_lyric_lines(
        Rc::new(VecModel::from(vec![
            LyricRow {
                text: "Коли місто засинає".into(),
                active: true,
                start_ms: 0,
                end_ms: 4000,
                ..Default::default()
            },
            LyricRow {
                text: "Музика залишається з нами".into(),
                start_ms: 4000,
                end_ms: 8000,
                ..Default::default()
            },
            LyricRow {
                text: "І веде крізь ніч".into(),
                start_ms: 8000,
                end_ms: 12000,
                ..Default::default()
            },
        ]))
        .into(),
    );
    window.set_lyrics_timed(true);
    window.set_active_lyric_index(0);
    window.set_duration(180.);
    window.set_position(2.);
    let cases: &[(&str, &str, &str, f32, f32, f32, f32, f32, f32)] = &[
        (
            "account-login",
            "settings",
            "account",
            320.,
            640.,
            40.,
            32.,
            0.,
            0.,
        ),
        (
            "account-basic",
            "settings",
            "account",
            390.,
            844.,
            32.,
            24.,
            0.,
            0.,
        ),
        (
            "account-premium",
            "settings",
            "account",
            320.,
            740.,
            32.,
            24.,
            0.,
            0.,
        ),
        ("home", "home", "", 390., 844., 32., 24., 0., 0.),
        ("home-idle", "home", "", 390., 844., 32., 24., 0., 0.),
        ("library", "library", "", 390., 844., 32., 24., 0., 0.),
        (
            "library-bottom-row",
            "library",
            "",
            320.,
            640.,
            40.,
            32.,
            0.,
            0.,
        ),
        (
            "music-playlists-narrow",
            "playlists",
            "",
            320.,
            640.,
            40.,
            32.,
            0.,
            0.,
        ),
        (
            "settings", "settings", "library", 320., 640., 40., 32., 0., 0.,
        ),
        (
            "settings-overview",
            "settings",
            "",
            390.,
            844.,
            32.,
            24.,
            0.,
            0.,
        ),
        ("search", "search", "", 390., 844., 32., 24., 0., 0.),
        ("search-narrow", "search", "", 320., 640., 40., 32., 0., 0.),
        ("search-wide", "search", "", 430., 932., 32., 24., 0., 0.),
        (
            "search-landscape",
            "search",
            "",
            844.,
            390.,
            0.,
            24.,
            44.,
            0.,
        ),
        ("player", "lyrics", "", 390., 844., 32., 24., 0., 0.),
        ("player-cover", "lyrics", "", 390., 844., 32., 24., 0., 0.),
        ("player-narrow", "lyrics", "", 320., 640., 40., 32., 0., 0.),
        ("player-queue", "lyrics", "", 390., 844., 32., 24., 0., 0.),
        (
            "player-queue-empty",
            "lyrics",
            "",
            390.,
            844.,
            32.,
            24.,
            0.,
            0.,
        ),
        (
            "lyric-tools-phone",
            "lyrics",
            "",
            320.,
            640.,
            40.,
            32.,
            0.,
            0.,
        ),
        (
            "lyric-tools-desktop",
            "lyrics",
            "",
            1440.,
            900.,
            0.,
            0.,
            0.,
            0.,
        ),
        (
            "lyric-tools-landscape",
            "lyrics",
            "",
            844.,
            390.,
            0.,
            24.,
            44.,
            0.,
        ),
        ("player-wide", "lyrics", "", 430., 932., 32., 24., 0., 0.),
        ("player-desktop", "lyrics", "", 1440., 900., 0., 0., 0., 0.),
        ("dialog", "library", "", 320., 640., 40., 32., 0., 0.),
        ("landscape", "library", "", 844., 390., 0., 24., 44., 0.),
        (
            "landscape-settings",
            "settings",
            "library",
            844.,
            390.,
            0.,
            24.,
            44.,
            0.,
        ),
        (
            "language", "settings", "language", 320., 640., 40., 32., 0., 0.,
        ),
        ("tablet", "library", "", 900., 900., 32., 24., 0., 0.),
        ("player-tablet", "lyrics", "", 900., 900., 32., 24., 0., 0.),
        (
            "tablet-settings",
            "settings",
            "",
            900.,
            900.,
            32.,
            24.,
            0.,
            0.,
        ),
        (
            "tablet-dialog",
            "settings",
            "",
            900.,
            900.,
            32.,
            24.,
            0.,
            0.,
        ),
        // Landscape player: the sheet drops its chrome so the lyrics keep height.
        (
            "player-landscape",
            "lyrics",
            "",
            844.,
            390.,
            0.,
            24.,
            44.,
            0.,
        ),
        // A page (not a dialog) with the soft keyboard open: the dock must lift.
        ("page-ime", "library", "", 390., 844., 32., 24., 0., 0.),
        // Tablet/desktop width: the settings column caps at 680px.
        ("tablet-wide", "settings", "", 1180., 900., 0., 0., 0., 0.),
        // Below the compact breakpoint the sidebar collapses itself, so the
        // player header has room for its actions.
        (
            "desktop-compact",
            "library",
            "",
            1000.,
            800.,
            0.,
            0.,
            0.,
            0.,
        ),
        ("player-compact", "lyrics", "", 1100., 800., 0., 0., 0., 0.),
        (
            "player-desktop-compact",
            "lyrics",
            "",
            800.,
            900.,
            0.,
            0.,
            0.,
            0.,
        ),
        ("audio", "settings", "audio", 390., 844., 32., 24., 0., 0.),
        (
            "appearance",
            "settings",
            "appearance",
            320.,
            740.,
            32.,
            24.,
            0.,
            0.,
        ),
        ("playlist", "library", "", 320., 640., 40., 32., 0., 0.),
        (
            "playlist-desktop",
            "library",
            "",
            1440.,
            900.,
            0.,
            0.,
            0.,
            0.,
        ),
        ("dialog-ime", "library", "", 320., 640., 40., 32., 0., 0.),
    ];
    let layout = std::env::var("VEY_UI_LAYOUT").unwrap_or_else(|_| "pc".into());
    let cases: Vec<_> = cases
        .iter()
        .copied()
        .filter(|case| {
            let phone = case.3 - case.7 - case.8 < 800. || case.4 < 600.;
            match layout.as_str() {
                "mobile" => phone,
                "pc" => !phone,
                _ => case.1 != "playlists" && !matches!(case.0, "home-idle" | "library-bottom-row"),
            }
        })
        .collect();
    let weak = window.as_weak();
    let phase = Rc::new(Cell::new(0));
    let index = phase.clone();
    let lyric_bounds = Rc::new(Cell::new((0., 0., 0., 0.)));
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(350),
        move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let step = index.get();
            if step / 3 >= cases.len() {
                slint::quit_event_loop().unwrap();
                return;
            }
            let (name, view, section, width, height, top, bottom, left, right) = cases[step / 3];
            if step % 3 == 0 {
                window
                    .global::<playervf::I18n>()
                    .set_language(if name == "language" { "ja" } else { "uk" }.into());
                window.set_account_signed_in(name == "account-basic" || name == "account-premium");
                window.set_account_premium(name == "account-premium");
                window.set_account_email("fixture@example.test".into());
                window.set_account_api("https://api.example.test".into());
                window.set_account_status("Дані акаунта синхронізовано".into());
                window.set_dialog("".into());
                window.set_search_query(
                    if view == "search" {
                        "Вечірня музика"
                    } else {
                        ""
                    }
                    .into(),
                );
                window.set_safe_top(top);
                window.set_safe_bottom(bottom);
                window.set_safe_left(left);
                window.set_safe_right(right);
                window.set_mobile(width - left - right < 800. || height < 600.);
                window
                    .window()
                    .set_size(slint::LogicalSize::new(width, height));
                window.set_active_view(view.into());
                window.set_current_track_key(
                    if name == "home-idle" { "" } else { "fixture-playing" }.into(),
                );
                window.set_current_title(
                    if name == "home-idle" { "Нічого не грає" } else { "Android library fixture" }.into(),
                );
                window.set_current_artist(
                    if name == "home-idle" { "Виберіть пісню" } else { "Local audio" }.into(),
                );
                window.set_library_page_tracks(if name == "library-bottom-row" {
                    long_library.clone()
                } else {
                    rows.clone()
                });
                selected.set(-1);
                window.set_player_tab(
                    match name {
                        "player-cover" => "cover",
                        "player-queue" | "player-queue-empty" => "queue",
                        _ => "lyrics",
                    }
                    .into(),
                );
                window.set_queue_tracks(if name == "player-queue" {
                    queue_rows.clone()
                } else {
                    empty_queue.clone()
                });
                window.set_queue_current_index(if name == "player-queue" { 2 } else { -1 });
                window.set_player_tools(false);
                window.set_settings_section(section.into());
                if name == "settings-overview" {
                    window.set_volume(1.);
                }
                window.set_color_mode(if section == "appearance" {
                    "background".into()
                } else {
                    "dynamic".into()
                });
                window.invoke_artwork_theme();
                window.set_status(if view == "library" {
                    "Дозвольте доступ до музики й аудіо в запиті Android.".into()
                } else {
                    "".into()
                });
                if name == "dialog" || name == "dialog-ime" || name == "tablet-dialog" {
                    window.set_dialog("source".into());
                }
                if name == "dialog-ime" || name == "page-ime" {
                    window.set_virtual_keyboard_height_override(280.);
                    window.set_virtual_keyboard_top_override(300.);
                } else {
                    window.set_virtual_keyboard_height_override(0.);
                    window.set_virtual_keyboard_top_override(0.);
                }
                if name.starts_with("playlist") {
                    window.set_dialog("add".into());
                }
            } else if step % 3 == 1 {
                if name == "library-bottom-row" {
                    for _ in 0..12 {
                        window.window().dispatch_event(WindowEvent::PointerScrolled {
                            position: LogicalPosition::new(width / 2., top + 146.),
                            delta_x: 0.,
                            delta_y: -180.,
                        });
                    }
                }
                if name.starts_with("lyric-tools-") {
                    lyric_bounds.set((window.get_lyrics_widget_x(), window.get_lyrics_widget_y(), window.get_lyrics_widget_width(), window.get_lyrics_widget_height()));
                    window.set_player_tools(true);
                    if name == "lyric-tools-landscape" {
                        window.set_dialog("lyric-style".into());
                    }
                }
            } else {
                if name.starts_with("lyric-tools-") {
                    let lx = window.get_lyrics_widget_x();
                    let ly = window.get_lyrics_widget_y();
                    let lw = window.get_lyrics_widget_width();
                    let lh = window.get_lyrics_widget_height();
                    let before = lyric_bounds.get();
                    for (old, new) in [before.0, before.1, before.2, before.3].into_iter().zip([lx, ly, lw, lh]) {
                        assert!((old - new).abs() < 1., "player geometry moved: {name} ({before:?} -> {lx}, {ly}, {lw}, {lh})");
                    }
                    assert!(!window.get_lyrics_surface_visible(), "external lyrics must stay below overlay: {name}");
                }
                let size = window
                    .window()
                    .size()
                    .to_logical(window.window().scale_factor());
                assert!(
                    (size.width - width).abs() < 2. && (size.height - height).abs() < 2.,
                    "unexpected viewport for {name}: {size:?}"
                );
                assert!(
                    window.get_stage_x() >= left && window.get_stage_y() >= top,
                    "content overlaps cutout: {name}"
                );
                assert!(
                    window.get_stage_x() + window.get_stage_width() <= size.width - right,
                    "content overlaps right inset: {name}"
                );
                assert!(
                    window.get_stage_y() + window.get_stage_height() <= size.height - bottom,
                    "content overlaps bottom inset: {name}"
                );
                assert_eq!(
                    window.get_mobile(),
                    width - left - right < 800. || height < 600.,
                    "incorrect responsive mode: {name}"
                );
                if name == "player-tablet" {
                    assert_eq!(
                        window.get_lyric_size_effective(),
                        24,
                        "narrow tablet player must cap lyric size to preserve line width"
                    );
                }
                if name == "player-compact" {
                    assert_eq!(
                        window.get_lyric_size_effective(),
                        28,
                        "compact desktop player must cap lyric size to preserve line width"
                    );
                }
                if name == "player-narrow" {
                    assert_eq!(
                        window.get_lyric_size_effective(),
                        32,
                        "narrow phone player must keep the saved lyric size inside the viewport"
                    );
                }
                let image = window.window().take_snapshot().unwrap();
                let scale = window.window().scale_factor();
                let rgba_at = |x: f32, y: f32| {
                    let px = (x * scale).round() as usize;
                    let py = (y * scale).round() as usize;
                    let offset = (py * image.width() as usize + px) * 4;
                    image.as_bytes()[offset..offset + 4].to_vec()
                };
                if !window.get_dialog().is_empty() {
                    // The dialog must stay inside the safe area and above the
                    // software keyboard. A bottom sheet anchors to the
                    // keyboard top; the sheet fill is the widest run of
                    // neutral-100 across the dialog width.
                    let neutral = window.global::<playervf::Tokens>().get_neutral_100();
                    let sheet = vec![neutral.red(), neutral.green(), neutral.blue(), neutral.alpha()];
                    let mut sheet_top = height;
                    let mut sheet_bottom = 0f32;
                    for y in 0..(height as i32) {
                        let row = ((left + 8.) as i32..(width - right - 8.) as i32).step_by(2);
                        let yf = y as f32;
                        let painted = row.into_iter().any(|x| rgba_at(x as f32, yf) == sheet);
                        if painted {
                            if yf < sheet_top {
                                sheet_top = yf;
                            }
                            sheet_bottom = yf;
                        }
                    }
                    assert!(
                        sheet_bottom > sheet_top,
                        "dialog sheet is not painted: {name}"
                    );
                    assert!(
                        sheet_bottom <= height - bottom + 0.5,
                        "dialog sheet escapes the safe area: {name} bottom {sheet_bottom}"
                    );
                    let keyboard_top = if name == "dialog-ime" { 300. } else { height - bottom };
                    assert!(
                        sheet_bottom <= keyboard_top + 0.5,
                        "dialog footer sits under the keyboard: {name} bottom {sheet_bottom} keyboard {keyboard_top}"
                    );
                }
                if layout == "mobile" && name == "player-queue" {
                    // Queue uses the player's open backdrop instead of a solid card,
                    // and tints the active track row so it stands out immediately.
                    let idle_row = rgba_at(width * 0.55, top + 142.);
                    let active_row = rgba_at(width * 0.55, top + 256.);
                    assert_ne!(
                        idle_row,
                        [24, 24, 24, 255],
                        "mobile player queue must not sit inside a solid #181818 box"
                    );
                    assert_ne!(
                        active_row, idle_row,
                        "active queue row must keep a visible tinted highlight"
                    );
                }
                if layout == "mobile" && view != "lyrics" && window.get_dialog().is_empty() {
                    let keyboard_top = if name == "page-ime" { 300. } else { height };
                    let page_bottom = (height - bottom).min(keyboard_top);
                    let dock_height = if height - top - bottom < 500. { 52. } else { 60. };
                    let middle = (width + left - right) / 2.;
                    assert!(
                        (window.get_stage_y() + window.get_stage_height() - page_bottom).abs() < 0.5,
                        "the page should fill the safe area behind the overlay: {name}"
                    );
                    if name == "home-idle" {
                        let dock_center = page_bottom - dock_height / 2.;
                        let dock = rgba_at(left + 3., dock_center);
                        assert_ne!(dock, rgba_at(middle, page_bottom + 2.),
                            "the idle mini player should always sit on top of the page: {name}");
                        assert_eq!(dock, rgba_at(width - right - 3., dock_center),
                            "the idle miniplayer should reach both safe side edges: {name}");
                    } else {
                        let dock_center = page_bottom - dock_height / 2.;
                        let dock = rgba_at(left + 3., dock_center);
                        assert_ne!(dock, rgba_at(middle, page_bottom + 2.),
                            "the mini player should sit on top of the page: {name}");
                        assert_eq!(dock, rgba_at(width - right - 3., dock_center),
                            "the miniplayer should reach both safe side edges: {name}");
                    }
                    if matches!(view, "home" | "library" | "playlists") {
                        assert!(
                            window.get_stage_y() <= top + 44.5,
                            "music content should start below one compact toolbar: {name}"
                        );
                    }
                    if view == "library" {
                        // Sample inside the list. A separate sorting row would push
                        // the list below this point.
                        let surface =
                            window.global::<playervf::Tokens>().get_neutral_100();
                        let expected = vec![
                            surface.red(),
                            surface.green(),
                            surface.blue(),
                            surface.alpha(),
                        ];
                        assert_eq!(
                            rgba_at(left + 16., top + 88.),
                            expected,
                            "library list starts too far below the toolbar: {name}"
                        );
                    }
                    if name == "library-bottom-row" {
                        let position = LogicalPosition::new(middle, page_bottom - dock_height - 32.);
                        window.window().dispatch_event(WindowEvent::PointerPressed {
                            position,
                            button: PointerEventButton::Left,
                        });
                        window.window().dispatch_event(WindowEvent::PointerReleased {
                            position,
                            button: PointerEventButton::Left,
                        });
                        assert_eq!(
                            selected.get(), 31,
                            "the final library song should be tappable above the floating player"
                        );
                    }
                }
                if view == "settings" {
                    let gutter = if layout == "mobile" || window.get_mobile() { 24. } else { 48. };
                    let column = window.get_settings_column_width();
                    let expected_column = (window.get_stage_width() - gutter).clamp(0., 680.);
                    assert!(
                        (column - expected_column).abs() < 0.5,
                        "settings column is {column}, expected {expected_column}: {name}"
                    );
                }
                if !window.get_mobile() {
                    // The rail collapses itself below 1180px and opens back up
                    // above it; a manual toggle is the only way to override.
                    let expected_collapsed = width - left - right < 1180.;
                    assert_eq!(
                        window.get_sidebar_collapsed(),
                        expected_collapsed,
                        "sidebar auto-collapse: {name}"
                    );
                    // The player header drops its fixed-width pill and radio
                    // spacer once the content column is narrower than 1120px.
                    let sidebar = if expected_collapsed { 72. } else { 240. };
                    let expected_player_compact = width - left - right - 32. - sidebar < 1120.;
                    assert_eq!(
                        window.get_player_header_compact(),
                        expected_player_compact,
                        "player header compact mode: {name}"
                    );
                    // Desktop dock: the 24px progress track sits at the top of the
                    // 80px edge-to-edge dock and the transport row fills the rest. The UI
                    // rework offset the row by the mobile 44px seek band, which
                    // left the dock empty and clipped the controls at its bottom.
                    if window.get_dialog().is_empty() {
                        let dock_height =
                            window.global::<playervf::Tokens>().get_metric_player_height();
                        let dock_top = height - bottom - dock_height;
                        let fill = window.global::<playervf::Tokens>().get_neutral_0();
                        let expected_fill =
                            vec![fill.red(), fill.green(), fill.blue(), fill.alpha()];
                        let mid = dock_top + dock_height / 2.;
                        let content = ((left + 20.) as i32..(width - right - 20.) as i32)
                            .step_by(2)
                            .filter(|x| rgba_at(*x as f32, mid) != expected_fill)
                            .count();
                        assert!(
                            content > 8,
                            "desktop dock transport row is clipped or missing: {name}"
                        );
                    }
                }
                image::save_buffer(
                    std::path::Path::new(&output).join(format!("android-insets-{name}.png")),
                    image.as_bytes(),
                    image.width(),
                    image.height(),
                    image::ColorType::Rgba8,
                )
                .unwrap();
                if name == "settings-overview" && layout == "mobile" {
                    let click = |x, y| {
                        let position = LogicalPosition::new(x, y);
                        window.window().dispatch_event(WindowEvent::PointerPressed {
                            position,
                            button: PointerEventButton::Left,
                        });
                        window.window().dispatch_event(WindowEvent::PointerReleased {
                            position,
                            button: PointerEventButton::Left,
                        });
                    };
                    let body_y = window.get_stage_y();
                    click(width * 0.35, body_y + 188.);
                    assert!(window.get_volume() < 0.6, "volume should work on the overview");
                    click(width / 2., body_y + 392.);
                    assert!(!window.get_lyrics_reduced_motion(), "the overview switch should update motion");
                    click(width / 2., body_y + 392.);
                    assert!(window.get_lyrics_reduced_motion(), "the switch should toggle back");
                    click(width / 2., body_y + 336.);
                    assert_eq!(window.get_settings_section(), "appearance");
                    click(24., top + 22.);
                    assert_eq!(window.get_settings_section(), "", "Back should return to the overview");
                }
                println!("PASS {name}: {width}x{height}, insets {top}/{bottom}/{left}/{right}");
            }
            index.set(step + 1);
        },
    );
    window.run()?;
    Ok(())
}
