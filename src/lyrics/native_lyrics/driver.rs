use super::*;
/// Install once per native window; every target renders Vey LRC in Slint.
pub fn install(w: &MainWindow) {
    // Software Text accepts a gradient brush but paints every glyph with its
    // first color. Probe the actual renderer once, rather than relying on the
    // requested backend name (which may have fallen back during creation).
    // Native GPU renderers support rendering notifications; software does not.
    let player_trace = crate::player_debug::Recorder::start();
    let gradients = install_frame_trace(w, player_trace.clone());
    // Slint 1.18.1's Skia renderer doesn't evict layer images when a delegate
    // is destroyed, so a reused item-tree address can draw the old word.
    w.set_native_text_gradients(gradients);
    w.set_native_lyrics(true);
    let frames = braccato_slint::instrumental_frames();
    w.set_native_instrumental(VeyLrcInstrumental {
        silhouette: frames.silhouette,
        fill: frames.fill,
        glow: frames.glow,
        tile_size: frames.tile_size,
        columns: frames.columns,
        levels: frames.levels,
        phases: frames.phases,
    });
    let origin = web_time::Instant::now();
    let scroll = Rc::new(RefCell::new(ScrollState::default()));
    let weak = w.as_weak();
    let state = scroll.clone();
    w.on_lyric_user_scroll(move || {
        if let Some(w) = weak.upgrade() {
            state.borrow_mut().note_user_scroll(
                origin.elapsed().as_millis() as i64,
                !w.get_lyrics_timed(),
                &ScrollPolicy::default(),
            );
        }
    });
    let state = scroll.clone();
    w.on_lyric_resume(move || state.borrow_mut().resume());
    let weak = w.as_weak();
    w.on_native_lyric_seek(move |line, index| {
        if let Some(w) = weak.upgrade() {
            if !w.get_lyrics_timed() {
                return;
            }
            if let Some(row) = w.get_lyric_lines().row_data(line.max(0) as usize) {
                let cue = if index < -1 && !w.get_lyrics_disable_richsync() {
                    row.roman_words
                        .row_data((-2i64 - index as i64) as usize)
                        .map_or(row.start_ms, |p| p.start_ms)
                } else if index >= 0 && !w.get_lyrics_disable_richsync() {
                    row.words
                        .row_data(index as usize)
                        .map_or(row.start_ms, |p| p.start_ms)
                } else {
                    row.start_ms
                };
                w.invoke_seek_to(
                    cue.saturating_sub(w.get_lyrics_offset())
                        .saturating_sub(w.get_lyrics_effective_offset_ms())
                        .max(0),
                );
            }
        }
    });
    let weak = w.as_weak();
    let mut source = ModelRc::<LyricRow>::default();
    let mut source_track = slint::SharedString::default();
    let mut timeline = Timeline::default();
    let mut clock = PlaybackClock::default();
    let mut key = (0u32, 0u32, 0u32, 0, false, false, 0u64);
    let mut style_key = w.get_lyric_style();
    let mut rows = ModelRc::<VeyLrcRow>::default();
    let mut paint_band = 0..0;
    let mut offsets = vec![];
    let mut prepared = vec![];
    let mut word_paint = WordPaint::default();
    let mut active = vec![];
    let mut previous_active = vec![];
    let mut resident = Vec::<usize>::new();
    let mut dirty = Vec::<usize>::new();
    let mut warm = Vec::<usize>::new();
    let mut follow = FollowIndex::default();
    let mut scroll_targets = ScrollTargets::default();
    let mut has_roman = false;
    let mut stage_selection = None;
    let mut roles = vec![];
    let mut focus = FocusPaint::default();
    let mut camera = crate::native_lyric_camera::Camera::default();
    let mut was_driven = false;
    let camera_enabled = std::env::var_os("VEY_LEGACY_LYRIC_SCROLL").is_none();
    let mut focus_values = ModelRc::<f32>::default();
    let mut last_ms = -1;
    let mut was_visible = false;
    let mut hidden_since: Option<f64> = None;
    let mut settle_until = 0.;
    let mut seek_revision = w.get_native_seek_revision();
    let mut offset_key = None;
    let mut snap_until = 0.;
    let mut passive = PassiveScroll::default();
    let mut scroll_plan: Option<ScrollPlan> = None;
    let mut scroll_key = (0, 0, 0, 0, 0);
    let mut last_scroll_visual = None;
    let mut layout_worker = layout_worker::Worker::default();
    let mut layout_pending = false;
    let mut last_effective_offset: Option<i32> = None;
    let mut last_snap_state: Option<bool> = None;
    let mut last_manual_state: Option<bool> = None;
    let mut last_active_idx: Option<i32> = None;
    let mut last_native_active: Option<i32> = None;
    let mut last_preload_line: Option<i32> = None;
    let mut last_scroll_pos: Option<f32> = None;
    let mut last_camera_pos: Option<f32> = None;
    let mut last_camera_driven: Option<bool> = None;
    let mut last_window: Option<(i32, i32, f32, f32)> = None;
    let mut last_passive_prog: Option<f32> = None;
    let mut last_lyrics_pos: Option<i32> = None;
    let owner: Rc<RefCell<Option<slint::Timer>>> = Rc::new(RefCell::new(None));
    let keep = owner.clone();
    let trace = player_trace.is_some() || std::env::var_os("VEY_TRACE_LYRIC_FRAMES").is_some();
    let player_trace = player_trace.clone();
    let legacy_cadence = std::env::var("VEY_LEGACY_LYRIC_CADENCE").as_deref() == Ok("1");
    let mut next_update_ms = 0.;
    let mut last_layout_width = -1.;
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(16),
        move || {
            let Some(w) = weak.upgrade() else {
                keep.borrow_mut().take();
                return;
            };
            let _timer_span = crate::player_debug::begin_span(&w, "native_lyrics_timer_callback");
            let minimized = w.window().is_minimized();
            let size = w.window().size();
            let landscape_cover =
                w.get_mobile() && size.width > size.height && w.get_player_tab() == "cover";
            // A phone opened in portrait keeps its selected Cover tab after a
            // rotation. In landscape the cover remains in the left column while
            // the right column presents lyrics, so the native renderer must stay
            // active for that effective lyrics surface too.
            let visible = !minimized
                && w.get_active_view() == "lyrics"
                && (w.get_player_tab() == "lyrics" || landscape_cover);
            let playing = w.get_player_state() == "playing";
            let now = origin.elapsed().as_secs_f64() * 1000.;
            // Only presentation time needs the faster sampling. Layout, row
            // residency, focus and paint preparation retain their 16ms budget;
            // settled paused views throttle to 120ms to avoid idle CPU spin.
            let mobile = w.get_mobile();
            let settling = playing
                || layout_pending
                || word_paint.busy()
                || focus.pending()
                || focus.is_animating()
                || camera.is_moving(now)
                || now < settle_until;
            let interval = Duration::from_millis(if visible && playing && !legacy_cadence {
                if mobile {
                    16
                } else {
                    8
                }
            } else if visible && (settling || legacy_cadence) {
                16
            } else if visible {
                120
            } else {
                // Off-screen lyrics only prewarm layout; a slow tick keeps
                // Home/Library from paying a frequent lyric timer forever.
                200
            });
            if let Some(timer) = keep.borrow().as_ref() {
                if timer.interval() != interval {
                    timer.set_interval(interval);
                }
            }
            if minimized {
                was_visible = false;
                return;
            }
            let resumed = visible && !was_visible;
            was_visible = visible;
            if visible {
                hidden_since = None;
            } else if hidden_since.is_none() {
                hidden_since = Some(now);
            }
            let explicit_seek = seek_revision != w.get_native_seek_revision();
            seek_revision = w.get_native_seek_revision();
            if resumed || explicit_seek {
                clock = PlaybackClock::default();
                settle_until = now + 500.;
            }
            let update_started = trace.then(web_time::Instant::now);
            clock.sample(w.get_position() as f64, now, playing, w.get_rate() as f64);
            if visible
                && playing
                && !legacy_cadence
                && !resumed
                && !explicit_seek
                && !layout_pending
                && last_ms >= 0
                && now < next_update_ms
            {
                let fill_started = trace.then(web_time::Instant::now);
                // Compute the effective offset exactly as the full tick does
                // (line 254) instead of reading the stored property: the
                // stored value is only refreshed on full ticks, so after the
                // user changes an offset this fast path painted up to one
                // full tick with the stale shift.
                let rich_fill =
                    !w.get_lyrics_disable_richsync() && (w.get_lyrics_word_timed() || has_roman);
                let shift_fill = if rich_fill {
                    w.get_lyrics_richsync_offset_ms()
                } else {
                    w.get_lyrics_line_offset_ms()
                };
                let ms = clock
                    .position_ms(now, (w.get_duration() * 1000.) as i64)
                    .saturating_add(w.get_lyrics_offset() as i64)
                    .saturating_add(shift_fill as i64);
                let clamped = ms.clamp(0, i32::MAX as i64) as i32;
                if last_lyrics_pos != Some(clamped) {
                    w.set_lyrics_position(clamped);
                    last_lyrics_pos = Some(clamped);
                }
                if let (Some(recorder), Some(started)) = (&player_trace, fill_started) {
                    recorder.record(
                        &format!("{}/{}", w.get_active_view(), w.get_player_tab()),
                        "fill_clock_projection",
                        started.elapsed().as_secs_f64() * 1000.,
                    );
                }
                return;
            }
            next_update_ms = if now >= next_update_ms + 16. {
                now + 16.
            } else {
                next_update_ms + 16.
            };
            let current = w.get_lyric_lines();
            let replaced = source != current;
            let track = w.get_current_track_key();
            let reset_follow = replaced
                && (source_track != track
                    || source.row_count() != current.row_count()
                    || (0..source.row_count()).any(|index| {
                        match (source.row_data(index), current.row_data(index)) {
                            (Some(old), Some(new)) => {
                                old.text != new.text || old.start_ms != new.start_ms
                            }
                            _ => true,
                        }
                    }));
            if replaced {
                has_roman = (0..current.row_count()).any(|i| {
                    current
                        .row_data(i)
                        .is_some_and(|r| r.roman_words.row_count() > 0)
                });
            }
            let rich = !w.get_lyrics_disable_richsync() && (w.get_lyrics_word_timed() || has_roman);
            let shift = if rich {
                w.get_lyrics_richsync_offset_ms()
            } else {
                w.get_lyrics_line_offset_ms()
            };
            if last_effective_offset != Some(shift) {
                w.set_lyrics_effective_offset_ms(shift);
                last_effective_offset = Some(shift);
            }
            let ms = clock
                .position_ms(now, (w.get_duration() * 1000.) as i64)
                .saturating_add(w.get_lyrics_offset() as i64)
                .saturating_add(shift as i64);
            let style = w.get_lyric_style();
            let size = (w.get_lyric_size_effective() as f32).clamp(12., 72.);
            let width = w.get_lyrics_widget_width();
            if trace && width != last_layout_width {
                last_layout_width = width;
                eprintln!(
                    "lyric geometry: width={width}, viewport={}, stage={}",
                    w.get_lyrics_viewport_height(),
                    w.get_lyrics_stage()
                );
            }
            let next_key = (
                width.to_bits(),
                size.to_bits(),
                w.get_lyrics_secondary_gap().to_bits(),
                w.get_lyric_weight(),
                w.get_lyrics_stage(),
                !rich,
                fonts::revision(),
            );
            let requested = replaced || key != next_key || style_key != style;
            if requested {
                // The host reports geometry after its first layout pass. Shaping
                // a zero-width view produces one delegate per syllable and
                // hundreds of wrapped rows, so wait for a real column instead.
                if width < 120. {
                    return;
                }
                source = current;
                source_track = track;
                key = next_key;
                style_key = style.clone();
                settle_until = now + 500.;
                let lyrics = document(&source, !rich);
                timeline = Timeline::new(
                    &lyrics
                        .iter()
                        .map(|l| crate::vey_lrc_core::types::Lyric {
                            start_time_ms: l.start_time_ms as i64,
                            duration_ms: l.duration_ms as i64,
                            ..Default::default()
                        })
                        .collect::<Vec<_>>(),
                );
                layout_worker.request(
                    &source,
                    lyrics,
                    width,
                    size,
                    w.get_lyrics_secondary_gap().clamp(0., 1.5),
                    w.get_lyrics_stage(),
                    w.get_lyrics_timed(),
                    &style,
                    w.get_lyric_weight(),
                );
                layout_pending = true;
                if reset_follow {
                    w.set_native_render_lines(ModelRc::default());
                    scroll.borrow_mut().resume();
                    passive = PassiveScroll::default();
                }
            }
            let ready = layout_pending.then(|| layout_worker.poll()).flatten();
            if layout_pending && ready.is_none() {
                return;
            }
            let rebuilt = ready.is_some();
            layout_pending = false;
            let offsets_changed =
                offset_key.is_some_and(|key| key != (w.get_lyrics_offset(), shift));
            offset_key = Some((w.get_lyrics_offset(), shift));
            // Only a confirmed transport seek, entry, or a presentation change
            // may cancel the camera. Sample corrections during playback are
            // not seeks, regardless of their direction or size.
            if rebuilt
                || resumed
                || explicit_seek
                || offsets_changed
                || (!playing && last_ms >= 0 && ms != last_ms)
            {
                snap_until = now + 200.;
                settle_until = now + 500.;
            }
            let snap_now = now < snap_until;
            if last_snap_state != Some(snap_now) {
                w.set_native_scroll_snap(snap_now);
                last_snap_state = Some(snap_now);
            }
            if let Some((new_rows, new_offsets)) = ready {
                prepared = new_rows
                    .iter()
                    .map(|r| vec![false; r.parts.row_count()])
                    .collect::<Vec<_>>();
                focus_values = model(vec![0.; new_rows.len()]);
                w.set_native_focus_values(focus_values.clone());
                rows = model(new_rows);
                paint_band = 0..0;
                last_window = None;
                last_native_active = None;
                last_preload_line = None;
                last_scroll_pos = None;
                last_camera_pos = None;
                last_camera_driven = None;
                last_active_idx = None;
                w.set_native_render_lines(ModelRc::new(slint::FilterModel::new(
                    rows.clone(),
                    |row| row.rendered,
                )));
                follow = FollowIndex::new(&rows, source.row_count());
                follow.set_geometry(
                    &new_offsets,
                    size,
                    style.line_spacing,
                    w.get_lyrics_secondary_gap().clamp(0., 1.5),
                );
                focus.reset();
                word_paint.reset();
                previous_active.clear();
                resident.clear();
                roles = vec![StageRole::Queued; source.row_count()];
                stage_selection = None;
                offsets = new_offsets;
                w.set_native_lyric_lines(rows.clone());
                last_ms = -1;
                if let Some(started) = update_started {
                    eprintln!(
                        "lyric layout: {:.2}ms, {} rows, width={}",
                        started.elapsed().as_secs_f64() * 1000.,
                        rows.row_count(),
                        w.get_lyrics_widget_width()
                    );
                }
            }
            // Prepare a changed document while the user is still on Home or
            // Library. Opening the player must not start whole-song shaping.
            // Release off-screen GPU/RAM masks after 8 seconds away from lyrics.
            if !visible {
                if hidden_since.is_some_and(|since| now - since > 8000.)
                    && (!resident.is_empty() || focus.is_animating() || focus.pending())
                {
                    for i in resident.drain(..) {
                        if let Some(row) = rows.row_data(i) {
                            for n in 0..row.parts.row_count() {
                                if prepared
                                    .get(i)
                                    .and_then(|p| p.get(n))
                                    .copied()
                                    .unwrap_or(false)
                                {
                                    if let Some(mut word) = row.parts.row_data(n) {
                                        word.glyphs = ModelRc::default();
                                        word.glow_wide = Default::default();
                                        word.glow_tight = Default::default();
                                        word.glow_levels = 0;
                                        word.glow_precolored = false;
                                        row.parts.set_row_data(n, word);
                                    }
                                    if let Some(slot) =
                                        prepared.get_mut(i).and_then(|p| p.get_mut(n))
                                    {
                                        *slot = false;
                                    }
                                }
                            }
                        }
                    }
                    focus.reset();
                    word_paint.reset();
                    last_ms = -1;
                }
                return;
            }
            timeline.active_into(ms, &mut active);
            let anchor = timeline.anchor(ms, &active);
            let manual = scroll.borrow().user_scrolling(now as i64);
            let stage_mode = w.get_lyrics_stage() && w.get_lyrics_timed();
            let step_scroll = w.get_lyric_scroll_motion() == "step";
            let immediate_scroll = w.get_lyrics_reduced_motion() || step_scroll;
            let scroll_ms = FollowIndex::scroll_time(
                ms,
                playing && !w.get_lyrics_stage(),
                immediate_scroll,
                w.get_lyrics_scroll_offset_ms(),
            );
            let lookahead = if playing && !immediate_scroll && !w.get_lyrics_stage() {
                w.get_lyrics_lookahead_ms()
            } else {
                0
            };
            let next_scroll_key = (
                lookahead,
                w.get_lyrics_ending_threshold_ms(),
                w.get_lyrics_scroll_offset_ms(),
                w.get_lyrics_viewport_height().to_bits(),
                w.get_lyrics_scroll_ratio().to_bits(),
            );
            let policy = ScrollPolicy {
                lookahead_ms: lookahead as i64,
                ending_threshold_ms: w.get_lyrics_ending_threshold_ms() as i64,
                ..Default::default()
            };
            if rebuilt || scroll_key != next_scroll_key {
                scroll_targets = follow.prepare_targets(
                    &timeline,
                    &policy,
                    &offsets,
                    size,
                    style.line_spacing,
                    w.get_lyrics_viewport_height(),
                    w.get_lyrics_scroll_ratio(),
                );
            }
            let plan = scroll.borrow_mut().plan(
                &timeline,
                scroll_ms,
                now as i64,
                &policy,
                rebuilt || scroll_key != next_scroll_key,
            );
            scroll_key = next_scroll_key;
            let scroll_source = scroll.borrow().current_anchor();
            let focused = anchor.and_then(|s| follow.visual(s, ms));
            focus.sync(
                &rows,
                focused.unwrap_or(0),
                anchor.unwrap_or(0),
                w.get_lyrics_timed()
                    && !w.get_lyrics_stage()
                    && !manual
                    && anchor.is_some()
                    && style.inactive_blur > 0.,
            );
            focus.poll(&rows);
            if last_manual_state != Some(manual) {
                w.set_lyrics_user_scrolling(manual);
                last_manual_state = Some(manual);
                settle_until = now + 500.;
            }
            let committed = plan.is_some();
            if let Some(plan) = plan {
                scroll_plan = Some(plan);
            }
            let next_active_idx = if w.get_lyrics_timed() {
                anchor.map_or(-1, |i| i as i32)
            } else {
                -1
            };
            if last_active_idx != Some(next_active_idx) {
                w.set_active_lyric_index(next_active_idx);
                last_active_idx = Some(next_active_idx);
            }
            if !w.get_lyrics_timed() {
                if last_native_active != Some(-1) {
                    w.set_native_active_line(-1);
                    last_native_active = Some(-1);
                }
            } else if let Some(index) = scroll_source {
                if !manual {
                    if let Some(visual) = follow.visual(index, scroll_ms) {
                        let wrapped_pin = scroll.borrow().pinned() == Some(index)
                            && last_scroll_visual != Some(visual);
                        let next_native = focused.map_or(-1, |i| i as i32);
                        if last_native_active != Some(next_native) {
                            w.set_native_active_line(next_native);
                            last_native_active = Some(next_native);
                        }
                        if committed || wrapped_pin {
                            if let Some(plan) = &scroll_plan {
                                let target_source = if committed { plan.anchor } else { index };
                                let target_visual =
                                    follow.visual(target_source, scroll_ms).unwrap_or(visual);
                                let (position, overflows) = scroll_targets
                                    .get(&plan.sources, target_source, target_visual)
                                    .unwrap_or_else(|| {
                                        follow.target(
                                            &plan.sources,
                                            target_source,
                                            target_visual,
                                            &offsets,
                                            size,
                                            style.line_spacing,
                                            w.get_lyrics_viewport_height(),
                                            w.get_lyrics_scroll_ratio(),
                                        )
                                    });
                                if last_scroll_pos != Some(position) {
                                    w.set_native_scroll_position(position);
                                    last_scroll_pos = Some(position);
                                }
                                scroll.borrow_mut().pin(overflows.then_some(target_source));
                            }
                        }
                        last_scroll_visual = Some(visual);
                    }
                }
            } else if anchor.is_none() {
                if last_native_active != Some(-1) {
                    w.set_native_active_line(-1);
                    last_native_active = Some(-1);
                }
                if last_scroll_pos != Some(0.) {
                    w.set_native_scroll_position(0.);
                    last_scroll_pos = Some(0.);
                }
            }
            let driven = camera_enabled
                && w.get_lyrics_timed()
                && !w.get_lyrics_stage()
                && !manual
                && last_native_active.unwrap_or(-1) >= 0;
            let upcoming = timeline
                .latest_started(ms)
                .map_or(0, |i| i.saturating_add(1));
            let preload = if upcoming < timeline.lookahead_end(ms, 1000) {
                follow.visual(upcoming, ms)
            } else {
                None
            };
            let next_preload = preload.map_or(-1, |i| i as i32);
            if last_preload_line != Some(next_preload) {
                w.set_native_preload_line(next_preload);
                last_preload_line = Some(next_preload);
            }
            if !driven || !was_driven {
                camera.reset(-w.get_native_content_y());
            }
            let duration = if w.get_lyrics_scroll_duration_ms() >= 0 {
                w.get_lyrics_scroll_duration_ms() as f64
            } else {
                480.
            };
            let camera_position = if driven {
                camera.advance(
                    w.get_native_scroll_position(),
                    now,
                    duration,
                    immediate_scroll || snap_now,
                )
            } else {
                -w.get_native_content_y()
            };
            if last_camera_pos != Some(camera_position) {
                w.set_native_camera_position(camera_position);
                last_camera_pos = Some(camera_position);
            }
            if last_camera_driven != Some(driven) {
                w.set_native_camera_driven(driven);
                last_camera_driven = Some(driven);
            }
            was_driven = driven;
            let stage = stage_mode.then(|| sung_stage(&timeline, &active, ms));
            let stage_changed = rebuilt || stage != stage_selection;
            if stage_changed {
                if let Some(stage) = stage {
                    for (i, role) in roles.iter_mut().enumerate() {
                        *role = stage.role(i);
                    }
                }
                stage_selection = stage;
            }
            // Select the upcoming frame's band, including exact seek destinations.
            let paint_y = if driven {
                -camera_position
            } else if snap_now && !manual && last_native_active.unwrap_or(-1) >= 0 {
                -w.get_native_scroll_position().max(0.)
            } else {
                w.get_native_content_y()
            };
            // Full-model delegates made every animated frame visit an entire
            // song. Keep the viewport band (or current/previous stage rows) only.
            let window = if stage_mode {
                let mut first_row = None;
                let mut last_row = 0;
                for (source_i, role) in roles.iter().enumerate() {
                    if matches!(role, StageRole::Current | StageRole::Previous) {
                        if let Some(range) = follow.sources.get(source_i) {
                            if range.start < range.end {
                                first_row = Some(
                                    first_row.map_or(range.start, |f: usize| f.min(range.start)),
                                );
                                last_row = last_row.max(range.end);
                            }
                        }
                    }
                }
                let (s, e) = match first_row {
                    Some(f) => (
                        f.saturating_sub(2),
                        last_row.saturating_add(2).min(rows.row_count()),
                    ),
                    None => (0, rows.row_count().min(6)),
                };
                (s, e, 0., 0.)
            } else {
                follow.paint_window(
                    paint_y,
                    w.get_lyrics_viewport_height(),
                    size,
                    style.line_spacing,
                    w.get_lyrics_scroll_ratio(),
                )
            };
            let next_window = (window.0 as i32, window.1 as i32, window.2, window.3);
            if last_window != Some(next_window) {
                w.set_native_render_start(next_window.0);
                w.set_native_render_end(next_window.1);
                w.set_native_render_top(next_window.2);
                w.set_native_render_bottom(next_window.3);
                last_window = Some(next_window);
            }
            let next_band = window.0..window.1;
            if paint_band != next_band {
                // Row add/remove notifications retain all overlapping delegates;
                // moving an integer-indexed repeater would rebind every word.
                for i in paint_band
                    .clone()
                    .filter(|i| !next_band.contains(i))
                    .chain(next_band.clone().filter(|i| !paint_band.contains(i)))
                {
                    if let Some(mut row) = rows.row_data(i) {
                        row.rendered = next_band.contains(&i);
                        rows.set_row_data(i, row);
                    }
                }
                paint_band = next_band;
            }
            if ms != last_ms || stage_changed {
                settle_until = now + 500.;
                dirty.clear();
                if rebuilt || stage_changed {
                    dirty.extend(0..rows.row_count());
                } else if w.get_lyrics_timed() {
                    let seek = explicit_seek
                        || resumed
                        || last_ms < 0
                        || ms < last_ms
                        || ms.saturating_sub(last_ms) > 500;
                    if seek || active != previous_active {
                        follow.extend_rows(&active, &mut dirty);
                        follow.extend_rows(&previous_active, &mut dirty);
                    }
                    if seek {
                        dirty.extend(resident.iter().copied());
                    } else {
                        follow.changed_words(last_ms, ms, &mut dirty);
                    }
                }
                dirty.sort_unstable();
                dirty.dedup();
                let mut active_changed = rebuilt;
                for &i in &dirty {
                    let Some(mut row) = rows.row_data(i) else {
                        continue;
                    };
                    let index = usize::try_from(row.source_index).ok();
                    let on = !w.get_lyrics_timed()
                        || index.is_some_and(|idx| active.binary_search(&idx).is_ok());
                    let role = match index.and_then(|idx| roles.get(idx)) {
                        Some(StageRole::Current) => "current",
                        Some(StageRole::Previous) => "previous",
                        Some(StageRole::Queued) | None => "queued",
                        Some(StageRole::Gone) => "gone",
                    };
                    if row.active != on || row.stage_role != role {
                        if row.active != on {
                            active_changed = true;
                        }
                        row.active = on;
                        row.stage_role = role.into();
                        rows.set_row_data(i, row.clone());
                    }
                    for n in 0..row.parts.row_count() {
                        let Some(mut word) = row.parts.row_data(n) else {
                            continue;
                        };
                        let sung = on
                            && ms as f32 >= word.start_ms
                            && (word.duration_ms <= 0.
                                || (ms as f32) < word.start_ms + word.duration_ms);
                        let is_prepared = prepared
                            .get(i)
                            .and_then(|p| p.get(n))
                            .copied()
                            .unwrap_or(false);
                        let release = is_prepared
                            && (word.start_ms as i64 > ms.saturating_add(2000)
                                || crate::native_lyric_paint::residency_end(&row, &word) < ms);
                        if release {
                            word.glyphs = ModelRc::default();
                            word.glow_wide = Default::default();
                            word.glow_tight = Default::default();
                            word.glow_levels = 0;
                            word.glow_precolored = false;
                            if let Some(slot) = prepared.get_mut(i).and_then(|p| p.get_mut(n)) {
                                *slot = false;
                            }
                        }
                        if word.active != sung || release {
                            word.active = sung;
                            row.parts.set_row_data(n, word);
                        }
                    }
                }
                if active_changed {
                    focus.invalidate_animation();
                }
                let clamped = ms.clamp(0, i32::MAX as i64) as i32;
                if last_lyrics_pos != Some(clamped) {
                    w.set_lyrics_position(clamped);
                    last_lyrics_pos = Some(clamped);
                }
                previous_active.clone_from(&active);
                resident.retain(|i| prepared.get(*i).is_some_and(|row| row.iter().any(|p| *p)));
                last_ms = ms;
            }
            // Prepare at most one word per frame, prioritizing audible cues and then
            // the next two seconds. Raster work never rebuilds the lyric document.
            warm.clear();
            let effects = !w.get_lyrics_reduced_motion() && rich && (style.glow || style.wave);
            if let Some((i, n)) = word_paint.poll(&rows, ms, effects) {
                if let Some(slot) = prepared.get_mut(i).and_then(|p| p.get_mut(n)) {
                    *slot = true;
                }
                if !resident.contains(&i) {
                    resident.push(i);
                }
            }
            if effects && !word_paint.busy() {
                // After a seek, prepare the visible sung fragment before old
                // words from the same long source line.
                if let Some(source) = anchor {
                    if let Some(visual) = follow.visual(source, ms) {
                        warm.push(visual);
                        if follow
                            .sources
                            .get(source)
                            .is_some_and(|range| visual.saturating_add(1) < range.end)
                        {
                            warm.push(visual.saturating_add(1));
                        }
                    }
                }
                follow.extend_rows(&active, &mut warm);
                let first = timeline
                    .latest_started(ms)
                    .map_or(0, |i| i.saturating_add(1));
                for source in first..timeline.lookahead_end(ms, 2000) {
                    if let Some(range) = follow.sources.get(source) {
                        warm.extend(range.clone());
                    }
                }
            }
            'prepare: {
                for &i in &warm {
                    let Some(row) = rows.row_data(i) else {
                        continue;
                    };
                    for n in 0..row.parts.row_count() {
                        if prepared.get(i).and_then(|p| p.get(n)) != Some(&false)
                            || !follow.can_prepare(i, n, ms)
                        {
                            continue;
                        }
                        word_paint.submit_style(
                            &rows,
                            i,
                            n,
                            size,
                            w.get_lyric_weight() as u16,
                            &style,
                        );
                        break 'prepare;
                    }
                }
            }
            focus.animate(
                &rows,
                &focus_values,
                now,
                w.get_lyrics_reduced_motion() || snap_now,
            );
            if focus.pending() {
                focus.prepare_one(
                    &rows,
                    size,
                    w.get_lyric_weight() as u16,
                    style.inactive_blur,
                );
            }
            if !w.get_lyrics_timed() {
                let progress = passive.tick(
                    now,
                    playing && w.get_lyrics_passive_scroll() && !w.get_lyrics_reduced_motion(),
                    manual,
                    source.row_count(),
                    1.,
                    w.get_lyrics_passive_seconds(),
                );
                if !manual && last_passive_prog != Some(progress) {
                    w.set_native_passive_progress(progress);
                    last_passive_prog = Some(progress);
                }
            }
            if let Some(started) = update_started {
                let elapsed = started.elapsed().as_secs_f64() * 1000.;
                if let Some(recorder) = &player_trace {
                    recorder.record(
                        &format!("{}/{}", w.get_active_view(), w.get_player_tab()),
                        "lyrics_controller_update",
                        elapsed,
                    );
                }
                if elapsed > 8. {
                    eprintln!("lyric update: {elapsed:.2}ms at {ms}, rebuilt={rebuilt}");
                }
            }
        },
    );
    *owner.borrow_mut() = Some(timer);
}
