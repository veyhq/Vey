use super::*;

pub(super) fn model<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    Rc::new(VecModel::from(rows)).into()
}

pub(super) fn install_frame_trace(
    w: &MainWindow,
    trace: Option<crate::player_debug::Recorder>,
) -> bool {
    let enabled = trace.is_some();
    let weak = w.as_weak();
    let mut last_frame: Option<(String, web_time::Instant)> = None;
    let mut render_start: Option<(String, web_time::Instant)> = None;
    let frame_trace = trace.clone();
    let result = w.window().set_rendering_notifier(move |state, _| {
        if !enabled {
            return;
        }
        let now = web_time::Instant::now();
        match state {
            slint::RenderingState::BeforeRendering => {
                let route = weak.upgrade().map_or_else(
                    || "closed/closed".to_owned(),
                    |window| format!("{}/{}", window.get_active_view(), window.get_player_tab()),
                );
                if let Some((previous_route, previous)) = last_frame.take() {
                    if route == previous_route {
                        if let Some(trace) = &frame_trace {
                            trace.record(
                                &route,
                                "frame_interval",
                                now.duration_since(previous).as_secs_f64() * 1000.,
                            );
                        }
                    }
                }
                last_frame = Some((route.clone(), now));
                render_start = Some((route, now));
            }
            slint::RenderingState::AfterRendering => {
                if let Some((route, started)) = render_start.take() {
                    if let Some(trace) = &frame_trace {
                        trace.record(
                            &route,
                            "renderer_callback",
                            now.duration_since(started).as_secs_f64() * 1000.,
                        );
                    }
                }
            }
            _ => {}
        }
    });
    if enabled {
        eprintln!("[player-debug] frame capture is connected to the async recorder");
    }
    !matches!(result, Err(slint::SetRenderingNotifierError::Unsupported))
}

// Do not replace a sung line with a future cue. Preserve genuine vocal overlaps.
pub(super) fn sung_stage(
    timeline: &Timeline,
    active: &[usize],
    time: i64,
) -> braccato_slint::StageSelection {
    let current = timeline.latest_started(time);
    let previous = active
        .iter()
        .rev()
        .copied()
        .find(|i| current.is_some_and(|c| *i < c));
    braccato_slint::StageSelection { current, previous }
}

pub(super) fn part(p: crate::WordRow) -> LyricPart {
    LyricPart {
        start_time_ms: p.start_ms as f64,
        duration_ms: (p.end_ms - p.start_ms).max(0) as f64,
        words: p.text.to_string(),
        is_background: Some(p.background),
        explicit: Some(p.explicit),
    }
}

pub(super) fn document(source: &ModelRc<LyricRow>, disable_words: bool) -> Vec<Lyric> {
    (0..source.row_count())
        .filter_map(|i| source.row_data(i))
        .map(|r| Lyric {
            start_time_ms: r.start_ms as f64,
            duration_ms: (r.end_ms - r.start_ms).max(0) as f64,
            words: r.text.to_string(),
            parts: (!disable_words && r.words.row_count() > 0).then(|| {
                (0..r.words.row_count())
                    .filter_map(|i| r.words.row_data(i))
                    .map(part)
                    .collect()
            }),
            agent: Some(r.agent.to_string()),
            translation: (!r.translation.is_empty()).then(|| braccato_slint::Translation {
                text: r.translation.to_string(),
                lang: "translation".into(),
            }),
            romanization: (!r.romanization.is_empty()).then(|| r.romanization.to_string()),
            timed_romanization: (!disable_words && r.roman_words.row_count() > 0).then(|| {
                (0..r.roman_words.row_count())
                    .filter_map(|i| r.roman_words.row_data(i))
                    .map(part)
                    .collect()
            }),
            is_instrumental: Some(r.instrumental),
            ..Default::default()
        })
        .collect()
}

pub(super) fn word(p: braccato_slint::LyricWord) -> BraccatoWord {
    // Native Text trims trailing ASCII spaces from preferred-width. Preserve
    // supplied word boundaries in display runs without inserting syllable gaps.
    let text: slint::SharedString = p.text.replace(' ', "\u{a0}").into();
    let family = fonts::family(&text);
    BraccatoWord {
        text,
        active: false,
        background: p.background,
        line_synced: p.line_synced,
        start_ms: p.start_ms,
        duration_ms: p.duration_ms,
        cue_offset: p.cue_offset,
        cue_span: p.cue_span,
        motion_start_ms: p.motion_start_ms,
        motion_duration_ms: p.motion_duration_ms,
        motion_origin_em: p.motion_origin_em,
        source_part: p.source_part,
        font_family: family.into(),
        glow_wide: p.glow_wide,
        glow_tight: p.glow_tight,
        glow_padding: p.glow_padding,
        glow_levels: p.glow_levels,
        glow_precolored: p.glow_precolored,
        sustain_blurred: p.sustain_blurred,
        glyphs: ModelRc::<BraccatoGlyph>::default(),
    }
}

#[cfg(test)]
pub(super) fn layout(
    source: &ModelRc<LyricRow>,
    lyrics: &[Lyric],
    width: f32,
    size: f32,
    secondary_gap: f32,
    stage: bool,
) -> (Vec<BraccatoRow>, Vec<f32>) {
    styled_layout(
        source,
        lyrics,
        width,
        size,
        secondary_gap,
        stage,
        &crate::themes::NativeTheme::default().style(),
        700,
        true,
    )
}

// Instant punctuation/symbols have no duration. Give their presentation motion
// a positive interval; the renderer uses the theme's full wobble period.
pub(super) const INSTANT_MOTION_MS: f32 = 1000.;
// Line-synced lyrics have no per-word timing; keep presentation motion together.
pub(super) const LINE_SYNC_MOTION_DELAY_MS: f32 = 0.;

// Adapt line-synced lyrics into word runs without changing their cue times.
pub(super) fn line_synced_words(text: &str, start_ms: f32) -> Vec<braccato_slint::LyricWord> {
    let mut tokens = vec![];
    let mut token = String::new();
    let mut whitespace = false;
    for character in text.chars() {
        let space = character.is_whitespace();
        // Keep trailing spaces in their word's shaping run. A separate Slint
        // word delegate for every space doubles layout/animation work while
        // painting no ink. The source text and line cue remain exact.
        if whitespace && !space {
            tokens.push(std::mem::take(&mut token));
        }
        whitespace = space;
        token.push(character);
    }
    if !token.is_empty() {
        tokens.push(token);
    }
    let mut word_index = 0;
    tokens
        .into_iter()
        .enumerate()
        .map(|(part_index, text)| {
            let motion_start_ms = start_ms + word_index as f32 * LINE_SYNC_MOTION_DELAY_MS;
            if !text.chars().all(char::is_whitespace) {
                word_index += 1;
            }
            braccato_slint::LyricWord {
                text: text.into(),
                start_ms,
                duration_ms: 0.,
                cue_offset: 0.,
                cue_span: 1.,
                motion_start_ms,
                motion_duration_ms: INSTANT_MOTION_MS,
                source_part: part_index as i32,
                line_synced: true,
                ..Default::default()
            }
        })
        .collect()
}

pub(super) fn collapse_display_spaces(text: &str, previous_space: &mut bool) -> String {
    let mut display = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_whitespace() && !matches!(ch, '\n' | '\r') {
            if !*previous_space {
                display.push(' ');
                *previous_space = true;
            }
        } else {
            display.push(ch);
            *previous_space = false;
        }
    }
    display
}

pub(super) fn collapse_display_text(text: &str) -> String {
    collapse_display_spaces(text, &mut false)
}

pub(super) fn normalize_display_lyrics(lyrics: &[Lyric]) -> Vec<Lyric> {
    lyrics
        .iter()
        .cloned()
        .map(|mut lyric| {
            let mut previous_space = false;
            lyric.words = collapse_display_spaces(&lyric.words, &mut previous_space);

            if let Some(parts) = lyric.parts.as_mut() {
                let mut previous_space = false;
                for part in parts {
                    part.words = collapse_display_spaces(&part.words, &mut previous_space);
                }
            }
            if let Some(parts) = lyric.timed_romanization.as_mut() {
                let mut previous_space = false;
                for part in parts {
                    part.words = collapse_display_spaces(&part.words, &mut previous_space);
                }
            }
            if let Some(translation) = lyric.translation.as_mut() {
                translation.text = collapse_display_text(&translation.text);
            }
            if let Some(translations) = lyric.translations.as_mut() {
                for translation in translations.values_mut() {
                    *translation = collapse_display_text(translation);
                }
            }
            if let Some(romanization) = lyric.romanization.as_mut() {
                *romanization = collapse_display_text(romanization);
            }
            lyric
        })
        .collect()
}

pub(super) fn styled_layout(
    source: &ModelRc<LyricRow>,
    lyrics: &[Lyric],
    width: f32,
    size: f32,
    secondary_gap: f32,
    stage: bool,
    style: &crate::LyricStyle,
    weight: i32,
    timed: bool,
) -> (Vec<BraccatoRow>, Vec<f32>) {
    // Some timed providers include a trailing word space and a second
    // inter-span space. Collapse those display-only runs before measuring and
    // wrapping; source text and cue times remain untouched.
    let display_lyrics = normalize_display_lyrics(lyrics);
    let raw = braccato_slint::lyric_rows(&display_lyrics, None, -1.);
    let mut normalized = vec![];
    for i in 0..raw.row_count() {
        let Some(mut row) = raw.row_data(i) else {
            continue;
        };
        let original = source.row_data(row.source_index as usize).unwrap();
        // Timed line lyrics keep their canonical line cue but split into words so
        // every word and symbol can wobble. Plain lyrics stay one wrapping run.
        let lyric = &display_lyrics[row.source_index as usize];
        let line_synced = timed
            && !row.secondary
            && !row.instrumental
            && lyric.parts.is_none()
            && lyric.sync_type() == LyricSyncType::Synced;
        if !row.instrumental
            && (row.parts.row_count() == 0
                || !row.secondary && lyrics[row.source_index as usize].parts.is_none())
        {
            row.parts = if line_synced {
                model(line_synced_words(&row.text, row.start_ms))
            } else {
                model(vec![braccato_slint::LyricWord {
                    text: row.text.clone(),
                    start_ms: row.start_ms,
                    source_part: -1,
                    ..Default::default()
                }])
            };
        }
        normalized.push(row.clone());
        if !row.secondary && original.words.row_count() == 0 && !original.background_text.is_empty()
        {
            row.text = collapse_display_text(&original.background_text).into();
            row.secondary = true;
            row.parts = model(vec![braccato_slint::LyricWord {
                text: row.text.clone(),
                start_ms: row.start_ms,
                source_part: -1,
                background: true,
                ..Default::default()
            }]);
            normalized.push(row);
        }
    }
    let wrapped = braccato_slint::wrap_rows(
        &model(normalized),
        LayoutOptions {
            width: (width - if stage || size >= 40. { 80. } else { 56. }).max(80.),
            font_size: size,
            line_spacing: style.line_spacing,
            background_font_scale: 0.72,
            line_padding: if stage { 0. } else { fonts::padding(size) },
            show_translations: true,
            show_romanizations: true,
        },
        |text, size| fonts::measure_with(text, size, &style.family, weight as u16),
    );
    let mut rows = (0..wrapped.rows.row_count())
        .filter_map(|i| wrapped.rows.row_data(i))
        .map(|r| {
            let family = fonts::family_for(&r.text, &style.family);
            let source_index = r.source_index;
            let synthetic_line =
                !r.romanization && r.parts.row_data(0).is_some_and(|p| p.line_synced);
            let line_only = if r.romanization {
                display_lyrics[source_index as usize]
                    .timed_romanization
                    .is_none()
            } else {
                !synthetic_line && display_lyrics[source_index as usize].parts.is_none()
            };
            BraccatoRow {
                text: r.text,
                active: false,
                secondary: r.secondary,
                translation: r.translation,
                romanization: r.romanization,
                agent: r.agent,
                instrumental: r.instrumental,
                stage_role: r.stage_role,
                source_index,
                // Plain/translation rows stay in a single shaping run. Timed
                // line-synced tokens keep the line cue but render per word.
                parts: if line_only || r.translation {
                    ModelRc::default()
                } else {
                    model(
                        (0..r.parts.row_count())
                            .filter_map(|i| r.parts.row_data(i))
                            .map(|p| {
                                let mut mapped = word(p);
                                mapped.font_family =
                                    fonts::family_for(&mapped.text, &style.family).into();
                                if r.romanization {
                                    mapped.source_part = -2 - mapped.source_part;
                                }
                                mapped
                            })
                            .collect(),
                    )
                },
                start_ms: r.start_ms,
                end_ms: r.end_ms,
                font_family: family.into(),
                ..Default::default()
            }
        })
        .collect::<Vec<_>>();
    for row in &mut rows {
        if row.parts.row_count() == 0 {
            continue;
        }
        let font_size = size
            * if row.secondary {
                0.48
            } else if row.parts.row_data(0).is_some_and(|p| p.background) {
                0.72
            } else {
                1.
            };
        let mut parts = (0..row.parts.row_count())
            .filter_map(|i| row.parts.row_data(i))
            .collect::<Vec<_>>();
        plan_word_motion(&mut parts, font_size, weight as u16);
        row.parts = model(parts);
    }
    let mut offset = 0.;
    let offsets = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let before = if i == 0 || rows[i - 1].source_index != r.source_index {
                fonts::padding(size)
            } else {
                0.
            };
            let after = if rows
                .get(i + 1)
                .is_none_or(|n| n.source_index != r.source_index)
            {
                fonts::padding(size)
            } else {
                0.
            };
            let at = offset + before;
            offset += before
                + after
                + size
                    * if r.secondary {
                        1.15 + secondary_gap.clamp(0., 1.5)
                    } else if r.parts.row_data(0).is_some_and(|p| p.background) {
                        0.95
                    } else {
                        style.line_spacing
                    };
            at
        })
        .collect();
    (rows, offsets)
}

// Presentation-only groups: separately timed syllables share one word transform.
// Canonical cue times and fill fragments are deliberately not rewritten.
pub(super) fn plan_word_motion(parts: &mut [BraccatoWord], size: f32, weight: u16) {
    let boundary = |text: &str| text.ends_with(|c: char| c.is_whitespace() || c == '\u{200b}');
    let mut first = 0;
    while first < parts.len() {
        if parts[first].text.chars().all(char::is_whitespace) {
            first += 1;
            continue;
        }
        let mut end = first + 1;
        while end < parts.len()
            && !boundary(&parts[end - 1].text)
            && !parts[end].text.starts_with(char::is_whitespace)
            && parts[end].background == parts[first].background
        {
            end += 1;
        }
        let group = &mut parts[first..end];
        let line_synced = group[0].line_synced;
        let timed = group.iter().any(|p| p.duration_ms > 0.);
        let start = if line_synced {
            group
                .iter()
                .map(|p| p.motion_start_ms)
                .fold(f32::INFINITY, f32::min)
        } else {
            group
                .iter()
                .map(|p| p.start_ms + p.duration_ms * p.cue_offset)
                .fold(f32::INFINITY, f32::min)
        };
        let until = group
            .iter()
            .map(|p| {
                p.start_ms
                    + p.duration_ms * (p.cue_offset + if p.cue_span > 0. { p.cue_span } else { 1. })
            })
            .fold(start, f32::max);
        // Line-synced words stagger at 50ms intervals and instant symbols still
        // wobble once. The renderer expands both to the theme's wobble duration.
        let duration = if line_synced || !timed {
            INSTANT_MOTION_MS
        } else {
            (until - start).max(0.)
        };
        if start.is_finite() && duration > 0. {
            let measure = |p: &BraccatoWord, text: &str| {
                fonts::measure_with(
                    text,
                    size,
                    &p.font_family,
                    if p.background { 500 } else { weight },
                )
            };
            let widths = group
                .iter()
                .map(|p| measure(p, &p.text))
                .collect::<Vec<_>>();
            let last = group.last().unwrap();
            let trailing = widths.last().unwrap() - measure(last, last.text.trim_end());
            let center = (widths.iter().sum::<f32>() - trailing) / 2.;
            let mut offset = 0.;
            for (part, width) in group.iter_mut().zip(widths) {
                part.motion_start_ms = start;
                part.motion_duration_ms = duration;
                part.motion_origin_em = (center - offset) / size.max(1.);
                offset += width;
            }
        }
        first = end;
    }
}
