//! Braccato provider-chain semantics: deterministic quality order, validation,
//! cancellation, and a bounded cache keyed by song as well as provider.
use super::types::Lyric;
use crate::lyrics::{LyricsAlternative, LyricsSyncType};
use std::collections::HashMap;
pub fn rank(quality: LyricsSyncType) -> u8 {
    match quality {
        LyricsSyncType::RichSync => 0,
        LyricsSyncType::Word => 1,
        LyricsSyncType::Synced => 2,
        LyricsSyncType::Plain => 3,
    }
}
/// Unified lyric provider priority pyramid (lower number = higher priority).
/// Mirrors Blueberry Melody's catalog ranking so client and server pick the
/// same winner whenever two providers offer the same real timing quality.
pub fn provider_rank(provider: &str) -> u8 {
    match provider.trim().to_lowercase().as_str() {
        "blueberry" | "blueberry melody" => 0,
        "unison" => 1,
        "binimum" => 2,
        "dacubeking" => 3,
        "better lyrics" | "betterlyrics" => 4,
        "musixmatch" | "apple music" | "netease" => 5,
        "qq" | "qq music" | "qqmusic" => 6,
        "lrclib" => 7,
        "kugou" => 8,
        "youtube" | "youtube music" | "ytmusic" => 9,
        _ => 10,
    }
}
pub fn similarity(a: &str, b: &str) -> f64 {
    // JS's comparison is over UTF-16 code units, including repeated bigrams.
    let a = a.to_lowercase().encode_utf16().collect::<Vec<_>>();
    let b = b.to_lowercase().encode_utf16().collect::<Vec<_>>();
    if a.len() < 2 || b.len() < 2 {
        return 0.;
    }
    let mut counts = HashMap::new();
    for w in a.windows(2) {
        *counts.entry((w[0], w[1])).or_insert(0usize) += 1;
    }
    let mut matched = 0;
    for w in b.windows(2) {
        if let Some(n) = counts.get_mut(&(w[0], w[1])).filter(|n| **n > 0) {
            *n -= 1;
            matched += 1;
        }
    }
    2. * matched as f64 / (a.len() + b.len() - 2) as f64
}
/// Text-accuracy validation via the core word-alignment contract
/// (`vey_lrc::validation`): both metrics must reach `threshold`
/// (a 0.0..=1.0 fraction; the acceptance default is 0.80). Timing is
/// never consulted — only the words of each lyric line are compared.
pub fn validate(reference: &str, lyrics: &[Lyric], threshold: f64) -> bool {
    if lyrics.is_empty() {
        return false;
    }
    let candidate = lyrics
        .iter()
        .map(|l| l.words.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    #[cfg(not(target_arch = "wasm32"))]
    {
        let result = vey_lrc::validation::validate_lyrics_candidate(reference, &candidate);
        let percent = threshold.clamp(0.0, 1.0) * 100.0;
        result.word_accuracy >= percent && result.sequence_similarity >= percent
    }
    #[cfg(target_arch = "wasm32")]
    {
        similarity(reference, &candidate) >= threshold.clamp(0.0, 1.0)
    }
}
/// Richness ordering for semantic de-duplication: word/syllable timing
/// beats line-synced beats plain. Lower is richer. The sync type alone is
/// not trusted: it is resolved first via `effective_sync_type` (which
/// inspects the payload), so a stale `Plain` label on a word-timed
/// alternative cannot win over a genuinely richer twin.
fn timing_richness(alt: &LyricsAlternative) -> u8 {
    rank(crate::vey_lrc_core::effective_sync_type(alt))
}

/// Plain lyric text: `line.text` only (parts carry timing, never read).
fn alternative_plain_text(alt: &LyricsAlternative) -> String {
    alt.lyrics
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Semantic duplicate key: lowercased provider label + normalized plain
/// text. Alternatives equal under this key are the same lyric from the same
/// source differing only in metadata (timestamps, source URL, submitter,
/// validation provenance, ...), so they collapse to one entry.
fn semantic_dedup_key(alt: &LyricsAlternative) -> (String, String) {
    let normalized = plain_text_to_normalized(&alternative_plain_text(alt));
    (alt.provider.trim().to_lowercase(), normalized)
}

/// Normalize plain text for the semantic key. On native builds this is the
/// `vey-lrc` contract normalizer (`vey_lrc::validation::normalize_lyrics_text`).
/// On wasm the `vey-lrc` crate is not linked, so fall back to a local
/// case-fold + whitespace collapse that agrees on the common inputs
/// (case, surrounding whitespace, blank lines) used by dedup keys.
fn plain_text_to_normalized(text: &str) -> String {
    #[cfg(not(target_arch = "wasm32"))]
    {
        vey_lrc::validation::normalize_lyrics_text(text)
    }
    #[cfg(target_arch = "wasm32")]
    {
        text.split_whitespace()
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// De-duplicate alternatives semantically: two alternatives with the same
/// lowercased provider label and the same normalized plain text are
/// duplicates even when their metadata or timing payloads differ. The
/// richest variant per key wins (word/syllable timing > line-synced >
/// plain); ties keep the first occurrence. The relative order of kept
/// items is preserved.
///
/// This is the single shared de-duplication helper for the vey-side lyrics
/// pipeline: `normalize_alternatives` (this module) and the
/// `lyrics_service` convert/integrate paths all route through it.
pub(crate) fn dedup_alternatives(alternatives: Vec<LyricsAlternative>) -> Vec<LyricsAlternative> {
    let mut slot_by_key: HashMap<(String, String), usize> = HashMap::new();
    let mut kept: Vec<LyricsAlternative> = Vec::with_capacity(alternatives.len());
    for alt in alternatives {
        let key = semantic_dedup_key(&alt);
        match slot_by_key.get(&key) {
            Some(&slot) => {
                if timing_richness(&alt) < timing_richness(&kept[slot]) {
                    kept[slot] = alt;
                }
            }
            None => {
                slot_by_key.insert(key, kept.len());
                kept.push(alt);
            }
        }
    }
    kept
}

pub fn normalize_alternatives(alternatives: &mut Vec<LyricsAlternative>) {
    alternatives.retain(|a| !a.lyrics.lines.is_empty());
    for alternative in alternatives.iter_mut() {
        alternative.sync_type = crate::vey_lrc_core::effective_sync_type(alternative);
    }
    // The rendering mode "richsync" covers both words and syllables. Prefer
    // actual syllable cues within that mode, without trusting provider labels.
    alternatives.sort_by_key(|a| {
        (
            rank(a.sync_type),
            !crate::lyrics::has_syllable_level_timing(&a.lyrics),
            provider_rank(&a.provider),
        )
    });
    // Semantic (not byte-identical) de-duplication: after the quality sort
    // the first variant of each (provider, normalized text) key is the
    // richest one, so `dedup_alternatives` keeps it and drops its twins.
    *alternatives = dedup_alternatives(std::mem::take(alternatives));
}

/// Keep distinct previous versions when a refresh returns only partial results.
/// Identical documents are deduplicated, with fresh results ordered first.
pub fn merge_refreshed_alternatives(
    mut fresh: Vec<LyricsAlternative>,
    previous: &[LyricsAlternative],
) -> Vec<LyricsAlternative> {
    fresh.extend_from_slice(previous);
    normalize_alternatives(&mut fresh);
    fresh
}

/// Only supplement ordinary line/plain caches; explicit local or richer
/// timed lyrics should remain untouched and do not need another lookup.
pub fn should_supplement_kugou(alternatives: &[LyricsAlternative]) -> bool {
    !alternatives.is_empty()
        && !alternatives.iter().any(|alt| {
            alt.provider.eq_ignore_ascii_case("kugou")
                || alt.provider == "Власні слова"
                || alt.provider == "Локальний файл"
                || matches!(
                    crate::vey_lrc_core::effective_sync_type(alt),
                    LyricsSyncType::Word | LyricsSyncType::RichSync
                )
        })
}

#[cfg(not(target_arch = "wasm32"))]
pub mod chain {
    use super::*;
    use std::{
        future::Future,
        pin::Pin,
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
        time::{Duration, Instant},
    };
    #[derive(Clone, Default)]
    pub struct Context {
        pub song: String,
        pub artist: String,
        pub album: String,
        pub duration_ms: i64,
        pub video_id: Option<String>,
        pub cancelled: Arc<AtomicBool>,
    }
    pub type Fetch = Arc<
        dyn Fn(
                Context,
            )
                -> Pin<Box<dyn Future<Output = Result<Option<LyricsAlternative>, String>> + Send>>
            + Send
            + Sync,
    >;
    pub struct Provider {
        pub key: String,
        pub quality: LyricsSyncType,
        pub fetch: Fetch,
    }
    #[derive(Default)]
    pub struct Options {
        pub priority: Vec<String>,
        pub disabled: Vec<String>,
        pub reference: Option<String>,
        pub threshold: Option<f64>,
    }
    #[derive(Default)]
    pub struct Report {
        pub result: Option<LyricsAlternative>,
        pub errors: Vec<(String, String)>,
        pub attempted: Vec<String>,
        pub cache_hits: usize,
    }
    #[derive(Default)]
    pub struct ProviderChain {
        providers: Vec<Provider>,
        cache: HashMap<String, (Instant, Option<LyricsAlternative>)>,
    }
    impl ProviderChain {
        pub fn register(&mut self, p: Provider) {
            self.unregister(&p.key);
            self.providers.push(p);
        }
        pub fn unregister(&mut self, key: &str) {
            self.providers.retain(|p| p.key != key);
            self.cache
                .retain(|k, _| !k.starts_with(&format!("{key}\0")));
        }
        pub fn clear_cache(&mut self) {
            self.cache.clear();
        }
        pub async fn fetch(&mut self, ctx: Context, opts: Options) -> Report {
            let mut order = (0..self.providers.len()).collect::<Vec<_>>();
            if opts.priority.is_empty() {
                order.sort_by_key(|i| rank(self.providers[*i].quality));
            } else {
                order = opts
                    .priority
                    .iter()
                    .filter_map(|k| self.providers.iter().position(|p| &p.key == k))
                    .collect();
            }
            let mut report = Report::default();
            for i in order {
                if ctx.cancelled.load(Ordering::Relaxed) {
                    break;
                }
                let p = &self.providers[i];
                if opts.disabled.contains(&p.key) {
                    continue;
                }
                let key = format!(
                    "{}\0{}\0{}\0{}\0{}\0{}",
                    p.key,
                    ctx.song,
                    ctx.artist,
                    ctx.album,
                    ctx.duration_ms,
                    ctx.video_id.as_deref().unwrap_or("")
                );
                report.attempted.push(p.key.clone());
                let result = if let Some((_, hit)) = self
                    .cache
                    .get(&key)
                    .filter(|(time, _)| time.elapsed() < Duration::from_secs(3600))
                {
                    report.cache_hits += 1;
                    Ok(hit.clone())
                } else {
                    (p.fetch)(ctx.clone()).await
                };
                if ctx.cancelled.load(Ordering::Relaxed) {
                    break;
                }
                match result {
                    Ok(result) => {
                        if self.cache.len() >= 256 {
                            if let Some(oldest) = self
                                .cache
                                .iter()
                                .min_by_key(|(_, v)| v.0)
                                .map(|(k, _)| k.clone())
                            {
                                self.cache.remove(&oldest);
                            }
                        }
                        self.cache.insert(key, (Instant::now(), result.clone()));
                        if let Some(result) = result.filter(|a| !a.lyrics.lines.is_empty()) {
                            let acceptable = opts.reference.as_ref().is_none_or(|reference| {
                                let candidate = result
                                    .lyrics
                                    .lines
                                    .iter()
                                    .map(|l| l.text.as_str())
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                let validation = vey_lrc::validation::validate_lyrics_candidate(
                                    reference, &candidate,
                                );
                                // Fixed acceptance floor: >=80% on both
                                // metrics, unless the caller raised it via
                                // `threshold` (0.0..=1.0 fraction).
                                let floor = opts
                                    .threshold
                                    .map(|t| t.clamp(0.0, 1.0) * 100.0)
                                    .unwrap_or(80.0)
                                    .max(80.0);
                                validation.word_accuracy >= floor
                                    && validation.sequence_similarity >= floor
                            });
                            if acceptable {
                                report.result = Some(result);
                                break;
                            }
                        }
                    }
                    Err(error) => report.errors.push((p.key.clone(), error)),
                }
            }
            report
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[tokio::test]
        async fn cache_is_track_scoped_and_cancellation_stops_work() {
            let mut chain = ProviderChain::default();
            chain.register(Provider {
                key: "test".into(),
                quality: LyricsSyncType::Plain,
                fetch: Arc::new(|ctx| {
                    Box::pin(async move {
                        Ok(Some(LyricsAlternative {
                            provider: "test".into(),
                            sync_type: LyricsSyncType::Plain,
                            format: "txt".into(),
                            lyrics: crate::lyrics::parse_plain(&ctx.song),

                            ..Default::default()
                        }))
                    })
                }),
            });
            let a = Context {
                song: "First".into(),
                ..Default::default()
            };
            assert_eq!(
                chain
                    .fetch(a.clone(), Options::default())
                    .await
                    .result
                    .unwrap()
                    .lyrics
                    .lines[0]
                    .text,
                "First"
            );
            assert_eq!(chain.fetch(a, Options::default()).await.cache_hits, 1);
            let b = Context {
                song: "Second".into(),
                ..Default::default()
            };
            assert_eq!(
                chain
                    .fetch(b.clone(), Options::default())
                    .await
                    .result
                    .unwrap()
                    .lyrics
                    .lines[0]
                    .text,
                "Second"
            );
            b.cancelled.store(true, Ordering::Relaxed);
            assert!(chain
                .fetch(b, Options::default())
                .await
                .attempted
                .is_empty());
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unison_first_and_distinct_versions_survive() {
        let make = |provider: &str, text: &str| LyricsAlternative {
            provider: provider.into(),
            sync_type: LyricsSyncType::Plain,
            format: "txt".into(),
            lyrics: crate::lyrics::parse_plain(text),

            ..Default::default()
        };
        let mut versions = vec![
            make("LRCLib", "one"),
            make("Unison", "first"),
            make("Unison", "second"),
            make("Unison", "first"),
        ];
        normalize_alternatives(&mut versions);
        assert_eq!(versions.len(), 3);
        assert_eq!(versions[0].provider, "Unison");
        assert_eq!(versions[1].lyrics.lines[0].text, "second");
        assert_eq!(versions[2].provider, "LRCLib");
    }
    #[test]
    fn synchronized_lyrics_outrank_plain_lyrics_across_providers() {
        // Distinct plain text on purpose: a plain variant with the same
        // provider and normalized text as a synced one is now a semantic
        // duplicate (see `semantic_dedup_*` tests) and would collapse.
        let plain = LyricsAlternative {
            provider: "Unison".into(),
            sync_type: LyricsSyncType::Plain,
            format: "txt".into(),
            lyrics: crate::lyrics::parse_plain("plain line"),

            ..Default::default()
        };
        let (lyrics, format, sync_type) = crate::lyrics::parse_payload("[00:01.00]line").unwrap();
        let synced = LyricsAlternative {
            provider: "LRCLib".into(),
            sync_type,
            format: format.into(),
            lyrics,

            ..Default::default()
        };
        let (lyrics, format, sync_type) = crate::lyrics::parse_payload("[00:02.00]line").unwrap();
        let better_synced = LyricsAlternative {
            provider: "Unison".into(),
            sync_type,
            format: format.into(),
            lyrics,

            ..Default::default()
        };
        let mut versions = vec![plain, synced, better_synced];
        normalize_alternatives(&mut versions);
        assert_eq!(versions[0].provider, "Unison");
        assert_eq!(versions[0].lyrics.lines[0].start_ms, 2000);
        assert_eq!(versions[1].provider, "LRCLib");
        assert_eq!(versions[2].sync_type, LyricsSyncType::Plain);
    }
    #[test]
    fn similarity_counts_repeated_pairs() {
        assert_eq!(similarity("hello", "hello"), 1.);
        assert_eq!(similarity("a", "a"), 0.);
        assert!(similarity("aaaa", "aabb") < 1.);
    }
    #[test]
    fn semantic_dedup_collapses_metadata_only_twins_keeping_richest() {
        // Same provider + same normalized text, differing only in timing
        // and metadata: these survived the old byte-identical dedup.
        let plain = LyricsAlternative {
            provider: "unison".into(),
            sync_type: LyricsSyncType::Plain,
            format: "txt".into(),
            lyrics: crate::lyrics::parse_plain("Hello world"),
            source_url: Some("https://example.invalid/plain".into()),
            ..Default::default()
        };
        let (lyrics, format, sync_type) =
            crate::lyrics::parse_payload("[00:01.00]Hello world").unwrap();
        let synced = LyricsAlternative {
            provider: "Unison".into(),
            sync_type,
            format: format.into(),
            lyrics,
            source_url: Some("https://example.invalid/synced".into()),
            ..Default::default()
        };
        let mut versions = vec![plain, synced];
        normalize_alternatives(&mut versions);
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].sync_type, LyricsSyncType::Synced);
        assert_eq!(versions[0].lyrics.lines[0].start_ms, 1000);
        assert_eq!(
            versions[0].source_url.as_deref(),
            Some("https://example.invalid/synced")
        );
    }
    #[test]
    fn semantic_dedup_case_and_whitespace_variants_collide() {
        let make = |provider: &str, text: &str| LyricsAlternative {
            provider: provider.into(),
            sync_type: LyricsSyncType::Plain,
            format: "txt".into(),
            lyrics: crate::lyrics::parse_plain(text),
            ..Default::default()
        };
        let mut versions = vec![
            make("LRCLib", "Hello world"),
            make("lrclib", "hello   World"),
            make("LRCLib", "different line"),
        ];
        normalize_alternatives(&mut versions);
        assert_eq!(versions.len(), 2);
    }
    #[test]
    fn semantic_dedup_keeps_richest_regardless_of_order() {
        // A later synced twin replaces an earlier plain one in place;
        // the slot (and thus relative order) is the first occurrence's.
        let (lyrics, format, sync_type) =
            crate::lyrics::parse_payload("[00:03.00]line one").unwrap();
        let synced = LyricsAlternative {
            provider: "KuGou".into(),
            sync_type,
            format: format.into(),
            lyrics,
            ..Default::default()
        };
        let other = LyricsAlternative {
            provider: "LRCLib".into(),
            sync_type: LyricsSyncType::Plain,
            format: "txt".into(),
            lyrics: crate::lyrics::parse_plain("other"),
            ..Default::default()
        };
        let plain_twin = LyricsAlternative {
            provider: "kugou".into(),
            sync_type: LyricsSyncType::Plain,
            format: "txt".into(),
            lyrics: crate::lyrics::parse_plain("line one"),
            ..Default::default()
        };
        let mut versions = vec![plain_twin, other, synced];
        normalize_alternatives(&mut versions);
        assert_eq!(versions.len(), 2);
        let kugou = versions
            .iter()
            .find(|a| a.provider.eq_ignore_ascii_case("kugou"))
            .unwrap();
        assert_eq!(kugou.sync_type, LyricsSyncType::Synced);
        assert_eq!(kugou.lyrics.lines[0].start_ms, 3000);
    }
}
