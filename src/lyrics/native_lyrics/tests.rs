use super::*;
use crate::lyrics::LyricsAlternative;
#[test]
fn line_word_runs_preserve_spacing_without_empty_space_delegates() {
    let text = "One  two\tтри !";
    let parts = line_synced_words(text, 9000.);
    assert_eq!(parts.len(), 4);
    assert_eq!(
        parts.iter().map(|p| p.text.as_str()).collect::<String>(),
        text
    );
    assert!(parts
        .iter()
        .all(|p| p.start_ms == 9000. && p.line_synced && p.duration_ms == 0.));
    assert_eq!(
        line_synced_words("  one ", 0.)
            .iter()
            .map(|p| p.text.as_str())
            .collect::<String>(),
        "  one "
    );
}
#[test]
fn hyphenated_syllables_share_motion_but_keep_their_fill_times() {
    let mut parts = vec![
        VeyLrcWord {
            text: "Sha-".into(),
            start_ms: 1000.,
            duration_ms: 225.,
            cue_span: 1.,
            ..Default::default()
        },
        VeyLrcWord {
            text: "ba,".into(),
            start_ms: 1225.,
            duration_ms: 224.,
            cue_span: 1.,
            ..Default::default()
        },
    ];
    plan_word_motion(&mut parts, 48., 700);
    for part in &parts {
        assert_eq!(
            (part.motion_start_ms, part.motion_duration_ms),
            (1000., 449.)
        );
    }
    assert_eq!((parts[1].start_ms, parts[1].duration_ms), (1225., 224.));
}
#[test]
fn word_motion_groups_syllables_without_touching_their_cues() {
    let mut parts = vec![
        VeyLrcWord {
            text: "Il".into(),
            start_ms: 1000.,
            duration_ms: 200.,
            cue_span: 1.,
            ..Default::default()
        },
        VeyLrcWord {
            text: "luminate\u{a0}".into(),
            start_ms: 1200.,
            duration_ms: 600.,
            cue_span: 1.,
            ..Default::default()
        },
        VeyLrcWord {
            text: "next".into(),
            start_ms: 2000.,
            duration_ms: 400.,
            cue_span: 1.,
            ..Default::default()
        },
    ];
    plan_word_motion(&mut parts, 48., 700);
    for p in &parts[..2] {
        assert_eq!((p.motion_start_ms, p.motion_duration_ms), (1000., 800.));
    }
    assert_eq!(
        (parts[2].motion_start_ms, parts[2].motion_duration_ms),
        (2000., 400.)
    );
    assert!(parts[0].motion_origin_em > parts[1].motion_origin_em);
    assert_eq!((parts[0].start_ms, parts[0].duration_ms), (1000., 200.));
    assert_eq!((parts[1].start_ms, parts[1].duration_ms), (1200., 600.));
    // A continuation starts moving only as the actual fill reaches it.
    parts[0].cue_offset = 0.5;
    parts[0].cue_span = 0.5;
    parts.truncate(1);
    plan_word_motion(&mut parts, 48., 700);
    assert_eq!(
        (parts[0].motion_start_ms, parts[0].motion_duration_ms),
        (1100., 100.)
    );
}

#[test]
fn display_spaces_keep_word_gaps_without_separating_syllables() {
    let a = word(braccato_slint::LyricWord {
        text: "забулися ".into(),
        start_ms: 1400.,
        ..Default::default()
    });
    let b = word(braccato_slint::LyricWord {
        text: "за".into(),
        start_ms: 1000.,
        ..Default::default()
    });
    assert_eq!(a.text, "забулися\u{a0}");
    assert_eq!(b.text, "за");
    assert_eq!(a.start_ms, 1400.);
}

fn imported(text: &str) -> ModelRc<LyricRow> {
    let (lyrics, format, sync_type) = crate::lyrics::parse_payload(text).unwrap();
    model(crate::vey_lrc_core::rows(
        &LyricsAlternative {
            provider: "fixture".into(),
            format: format.into(),
            lyrics,
            sync_type,

            ..Default::default()
        },
        12000,
    ))
}

#[test]
fn line_cues_wrap_without_upstream_visual_word_stagger() {
    let source = imported("[00:01.00]A very long line with many words\n[00:04.00]Next line");
    let lyrics = document(&source, false);
    assert!(lyrics.iter().all(|l| l.parts.is_none()));
    let (rows, _) = layout(&source, &lyrics, 180., 40., 0.65, false);
    let first = rows
        .iter()
        .filter(|r| r.source_index == 0)
        .collect::<Vec<_>>();
    assert!(first.len() > 1);
    assert!(first.iter().all(|row| {
        row.start_ms == 1000.
            && (0..row.parts.row_count()).all(|index| {
                let part = row.parts.row_data(index).unwrap();
                part.line_synced && part.start_ms == 1000. && part.motion_start_ms == 1000.
            })
    }));
    assert_eq!(
        first.iter().map(|r| r.text.as_str()).collect::<String>(),
        "A very long line with many words"
    );
}

#[test]
fn copied_renderer_keeps_real_syllable_background_and_romanization_clocks() {
    let source=imported("<tt xmlns:ttm='http://www.w3.org/ns/ttml#metadata'><body><p begin='1s' end='4s'><span begin='1s' end='1.4s'>Sin</span><span begin='1.4s' end='2s'>gle </span><span begin='2s' end='3s'>word</span><span ttm:role='x-bg' begin='2.5s' end='3.5s'>(echo)</span></p></body></tt>");
    let lyrics = document(&source, false);
    let lead = lyrics.iter().find(|l| l.words.contains("Single")).unwrap();
    let parts = lead.parts.as_ref().unwrap();
    assert_eq!(parts[0].start_time_ms, 1000.);
    assert_eq!(parts[1].start_time_ms, 1400.);
    assert!(parts
        .iter()
        .any(|p| p.is_background == Some(true) && p.start_time_ms == 2500.));
    let (rows, _) = layout(&source, &lyrics, 220., 32., 0.65, false);
    assert!(rows
        .iter()
        .flat_map(|r| (0..r.parts.row_count()).filter_map(|i| r.parts.row_data(i)))
        .any(|p| p.background && p.start_ms == 2500.));
}

#[test]
fn a_background_phrase_keeps_one_cue_across_mobile_wrapping() {
    let source = imported("<tt xmlns:ttm='http://www.w3.org/ns/ttml#metadata'><body><p begin='1s' end='6s'><span begin='1s' end='3s'>Lead </span><span begin='3s' end='6s'>continues</span><span ttm:role='x-bg' begin='2s' end='5s'>(куди йти, коли дорога кличе нас додому)</span></p></body></tt>");
    let lyrics = document(&source, false);
    let backgrounds = |width| {
        let (rows, _) = layout(&source, &lyrics, width, 32., 0.65, false);
        rows.into_iter()
            .flat_map(|r| {
                (0..r.parts.row_count())
                    .filter_map(|i| r.parts.row_data(i))
                    .collect::<Vec<_>>()
            })
            .filter(|p| p.background)
            .collect::<Vec<_>>()
    };
    let wide = backgrounds(1000.);
    assert_eq!(
        wide.len(),
        1,
        "a phrase that fits stays a single shaping run"
    );
    assert_eq!(wide[0].cue_offset, 0.);
    assert!((wide[0].cue_span - 1.).abs() < 0.0001);
    let narrow = backgrounds(250.);
    assert!(narrow.len() > 1);
    let mut edge = 0.;
    for part in narrow {
        assert!((part.cue_offset - edge).abs() < 0.0001);
        edge += part.cue_span;
        assert_eq!((part.start_ms, part.duration_ms), (2000., 3000.));
        assert_eq!(part.source_part, wide[0].source_part);
    }
    assert!((edge - 1.).abs() < 0.0001);
}

#[test]
fn stage_waits_for_real_cues_and_retains_real_overlaps() {
    let timeline = Timeline::from_spans([(1000, 6000), (5000, 8000)]);
    let mut active = vec![];
    for (time, current, previous) in [
        (999, None, None),
        (4999, Some(0), None),
        (5000, Some(1), Some(0)),
        (6000, Some(1), None),
    ] {
        timeline.active_into(time, &mut active);
        let selection = sung_stage(&timeline, &active, time);
        assert_eq!((selection.current, selection.previous), (current, previous));
    }
}

#[test]
fn disabling_word_effects_does_not_mutate_the_source() {
    let source = imported("[00:01.00]<00:01.00>One <00:02.00>two<00:03.00>");
    assert!(document(&source, true).iter().all(|l| l.parts.is_none()));
    assert!(document(&source, false)
        .iter()
        .any(|l| l.parts.as_ref().is_some_and(|p| p.len() == 2)));
}

#[test]
fn instrumental_rows_survive_wrapping_without_empty_text_fragments() {
    let source = imported("[00:08.00]After the break");
    assert!(source.row_data(0).unwrap().instrumental);
    let lyrics = document(&source, false);
    let (rows, _) = layout(&source, &lyrics, 340., 28., 0.65, false);
    assert!(rows[0].instrumental);
    assert_eq!(rows[0].parts.row_count(), 0);
    assert_eq!((rows[0].start_ms, rows[0].end_ms), (0., 8000.));
}
