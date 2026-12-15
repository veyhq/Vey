//! Retained source-to-visual lookup. Wrapped rows never acquire inferred cues.
use crate::vey_lrc_core::engine::{scroll_top, LineGeometry, ScrollPolicy, Timeline};
use crate::VeyLrcRow;
use slint::{Model, ModelRc};
use std::ops::Range;

struct ScrollTarget {
    source: usize,
    visual: usize,
    sources: Vec<usize>,
    position: (f32, bool),
}

#[derive(Default)]
pub(crate) struct ScrollTargets(Vec<ScrollTarget>);
impl ScrollTargets {
    pub fn get(&self, sources: &[usize], source: usize, visual: usize) -> Option<(f32, bool)> {
        self.0
            .binary_search_by(|entry| {
                (entry.source, entry.visual, entry.sources.as_slice())
                    .cmp(&(source, visual, sources))
            })
            .ok()
            .map(|index| self.0[index].position)
    }
}

#[derive(Default)]
pub(crate) struct FollowIndex {
    pub sources: Vec<Range<usize>>,
    cues: Vec<Vec<(i64, usize)>>,
    row_types: Vec<u8>,
    word_events: Vec<(i64, usize)>,
    warm_windows: Vec<Vec<Option<(i64, i64)>>>,
    row_tops: Vec<f32>,
    extent: f32,
    secondary_gap: f32,
}
impl FollowIndex {
    /// Prepare immutable camera destinations for all cue groups and wrapped
    /// continuations. Manual resume uses the same lookup, with a live fallback
    /// for unusual groups. Memory/work are bounded for pathological overlaps.
    pub fn prepare_targets(
        &self,
        timeline: &Timeline,
        policy: &ScrollPolicy,
        offsets: &[f32],
        size: f32,
        spacing: f32,
        viewport: f32,
        ratio: f32,
    ) -> ScrollTargets {
        let mut targets = vec![];
        let mut keys = 0;
        'groups: for sources in timeline.scroll_groups(policy) {
            for &source in &sources {
                for visual in self.sources[source]
                    .clone()
                    .filter(|i| self.row_types[*i] != 2)
                {
                    keys += sources.len();
                    if keys > 32768 {
                        break 'groups;
                    }
                    targets.push(ScrollTarget {
                        source,
                        visual,
                        position: self.target(
                            &sources, source, visual, offsets, size, spacing, viewport, ratio,
                        ),
                        sources: sources.clone(),
                    });
                }
            }
        }
        targets.sort_unstable_by(|a, b| {
            (a.source, a.visual, &a.sources).cmp(&(b.source, b.visual, &b.sources))
        });
        ScrollTargets(targets)
    }
    // Scroll ahead independently of the sung source/word. This never changes
    // highlight timestamps, and paused/reduced-motion seeks remain exact.
    pub fn scroll_time(time: i64, playing: bool, reduced: bool, offset: i32) -> i64 {
        time.saturating_add(if playing && !reduced {
            offset.clamp(-60000, 60000) as i64
        } else {
            0
        })
    }
    pub fn new(rows: &ModelRc<VeyLrcRow>, sources: usize) -> Self {
        let mut index = Self {
            sources: vec![0..0; sources],
            cues: vec![vec![]; sources],
            row_types: Vec::with_capacity(rows.row_count()),
            word_events: Vec::new(),
            warm_windows: vec![vec![]; rows.row_count()],
            row_tops: vec![],
            extent: 0.,
            secondary_gap: 0.,
        };
        let mut prev_row: Option<VeyLrcRow> = None;
        for visual in 0..rows.row_count() {
            let Some(row) = rows.row_data(visual) else {
                prev_row = None;
                continue;
            };
            let row_type = if row.secondary {
                let first_sec = prev_row.as_ref().is_none_or(|p| {
                    p.source_index != row.source_index
                        || p.translation != row.translation
                        || p.romanization != row.romanization
                });
                if first_sec {
                    2
                } else {
                    3
                }
            } else if row.parts.row_data(0).is_some_and(|p| p.background) {
                let first_bg = prev_row.as_ref().is_none_or(|p| {
                    p.source_index != row.source_index
                        || !p.parts.row_data(0).is_some_and(|w| w.background)
                });
                if first_bg {
                    1
                } else {
                    4
                }
            } else {
                0
            };
            index.row_types.push(row_type);
            let source = row.source_index as usize;
            let Some(range) = index.sources.get_mut(source) else {
                prev_row = Some(row);
                continue;
            };
            if range.start == range.end {
                range.start = visual;
            }
            range.end = visual + 1;
            for n in 0..row.parts.row_count() {
                if let Some(part) = row.parts.row_data(n) {
                    index.warm_windows[visual].push((part.duration_ms > 0.).then_some((
                        part.start_ms as i64 - 2000,
                        crate::native_lyric_paint::residency_end(&row, &part),
                    )));
                    index
                        .word_events
                        .push((part.start_ms.ceil() as i64, visual));
                    if part.duration_ms > 0. {
                        index
                            .word_events
                            .push(((part.start_ms + part.duration_ms).ceil() as i64, visual));
                    }
                    // Match the retained-paint release predicate exactly: strict
                    // inequality after the integer end plus 1500ms of residency.
                    index.word_events.push((
                        crate::native_lyric_paint::residency_end(&row, &part) + 1,
                        visual,
                    ));
                } else {
                    index.warm_windows[visual].push(None);
                }
            }
            if !row.secondary && !row.instrumental {
                for n in 0..row.parts.row_count() {
                    if let Some(part) = row
                        .parts
                        .row_data(n)
                        .filter(|p| !p.background && !p.line_synced)
                    {
                        // A wrapped fragment shares its original cue. Follow the
                        // completed fill edge into that fragment, rather than
                        // selecting every continuation at the cue's first ms.
                        let phase = if part.cue_offset > 0. && part.duration_ms > 0. {
                            part.cue_offset.clamp(0., 1.)
                        } else {
                            0.
                        };
                        index.cues[source].push((
                            (part.start_ms + part.duration_ms * phase).round() as i64,
                            visual,
                        ));
                    }
                }
            }
            prev_row = Some(row);
        }
        for cues in &mut index.cues {
            cues.sort_unstable();
        }
        index.word_events.sort_unstable();
        index.word_events.dedup();
        index
    }
    fn row_height(&self, row_type: u8, size: f32, spacing: f32) -> f32 {
        size * match row_type {
            2 => 0.68 + 0.24 * self.secondary_gap,
            3 => 0.68,
            1 => 1.03,
            4 => 0.95,
            _ => spacing,
        }
    }
    pub fn set_geometry(&mut self, offsets: &[f32], size: f32, spacing: f32, secondary_gap: f32) {
        self.secondary_gap = secondary_gap.clamp(0., 1.5);
        let padding = crate::native_lyric_fonts::padding(size);
        let mut first = vec![false; offsets.len()];
        for source in &self.sources {
            if source.start < source.end {
                first[source.start] = true;
            }
        }
        self.row_tops = offsets
            .iter()
            .enumerate()
            .map(|(i, y)| y - if first[i] { padding } else { 0. })
            .collect();
        self.extent = offsets.last().map_or(0., |last| {
            last + self.row_height(self.row_types.last().copied().unwrap_or(0), size, spacing)
                + padding
        });
    }
    fn scroll_pad(viewport: f32, size: f32, spacing: f32, ratio: f32) -> f32 {
        let floor = if viewport < 220. {
            6.
        } else {
            (viewport * 0.08).clamp(8., 24.)
        };
        (viewport * ratio - size * spacing / 2.).max(floor)
    }
    /// Keep exact full-document scroll geometry while instantiating only a
    /// viewport band. Overscan warms delegates before a line reaches the camera.
    pub fn paint_window(
        &self,
        y: f32,
        viewport: f32,
        size: f32,
        spacing: f32,
        ratio: f32,
    ) -> (usize, usize, f32, f32) {
        if self.row_tops.is_empty() {
            return (0, 0, 0., 0.);
        }
        let padding = Self::scroll_pad(viewport, size, spacing, ratio);
        let top = (-y - padding).max(0.);
        let overscan = viewport.max(size * 8.);
        let first = self
            .row_tops
            .partition_point(|at| *at < top - overscan)
            .saturating_sub(1);
        let end = self
            .row_tops
            .partition_point(|at| *at <= top + viewport + overscan)
            .min(self.row_tops.len());
        (
            first,
            end,
            self.row_tops[first],
            self.extent
                - if end < self.row_tops.len() {
                    self.row_tops[end]
                } else {
                    self.extent
                },
        )
    }
    /// A continuous fill reads the clock in Slint. Rust only needs to revisit
    /// word models at activity/asset deadlines, not once per rendered frame.
    pub fn changed_words(&self, previous: i64, now: i64, rows: &mut Vec<usize>) {
        if now <= previous {
            return;
        }
        let first = self.word_events.partition_point(|(at, _)| *at <= previous);
        let end = self.word_events.partition_point(|(at, _)| *at <= now);
        rows.extend(self.word_events[first..end].iter().map(|(_, row)| *row));
    }
    pub fn can_prepare(&self, row: usize, part: usize, time: i64) -> bool {
        self.warm_windows
            .get(row)
            .and_then(|parts| parts.get(part))
            .copied()
            .flatten()
            .is_some_and(|(first, last)| time >= first && time <= last)
    }
    pub fn visual(&self, source: usize, time: i64) -> Option<usize> {
        let range = self.sources.get(source)?.clone();
        if range.start == range.end {
            return None;
        }
        let cues = &self.cues[source];
        let next = cues.partition_point(|(start, _)| *start <= time);
        Some(next.checked_sub(1).map_or(range.start, |i| cues[i].1))
    }
    pub fn extend_rows(&self, sources: &[usize], rows: &mut Vec<usize>) {
        for source in sources {
            if let Some(range) = self.sources.get(*source) {
                rows.extend(range.clone());
            }
        }
    }
    /// Original active-band geometry, with a visual-row pin for source lines
    /// taller than the native viewport. Metrics are retained, not read per tick.
    pub fn target(
        &self,
        sources: &[usize],
        anchor_source: usize,
        visual: usize,
        offsets: &[f32],
        size: f32,
        spacing: f32,
        viewport: f32,
        ratio: f32,
    ) -> (f32, bool) {
        let padding = Self::scroll_pad(viewport, size, spacing, ratio);
        let height = |row: usize| self.row_height(self.row_types[row], size, spacing);
        let geometry = |source: usize| {
            let range = self.sources[source].clone();
            let last = range.end - 1;
            LineGeometry {
                top: padding + offsets[range.start],
                height: offsets[last] + height(last) - offsets[range.start],
            }
        };
        let mut group = sources
            .iter()
            .copied()
            .filter(|s| self.sources[*s].start < self.sources[*s].end)
            .map(geometry)
            .collect::<Vec<_>>();
        if group.is_empty() {
            return (0., false);
        }
        let overflows =
            group.last().unwrap().top + group.last().unwrap().height - group[0].top > viewport;
        let mut anchor = geometry(anchor_source);
        if anchor.height > viewport {
            anchor = LineGeometry {
                top: padding + offsets[visual],
                height: height(visual),
            };
            // A single long source is several native rows. Keep its current
            // word row at the target instead of dragging the full source box.
            for (source, item) in sources
                .iter()
                .filter(|s| self.sources[**s].start < self.sources[**s].end)
                .zip(&mut group)
            {
                if *source == anchor_source {
                    *item = anchor;
                }
            }
        }
        (
            scroll_top(&group, anchor, viewport, 0., 0., ratio),
            overflows,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VeyLrcWord;
    use slint::VecModel;
    use std::rc::Rc;
    #[test]
    fn synthetic_line_fragments_keep_focus_at_the_first_row_for_the_whole_cue() {
        let rows: ModelRc<VeyLrcRow> = Rc::new(VecModel::from(
            (0..4)
                .map(|_| VeyLrcRow {
                    source_index: 0,
                    parts: Rc::new(VecModel::from(vec![VeyLrcWord {
                        line_synced: true,
                        start_ms: 1000.,
                        ..Default::default()
                    }]))
                    .into(),
                    ..Default::default()
                })
                .collect::<Vec<_>>(),
        ))
        .into();
        let index = FollowIndex::new(&rows, 1);
        for time in [999, 1000, 2000, 10000] {
            assert_eq!(index.visual(0, time), Some(0));
        }
    }

    #[test]
    fn precalculated_targets_match_live_overlap_gap_and_policy_geometry() {
        use crate::vey_lrc_core::engine::ScrollState;
        let spans = [(1000, 3000), (2200, 4000), (9000, 10000), (9300, 12000)];
        let timeline = Timeline::from_spans(spans);
        let rows: ModelRc<VeyLrcRow> = Rc::new(VecModel::from(
            (0..8)
                .map(|i| VeyLrcRow {
                    source_index: i / 2,
                    ..Default::default()
                })
                .collect::<Vec<_>>(),
        ))
        .into();
        let mut index = FollowIndex::new(&rows, 4);
        let offsets = (0..8).map(|i| 20. + i as f32 * 96.).collect::<Vec<_>>();
        index.set_geometry(&offsets, 48., 1.333, 0.65);
        for lead in [0, 400] {
            let policy = ScrollPolicy {
                lookahead_ms: lead,
                ending_threshold_ms: 125,
                ..Default::default()
            };
            let targets =
                index.prepare_targets(&timeline, &policy, &offsets, 48., 1.333, 180., 0.4);
            assert!(!targets.0.is_empty());
            let mut scroll = ScrollState::default();
            for time in (0..13000).step_by(25) {
                if let Some(plan) = scroll.plan(&timeline, time, time, &policy, false) {
                    for visual in index.sources[plan.anchor].clone() {
                        let live = index.target(
                            &plan.sources,
                            plan.anchor,
                            visual,
                            &offsets,
                            48.,
                            1.333,
                            180.,
                            0.4,
                        );
                        assert_eq!(
                            targets.get(&plan.sources, plan.anchor, visual),
                            Some(live),
                            "missing precomputed group at {time}ms"
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn paint_window_retains_full_extent_and_covers_a_middle_seek() {
        let rows: ModelRc<VeyLrcRow> = Rc::new(VecModel::from(
            (0..300)
                .map(|i| VeyLrcRow {
                    source_index: i,
                    ..Default::default()
                })
                .collect::<Vec<_>>(),
        ))
        .into();
        let offsets = (0..300).map(|i| 20. + i as f32 * 112.).collect::<Vec<_>>();
        let mut index = FollowIndex::new(&rows, 300);
        index.set_geometry(&offsets, 48., 1.5, 0.65);
        assert_eq!(index.extent, 300. * 112.);
        let (first, end, top, bottom) = index.paint_window(-11200., 600., 48., 1.5, 0.35);
        assert!(first > 0 && end < 300 && end - first < 20);
        assert!(top < 11200. && index.row_tops[end] > 11200. + 600.);
        assert_eq!(
            top + (index.row_tops[end] - index.row_tops[first]) + bottom,
            index.extent
        );
        assert_eq!(index.paint_window(0., 600., 48., 1.5, 0.35).0, 0);
    }
    #[test]
    fn word_events_cover_exact_cues_and_strict_paint_release_without_frame_scans() {
        let rows: ModelRc<VeyLrcRow> = Rc::new(VecModel::from(vec![VeyLrcRow {
            parts: Rc::new(VecModel::from(vec![
                VeyLrcWord {
                    start_ms: 1000.,
                    duration_ms: 200.,
                    ..Default::default()
                },
                VeyLrcWord {
                    start_ms: 1200.,
                    duration_ms: 300.,
                    ..Default::default()
                },
            ]))
            .into(),
            ..Default::default()
        }]))
        .into();
        let index = FollowIndex::new(&rows, 1);
        assert!(!index.can_prepare(0, 0, -1001));
        assert!(index.can_prepare(0, 0, -1000));
        assert!(index.can_prepare(0, 0, 3700));
        assert!(!index.can_prepare(0, 0, 3701));
        let mut changed = vec![];
        index.changed_words(1000, 1199, &mut changed);
        assert!(changed.is_empty());
        index.changed_words(1199, 1200, &mut changed);
        assert_eq!(changed, vec![0]); // Adjacent end/start is one row event.
        changed.clear();
        index.changed_words(1500, 3700, &mut changed);
        assert!(changed.is_empty());
        index.changed_words(3700, 3701, &mut changed);
        assert_eq!(changed, vec![0]);
        changed.clear();
        index.changed_words(4000, 500, &mut changed);
        assert!(changed.is_empty()); // Seeks are handled by the driver's reset band.
    }
    #[test]
    fn sung_prefix_can_be_prepared_after_a_late_seek_and_releases_at_line_deadline() {
        let rows: ModelRc<VeyLrcRow> = std::rc::Rc::new(slint::VecModel::from(vec![VeyLrcRow {
            end_ms: 9000.,
            parts: std::rc::Rc::new(slint::VecModel::from(vec![crate::VeyLrcWord {
                start_ms: 0.,
                duration_ms: 300.,
                ..Default::default()
            }]))
            .into(),
            ..Default::default()
        }]))
        .into();
        let index = FollowIndex::new(&rows, 1);
        assert!(index.can_prepare(0, 0, 6500));
        assert!(index.can_prepare(0, 0, 10500));
        assert!(!index.can_prepare(0, 0, 10501));
        let mut changed = vec![];
        index.changed_words(10500, 10501, &mut changed);
        assert_eq!(changed, vec![0]);
    }
    #[test]
    fn scroll_lead_is_bounded_and_never_changes_paused_or_reduced_time() {
        assert_eq!(FollowIndex::scroll_time(1000, true, false, 500), 1500);
        assert_eq!(FollowIndex::scroll_time(1000, true, false, 0), 1000);
        assert_eq!(FollowIndex::scroll_time(1000, false, false, 500), 1000);
        assert_eq!(FollowIndex::scroll_time(1000, true, true, 500), 1000);
        assert_eq!(FollowIndex::scroll_time(1000, true, false, -100), 900);
        assert_eq!(
            FollowIndex::scroll_time(i64::MAX, true, false, 540),
            i64::MAX
        );
    }
    #[test]
    fn one_long_cue_follows_its_fill_across_fragments_instead_of_jumping_to_the_last() {
        let rows: ModelRc<VeyLrcRow> = Rc::new(VecModel::from(
            [0., 0.5]
                .into_iter()
                .map(|offset| VeyLrcRow {
                    source_index: 0,
                    parts: Rc::new(VecModel::from(vec![VeyLrcWord {
                        start_ms: 1000.,
                        duration_ms: 4000.,
                        cue_offset: offset,
                        cue_span: 0.5,
                        ..Default::default()
                    }]))
                    .into(),
                    ..Default::default()
                })
                .collect::<Vec<_>>(),
        ))
        .into();
        let normal = FollowIndex::new(&rows, 1);
        assert_eq!(normal.visual(0, 1000), Some(0));
        assert_eq!(normal.visual(0, 2999), Some(0));
        assert_eq!(normal.visual(0, 3000), Some(1));
        assert_eq!(normal.visual(0, 1200), Some(0));
    }

    #[test]
    fn follows_real_word_cues_into_wrapped_rows_and_seeks_back() {
        let rows: ModelRc<VeyLrcRow> = Rc::new(VecModel::from(vec![
            VeyLrcRow {
                source_index: 0,
                parts: Rc::new(VecModel::from(vec![VeyLrcWord {
                    start_ms: 1000.,
                    ..Default::default()
                }]))
                .into(),
                ..Default::default()
            },
            VeyLrcRow {
                source_index: 0,
                parts: Rc::new(VecModel::from(vec![VeyLrcWord {
                    start_ms: 2000.,
                    ..Default::default()
                }]))
                .into(),
                ..Default::default()
            },
            VeyLrcRow {
                source_index: 0,
                secondary: true,
                ..Default::default()
            },
            VeyLrcRow {
                source_index: 1,
                ..Default::default()
            },
        ]))
        .into();
        let index = FollowIndex::new(&rows, 2);
        assert_eq!(index.visual(0, 1800), Some(0));
        assert_eq!(index.visual(0, 2500), Some(1));
        assert_eq!(index.visual(0, 1000), Some(0));
        assert_eq!(index.visual(1, 9000), Some(3));
        assert_eq!(index.visual(2, 9000), None);
    }
}
