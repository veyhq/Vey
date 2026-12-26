use super::*;
pub(super) fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(v)))
}

/// Optional real artwork for local visual QA; never read user data by default.
/// `slint::Image` is single-threaded, so the cache is thread-local.
pub(super) fn artwork() -> &'static [slint::Image] {
    thread_local! {
        static ART: RefCell<Option<&'static [slint::Image]>> = const { RefCell::new(None) };
    }
    ART.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            let images: Vec<slint::Image> = std::env::var_os("VEY_SCREENSHOT_ART_DIR")
                .and_then(|dir| std::fs::read_dir(dir).ok())
                .map(|files| {
                    let mut files: Vec<_> = files.flatten().map(|f| f.path()).collect();
                    files.sort();
                    files
                        .iter()
                        .filter_map(|p| slint::Image::load_from_path(p).ok())
                        .take(12)
                        .collect()
                })
                .unwrap_or_default();
            *slot = Some(Box::leak(images.into_boxed_slice()));
        }
        slot.unwrap()
    })
}

pub(super) fn art_at(art: &[slint::Image], index: usize) -> slint::Image {
    art.get(index % art.len().max(1))
        .cloned()
        .unwrap_or_default()
}

/// Long, mixed-script titles keep overflow and ellipsis behaviour honest.
pub(super) const TRACKS: [(&str, &str); 12] = [
    ("Bang Bang Bang", "BBpanzu"),
    ("Монополія", "Монеточка"),
    ("Toxic Gossip Train (feat. Kasane Teto)", "Snappydoodle"),
    ("Bumble Bee", "Bambee"),
    ("Remember son, dying is gay meme…", "NemTom"),
    ("WORLDWIDE ROCKSTARS", "MonochroMenace"),
    ("Run Rabbit (Russian Cover)", "VOL'ume"),
    ("次元通信", "AnythingBecomeMoe"),
    ("私の歯医者さん - My Dentist", "Yukopi"),
    ("О Житомир це не Місто", "Ponchik"),
    ("Blue Bird (Ukrainian Version)", "Nick Vershynin"),
    ("Василина (feat. Іван Попович)", "DZIDZIO"),
];

pub(super) fn track_rows(art: &[slint::Image]) -> Vec<TrackRow> {
    TRACKS
        .iter()
        .enumerate()
        .map(|(i, (title, artist))| TrackRow {
            title: (*title).into(),
            artist: (*artist).into(),
            album: (*title).into(),
            duration: format!("{}:{:02}", 2 + i % 3, 7 + i % 50).into(),
            path: format!("fixture://{i}").into(),
            art: art_at(art, i),
            liked: i % 3 == 0,
            downloaded: i % 4 == 0,
            ..Default::default()
        })
        .collect()
}

pub(super) fn playlist_rows(art: &[slint::Image]) -> Vec<PlaylistRow> {
    [
        ("liked", "Музика, яка сподобалась", "Створено автоматично"),
        ("ss", "ss", "11 композицій"),
        ("ds", "ds", "Локальний список"),
        (
            "long",
            "Подорожі та міста — довгий плейлист",
            "8 композицій",
        ),
    ]
    .iter()
    .enumerate()
    .map(|(i, (id, name, detail))| PlaylistRow {
        id: (*id).into(),
        name: (*name).into(),
        detail: (*detail).into(),
        art: art_at(art, i),
    })
    .collect()
}

pub(super) fn home_shelves(art: &[slint::Image]) -> Vec<HomeShelfRow> {
    let songs = |from: usize, to: usize| -> ModelRc<HomeItemRow> {
        model(
            (from..to)
                .map(|i| HomeItemRow {
                    key: format!("fixture://{i}").into(),
                    art_key: format!("fixture://{i}").into(),
                    title: TRACKS[i % TRACKS.len()].0.into(),
                    subtitle: TRACKS[i % TRACKS.len()].1.into(),
                    kind: "song".into(),
                    duration: "".into(),
                    art: art_at(art, i),
                })
                .collect(),
        )
    };
    let cards = |from: usize, to: usize, kind: &str| -> ModelRc<HomeItemRow> {
        model(
            (from..to)
                .map(|i| HomeItemRow {
                    key: format!("{kind}-{i}").into(),
                    art_key: format!("{kind}-{i}").into(),
                    title: TRACKS[i % TRACKS.len()].0.into(),
                    subtitle: TRACKS[(i + 3) % TRACKS.len()].1.into(),
                    kind: kind.into(),
                    duration: if kind == "video" {
                        "3:24".into()
                    } else {
                        "".into()
                    },
                    art: art_at(art, i + 1),
                })
                .collect(),
        )
    };
    vec![
        HomeShelfRow {
            key: "again".into(),
            title: "Послухати знову".into(),
            subtitle: "Ваша музика".into(),
            kind: "quick".into(),
            items: songs(0, 8),
        },
        HomeShelfRow {
            key: "new".into(),
            title: "Нове для вас".into(),
            subtitle: "На основі ваших добірок".into(),
            kind: "album".into(),
            items: cards(0, 6, "album"),
        },
        HomeShelfRow {
            key: "artists".into(),
            title: "Виконавці".into(),
            subtitle: "Схожі на ваші".into(),
            kind: "artist".into(),
            items: cards(2, 8, "artist"),
        },
        HomeShelfRow {
            key: "video".into(),
            title: "Відео".into(),
            subtitle: "Кліпи та виступи".into(),
            kind: "video".into(),
            items: cards(0, 4, "video"),
        },
    ]
}

pub(super) fn catalog_shelves(art: &[slint::Image]) -> Vec<HomeShelfRow> {
    let items = |from: usize, to: usize, kind: &str| -> ModelRc<HomeItemRow> {
        model(
            (from..to)
                .map(|i| HomeItemRow {
                    key: format!("{kind}-{i}").into(),
                    art_key: format!("{kind}-{i}").into(),
                    title: TRACKS[i % TRACKS.len()].0.into(),
                    subtitle: TRACKS[(i + 5) % TRACKS.len()].1.into(),
                    kind: kind.into(),
                    duration: "".into(),
                    art: art_at(art, i + 2),
                })
                .collect(),
        )
    };
    vec![
        HomeShelfRow {
            key: "albums".into(),
            title: "Альбоми".into(),
            subtitle: "Найближчі до вас".into(),
            kind: "album".into(),
            items: items(0, 6, "album"),
        },
        HomeShelfRow {
            key: "songs".into(),
            title: "Пісні".into(),
            subtitle: "Готове до прослуховування".into(),
            kind: "song".into(),
            items: items(0, 8, "song"),
        },
    ]
}

pub(super) fn collections(art: &[slint::Image]) -> Vec<LibraryCollectionRow> {
    TRACKS
        .iter()
        .enumerate()
        .map(|(i, (title, artist))| LibraryCollectionRow {
            kind: if i % 3 == 0 {
                "artist".into()
            } else if i % 3 == 1 {
                "album".into()
            } else {
                "playlist".into()
            },
            key: format!("collection-{i}").into(),
            title: (*title).into(),
            subtitle: (*artist).into(),
            count: (i % 9) as i32 + 1,
            art: art_at(art, i),
        })
        .collect()
}

pub(super) fn lyric_rows() -> Vec<LyricRow> {
    [
        ("Поховалися стежки", "", "The paths have hidden away"),
        (
            "Знов не знаю, куди йти",
            "(куди йти…)",
            "Again I don't know where to go",
        ),
        (
            "Все навколо є не тим",
            "",
            "Everything around is not the same",
        ),
        (
            "Але музика лишається",
            "(лишається з нами)",
            "But the music remains",
        ),
        ("Знову місто засинає", "", "The city falls asleep again"),
        ("Ми залишимось на хвилі", "", "We will stay on the wave"),
        ("І нехай звучить ця пісня", "", "And let this song play on"),
    ]
    .iter()
    .enumerate()
    .map(|(i, (t, bg, tr))| LyricRow {
        start_ms: 105000 + i as i32 * 2000,
        end_ms: 107000 + i as i32 * 2000,
        words: model(
            t.split_inclusive(' ')
                .enumerate()
                .map(|(wi, word)| WordRow {
                    text: word.into(),
                    start_ms: 105000 + i as i32 * 2000 + wi as i32 * 300,
                    end_ms: 105300 + i as i32 * 2000 + wi as i32 * 300,
                    background: false,
                    ..Default::default()
                })
                .chain((!bg.is_empty()).then(|| WordRow {
                    text: (*bg).into(),
                    start_ms: 105000 + i as i32 * 2000,
                    end_ms: 107000 + i as i32 * 2000,
                    background: true,
                    ..Default::default()
                }))
                .collect(),
        ),
        text: (*t).into(),
        background_text: (*bg).into(),
        translation: (*tr).into(),
        romanization: if i == 1 {
            "Znov ne znaiu, kudy yty".into()
        } else {
            "".into()
        },
        ..Default::default()
    })
    .collect()
}

pub(super) fn instrumental_rows() -> Vec<LyricRow> {
    vec![LyricRow {
        start_ms: 105000,
        end_ms: 115000,
        instrumental: true,
        ..Default::default()
    }]
}

/// Everything the fixture renders, with no track loaded and no page decoration.
pub(super) fn base(w: &MainWindow) {
    let art = artwork();
    if let Some(cover) = art.first() {
        w.set_current_art(cover.clone());
    }
    w.set_position(107.7);
    w.set_lyrics_position(107700);
    w.set_duration(223.);
    w.set_time_label("1:47 / 3:43".into());
    w.set_player_state("stopped".into());
    w.set_current_title("Нічого не грає".into());
    w.set_current_artist("Виберіть пісню".into());
    w.set_current_album("".into());
    w.set_current_track_key("".into());
    w.set_current_video_id("".into());
    w.set_current_clip_video_id("".into());
    w.set_current_liked(false);
    w.set_current_disliked(false);
    w.set_current_downloaded(false);
    w.set_current_downloading(false);
    w.set_current_download_progress(-1);
    w.set_current_local(false);
    w.set_tracks(model(track_rows(art)));
    w.set_playlists(model(playlist_rows(art)));
    w.set_playlist_destinations(w.get_playlists());
    w.set_playlist_title("Новий плейлист".into());
    w.set_playlist_detail("".into());
    w.set_playlist_art(slint::Image::default());
    w.set_playlist_public(false);
    w.set_adding_to_new_playlist(false);
    w.set_bulk_adding_to_new_playlist(false);
    w.set_lyric_lines(model(lyric_rows()));
    w.set_active_lyric_index(1);
    w.set_lyrics_timed(true);
    w.set_lyrics_word_timed(true);
    w.set_providers(model(vec![
        "Musixmatch · word".into(),
        "LRCLib · synced".into(),
    ]));
    w.set_provider_index(0);
    w.set_lyrics_status("Musixmatch · синхронізовані слова".into());
    w.set_lyrics_enrichment_status("".into());
    w.set_lyrics_credits("".into());
    w.set_lyrics_paste("".into());
    w.set_lyrics_stage(false);
    w.set_lyrics_passive_scroll(false);
    w.set_lyrics_reduced_motion(false);
    w.set_lyrics_romanization(true);
    w.set_lyrics_translation(true);
    w.set_lyrics_secondary_gap(0.65);
    w.set_lyrics_translation_language("auto".into());
    w.set_lyrics_disable_richsync(false);
    w.set_lyrics_offset(0);
    w.set_lyric_size(48.);
    w.set_lyric_weight(700);
    w.set_lyric_active(w.global::<Tokens>().get_ink_100());
    w.set_lyric_inactive(w.global::<Tokens>().get_ink_300());
    w.set_theme_entire_player(true);
    w.set_theme_entire_player_draft(true);
    w.set_lyric_theme_source(preset_css(0).into());
    w.set_lyric_theme_applied(preset_css(0).into());
    w.set_lyric_font_family("".into());
    w.set_lyric_font_applied("".into());
    w.set_lyric_preset_index(0);
    w.set_lyric_style_status("".into());
    w.set_lyric_draft_valid(true);
    w.set_lyric_font_import_supported(false);
    w.set_native_text_gradients(true);
    w.set_stable_fill(false);
    w.set_navigation_blur(true);
    w.set_home_shelves(model(home_shelves(art)));
    w.set_catalog_shelves(model(catalog_shelves(art)));
    w.set_home_filters(model(
        ["all", "for-you", "focus", "relax", "energy"]
            .iter()
            .map(|s| (*s).into())
            .collect(),
    ));
    w.set_home_catalog_loading(false);
    w.set_home_catalog_failed(false);
    w.set_home_revision(1);
    w.set_home_recommendation_loading(false);
    w.set_home_recommendation_failed(false);
    w.set_home_recommendation_personalized(true);
    w.set_home_recommendation_tracks(model(track_rows(art)));
    w.set_explore_loading(false);
    w.set_explore_failed(false);
    w.set_catalog_title("".into());
    w.set_catalog_kind("".into());
    w.set_catalog_subtitle("".into());
    w.set_catalog_art(slint::Image::default());
    w.set_catalog_track_count(0);
    w.set_catalog_from_home(false);
    w.set_catalog_current_id("".into());
    w.set_catalog_current_json("".into());
    w.set_catalog_parent_id("".into());
    w.set_catalog_parent_json("".into());
    w.set_library_category_index(0);
    w.set_library_filter_index(0);
    w.set_library_sort_index(0);
    w.set_library_query("".into());
    w.set_library_collections(model(collections(art)));
    w.set_library_collections_loading(false);
    w.set_library_total_count(TRACKS.len() as i32);
    w.set_library_selected_count(0);
    w.set_library_selection_all_liked(false);
    w.set_library_scanning(false);
    w.set_library_source_status("".into());
    w.set_library_action_index(-1);
    w.set_library_action_missing(false);
    w.set_library_action_reorderable(false);
    w.set_track_action_route("".into());
    w.set_track_action_from_queue(false);
    w.set_queue_tracks(model(track_rows(art)));
    w.set_queue_current_index(-1);
    w.set_sources(model(vec!["C:\\Music".into(), "D:\\Sounds".into()]));
    w.set_search_query("".into());
    w.set_status("".into());
    w.set_music_supported(true);
    w.set_connection_provider(0);
    w.set_music_link("".into());
    w.set_music_status("".into());
    w.set_music_busy(false);
    w.set_music_auto_sync(false);
    w.set_youtube_account("".into());
    w.set_account_signed_in(false);
    w.set_account_name("".into());
    w.set_account_email("".into());
    w.set_account_api("".into());
    w.set_account_password("".into());
    w.set_account_nickname("".into());
    w.set_account_bio("".into());
    w.set_account_discord("".into());
    w.set_account_created_at("".into());
    w.set_account_avatar(slint::Image::default());
    w.set_account_current_password("".into());
    w.set_account_new_password("".into());
    w.set_account_status("".into());
    w.set_account_verification_url("".into());
    w.set_account_verification_page("".into());
    w.set_account_user_code("".into());
    w.set_account_seconds_left(0);
    w.set_account_manual(false);
    w.set_account_premium(false);
    w.set_account_busy(false);
    w.set_account_auto_sync(true);
    w.set_account_auto_upload(false);
    w.set_account_local_files(model(Vec::<slint::SharedString>::new()));
    w.set_account_cloud_files(model(Vec::<slint::SharedString>::new()));
    w.set_account_local_index(-1);
    w.set_account_cloud_index(-1);
    w.set_volume(0.72);
    w.set_color_mode("dynamic".into());
    w.set_color_hue(85.);
    w.set_art_mode("cover".into());
    w.set_rate(1.);
    w.set_shuffle(false);
    w.set_repeat_mode("off".into());
    w.set_home_layout(0);
    w.set_home_rotate(false);
    w.set_focus_player(false);
    w.set_expanded_player(false);
    w.set_player_tools(false);
    w.set_player_tab("lyrics".into());
    w.set_sidebar_collapsed(false);
    w.set_narrow_menu(false);
    w.set_lyrics_offset(0);
    w.set_video_ready(false);
    w.set_video_position(-1.);
    w.set_match_title("".into());
    w.set_match_artist("".into());
    w.set_match_album("".into());
    w.set_source_kind("folder".into());
    w.set_app_version(env!("CARGO_PKG_VERSION").into());
    w.global::<I18n>().set_language("uk".into());
    let presets = crate::theme_presets::all();
    let theme = crate::themes::from_settings(&crate::services::Settings::default());
    crate::theme_presets::install(w, "uk", presets[0].css, &theme);
    w.set_lyric_theme_source(presets[0].css.into());
    w.set_lyric_theme_applied(presets[0].css.into());
    w.set_player_theme_style(crate::player_themes::resolve(&theme, false));
    w.set_player_theme_draft(crate::player_themes::resolve(&theme, true));
}

pub(super) fn preset_css(index: usize) -> String {
    crate::theme_presets::all()
        .get(index)
        .map_or(String::new(), |p| p.css.to_string())
}

pub(super) fn playing(w: &MainWindow) {
    base(w);
    let art = artwork();
    w.set_player_state("playing".into());
    w.set_current_title("Монополія".into());
    w.set_current_artist("Монеточка".into());
    w.set_current_album("Молитвы. Анекдоты. Тосты.".into());
    w.set_current_track_key("fixture://1".into());
    w.set_current_liked(true);
    w.set_current_local(true);
    w.set_current_downloaded(true);
    if let Some(cover) = art.get(1) {
        w.set_current_art(cover.clone());
    }
    w.set_queue_current_index(1);
}

pub(super) fn s_base(w: &MainWindow) {
    base(w);
}

pub(super) fn s_playing(w: &MainWindow) {
    playing(w);
}

pub(super) fn s_catalog(w: &MainWindow) {
    playing(w);
    let art = artwork();
    w.set_catalog_title("Монеточка".into());
    w.set_catalog_kind("artist".into());
    w.set_catalog_subtitle("Виконавець".into());
    w.set_catalog_art(art_at(art, 1));
    w.set_catalog_track_count(TRACKS.len() as i32);
    w.set_catalog_from_home(true);
    w.set_catalog_current_id("artist-1".into());
}

pub(super) fn s_library(w: &MainWindow) {
    base(w);
    w.set_library_category_index(0);
}

pub(super) fn s_library_albums(w: &MainWindow) {
    base(w);
    w.set_library_category_index(1);
}

pub(super) fn s_library_artists(w: &MainWindow) {
    base(w);
    w.set_library_category_index(2);
}

pub(super) fn s_library_playlists(w: &MainWindow) {
    base(w);
    w.set_library_category_index(3);
}

pub(super) fn s_library_downloads(w: &MainWindow) {
    base(w);
    w.set_library_category_index(4);
}

pub(super) fn s_library_selection(w: &MainWindow) {
    base(w);
    let art = artwork();
    let mut rows = track_rows(art);
    for (i, row) in rows.iter_mut().enumerate() {
        row.selected = i < 3;
        row.liked = i % 2 == 0;
    }
    w.set_tracks(model(rows));
    w.set_library_selected_count(3);
    w.set_library_selection_all_liked(false);
}

pub(super) fn s_liked(w: &MainWindow) {
    base(w);
    let art = artwork();
    let mut rows = track_rows(art);
    for (i, row) in rows.iter_mut().enumerate() {
        row.liked = i % 2 == 0;
    }
    w.set_tracks(model(rows));
}

pub(super) fn s_search(w: &MainWindow) {
    base(w);
    w.set_search_query("Монополія".into());
}

pub(super) fn s_queue(w: &MainWindow) {
    playing(w);
    w.set_queue_current_index(1);
}

pub(super) fn s_settings(w: &MainWindow) {
    base(w);
}

pub(super) fn s_account(w: &MainWindow) {
    base(w);
    w.set_account_signed_in(true);
    w.set_account_name("Олександр Вей".into());
    w.set_account_email("oleksandr@vey.example".into());
    w.set_account_nickname("sasha".into());
    w.set_account_bio("Слухаю усе підряд — від синтвейва до українського панку.".into());
    w.set_account_discord("sasha#0001".into());
    w.set_account_created_at("15.01.2026".into());
    w.set_account_premium(true);
    w.set_account_auto_sync(true);
    w.set_account_local_files(model(vec![
        "C:\\Music\\Монополія.mp3".into(),
        "C:\\Music\\Bang Bang Bang.mp3".into(),
    ]));
    w.set_account_cloud_files(model(vec![
        "yt://dQw4w9WgXcQ".into(),
        "yt://9bZkp7q19f0".into(),
    ]));
}

pub(super) fn s_language(w: &MainWindow) {
    base(w);
    w.global::<I18n>().set_language("en".into());
}

pub(super) fn s_appearance(w: &MainWindow) {
    base(w);
    w.set_color_mode("dynamic".into());
    w.set_color_hue(85.);
}

pub(super) fn s_appearance_static(w: &MainWindow) {
    base(w);
    w.set_color_mode("static".into());
    w.set_color_hue(210.);
}

pub(super) fn s_audio(w: &MainWindow) {
    base(w);
    w.set_volume(0.72);
}

pub(super) fn s_lyrics_settings(w: &MainWindow) {
    base(w);
    w.set_lyrics_provider("auto".into());
    w.set_lyrics_romanization(true);
    w.set_lyrics_translation(true);
    w.set_lyrics_translation_language("uk".into());
    w.set_lyrics_secondary_gap(0.65);
}

pub(super) fn s_library_settings(w: &MainWindow) {
    base(w);
    w.set_library_total_count(TRACKS.len() as i32);
    w.set_library_source_status("2 джерела · 12 композицій".into());
}

pub(super) fn s_data(w: &MainWindow) {
    base(w);
    w.set_account_signed_in(true);
    w.set_account_email("oleksandr@vey.example".into());
    w.set_account_local_files(model(vec![
        "C:\\Music\\Монополія.mp3".into(),
        "C:\\Music\\Bang Bang Bang.mp3".into(),
        "C:\\Music\\Bumble Bee.mp3".into(),
    ]));
    w.set_account_cloud_files(model(vec![
        "yt://dQw4w9WgXcQ".into(),
        "yt://9bZkp7q19f0".into(),
    ]));
    w.set_account_local_index(0);
    w.set_account_cloud_index(0);
}

pub(super) fn s_about(w: &MainWindow) {
    base(w);
    w.set_app_version(env!("CARGO_PKG_VERSION").into());
}

pub(super) fn s_playlist(w: &MainWindow) {
    base(w);
    w.set_playlist_title("Подорожі та міста".into());
    w.set_playlist_detail("12 композицій · Ви · змінено сьогодні".into());
    w.set_playlist_art(art_at(artwork(), 3));
    w.set_playlist_public(true);
}

pub(super) fn s_narrow_menu(w: &MainWindow) {
    s_base(w);
    w.set_narrow_menu(true);
}

pub(super) fn s_lyrics_standard(w: &MainWindow) {
    playing(w);
    w.set_focus_player(false);
    w.set_expanded_player(false);
    w.set_player_tools(false);
    w.set_lyrics_stage(false);
    w.set_lyric_lines(model(lyric_rows()));
}

pub(super) fn s_nowplaying(w: &MainWindow) {
    s_lyrics_standard(w);
    w.set_focus_player(true);
}

pub(super) fn s_lyrics_tools(w: &MainWindow) {
    s_lyrics_standard(w);
    w.set_player_tools(true);
}

pub(super) fn s_lyrics_stage(w: &MainWindow) {
    s_lyrics_standard(w);
    w.set_lyrics_stage(true);
}

pub(super) fn s_lyrics_instrumental(w: &MainWindow) {
    s_lyrics_standard(w);
    w.set_lyric_lines(model(instrumental_rows()));
}

pub(super) fn s_lyrics_editor(w: &MainWindow) {
    s_lyrics_standard(w);
    w.set_lyrics_paste("[00:01.00]<00:01.00>Hello <00:02.00>world\n[00:03.00]Another line".into());
}

pub(super) fn s_lyrics_expanded(w: &MainWindow) {
    s_lyrics_standard(w);
    w.set_expanded_player(true);
}

pub(super) fn s_dialog_add(w: &MainWindow) {
    base(w);
    w.set_library_action_index(0);
    w.set_track_action_route("library".into());
}

pub(super) fn s_dialog_bulk_add(w: &MainWindow) {
    base(w);
    w.set_library_selected_count(3);
    w.set_library_action_index(0);
}

pub(super) fn s_dialog_confirm_library_remove(w: &MainWindow) {
    base(w);
    w.set_library_selected_count(2);
}

pub(super) fn s_dialog_connections(w: &MainWindow) {
    base(w);
    w.set_connection_provider(1);
    w.set_music_link("https://music.youtube.com/watch?v=dQw4w9WgXcQ".into());
    w.set_music_status("Підключено".into());
    w.set_music_supported(true);
    w.set_youtube_account("oleksandr@vey.example".into());
    w.set_account_signed_in(true);
    w.set_account_name("Олександр Вей".into());
}

pub(super) fn s_dialog_create(w: &MainWindow) {
    base(w);
}

pub(super) fn s_dialog_home_layout(w: &MainWindow) {
    base(w);
    w.set_home_layout(1);
}

pub(super) fn s_dialog_lyric_style(w: &MainWindow) {
    base(w);
    let presets = crate::theme_presets::all();
    w.set_lyric_theme_source(presets[0].css.into());
    w.set_lyric_theme_applied(presets[0].css.into());
    w.set_lyric_preset_index(0);
    w.set_theme_entire_player_draft(true);
    w.set_lyric_font_family("".into());
    w.set_lyric_font_applied("".into());
    w.set_lyric_draft_size(48.);
    w.set_lyric_draft_weight(700);
    w.set_lyric_preview_rows(model(Vec::<VeyLrcRow>::new()));
}

pub(super) fn s_dialog_match(w: &MainWindow) {
    base(w);
    w.set_match_title("Монополія".into());
    w.set_match_artist("Монеточка".into());
    w.set_match_album("Молитвы. Анекдоты. Тосты.".into());
}

pub(super) fn s_dialog_music_import(w: &MainWindow) {
    base(w);
    w.set_account_local_files(model(vec![
        "C:\\Music\\Монополія.mp3".into(),
        "C:\\Music\\Bang Bang Bang.mp3".into(),
        "C:\\Music\\Bumble Bee.mp3".into(),
        "C:\\Music\\Toxic Gossip Train.mp3".into(),
    ]));
    w.set_account_cloud_files(model(vec![
        "yt://dQw4w9WgXcQ".into(),
        "yt://9bZkp7q19f0".into(),
    ]));
    w.set_account_local_index(0);
    w.set_account_cloud_index(0);
}

pub(super) fn s_dialog_paste(w: &MainWindow) {
    base(w);
    w.set_lyrics_paste("[00:01.00]<00:01.00>Hello <00:02.00>world\n[00:03.00]Another line".into());
}

pub(super) fn s_dialog_rename_playlist(w: &MainWindow) {
    s_playlist(w);
}

pub(super) fn s_dialog_source(w: &MainWindow) {
    base(w);
    w.set_source_kind("folder".into());
}

pub(super) fn s_dialog_track_actions(w: &MainWindow) {
    base(w);
    w.set_library_action_index(0);
    w.set_library_action_reorderable(true);
    w.set_track_action_route("playlist".into());
    w.set_track_action_from_queue(false);
}
