use super::*;
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Session {
    pub(super) api: String,
    pub(super) token: String,
    pub(super) id: String,
    pub(super) email: String,
    pub(super) name: String,
    pub(super) nickname: String,
    pub(super) bio: String,
    pub(super) discord: String,
    pub(super) avatar_url: String,
    pub(super) created_at: String,
    pub(super) expires_at: u64,
    pub(super) premium: bool,
    pub(super) revision: Option<u64>,
    pub(super) auto_sync: bool,
    pub(super) auto_upload: bool,
    pub(super) uploaded: BTreeSet<String>,
    /// Local acknowledgement of durable Blueberry queue submissions. This is
    /// never sent to the account API or shared catalog.
    pub(super) catalog_uploaded: BTreeMap<String, String>,
    pub(super) analysis_uploaded: BTreeMap<String, String>,
    pub(super) history_uploaded: BTreeMap<String, String>,
    pub(super) share_listening_history: bool,
    pub(super) server_model_version: u32,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct CloudLibrary {
    pub(super) tracks: Vec<Track>,
    pub(super) likes: BTreeSet<String>,
    pub(super) playlists: Vec<Playlist>,
    pub(super) history: Vec<History>,
    #[serde(rename = "catalogLibraryKeys")]
    pub(super) catalog_library_keys: BTreeSet<String>,
    pub(super) recommendations: RecommendationModel,
    #[serde(serialize_with = "serialize_cloud_settings")]
    pub(super) settings: Settings,
    pub(super) offsets: BTreeMap<String, i64>,
    pub(super) lyrics_choices: BTreeMap<String, crate::services::LyricsChoice>,
    #[serde(rename = "autoUpload")]
    pub(super) auto_upload: bool,
    /// Derived YTM connection state (owner/label/baselines) so a new device
    /// does not conflict on first pull. Raw Google cookies are never synced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) yt_owner: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) yt_label: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) yt_baselines: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CatalogImportTrack {
    pub(super) path: String,
    pub(super) title: String,
    pub(super) artist: String,
    pub(super) album: String,
    pub(super) duration_secs: f64,
    pub(super) thumbnail_url: String,
    pub(super) clip_video_id: Option<String>,
    pub(super) source_url: String,
    pub(super) youtube_music_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) local_source_key: Option<String>,
    pub(super) recording_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) lyrics_provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) lyrics_sync_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) lyrics_language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) lyrics_line_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) lyrics_has_romanization: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) lyrics_has_translation: Option<bool>,
    pub(super) lyrics_text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) lyrics_tracks: Vec<CatalogLyricsTrack>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) lyrics_variants: Vec<crate::lyrics::LyricsAlternative>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) signals: Option<CatalogUserSignals>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) model_features: Option<CatalogModelFeatures>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CatalogModelFeatures {
    pub(super) model_version: u32,
    pub(super) predicted_affinity: f32,
    pub(super) completion_rate: f32,
    pub(super) skip_rate: f32,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CatalogUserSignals {
    pub(super) play_count: u32,
    pub(super) completion_count: u32,
    pub(super) skip_count: u32,
    pub(super) played_at: u64,
    pub(super) liked: bool,
    pub(super) track_taste_score: i16,
    pub(super) artist_taste_score: i16,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct HistoryBatchEntry {
    pub(super) track: CatalogImportTrack,
    pub(super) played_at: u64,
    pub(super) duration_played: u32,
}

pub(crate) fn recording_type(title: &str) -> &'static str {
    const MARKERS: &[(&str, &str)] = &[
        ("remix", "remix"),
        ("re mix", "remix"),
        ("mix", "mix"),
        ("live", "live"),
        ("acoustic", "acoustic"),
        ("instrumental", "instrumental"),
        ("cover", "cover"),
        ("karaoke", "mix"),
        ("demo", "mix"),
        ("radio edit", "mix"),
        ("remaster", "mix"),
        ("remastered", "mix"),
        ("sped up", "mix"),
        ("slowed", "mix"),
        ("nightcore", "mix"),
        ("8d", "mix"),
        ("bass boosted", "mix"),
        ("reverb", "mix"),
        ("chopped and screwed", "mix"),
        ("mashup", "mix"),
        ("bootleg", "mix"),
        ("fan made", "mix"),
        ("tribute", "mix"),
        ("extended mix", "mix"),
        ("club mix", "mix"),
        ("short", "mix"),
        ("teaser", "mix"),
        ("trailer", "mix"),
        ("preview", "mix"),
        ("loop", "mix"),
    ];
    fn has_phrase(text: &str, phrase: &str, suffix_only: bool) -> bool {
        let words = text
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let target = phrase.split_whitespace().collect::<Vec<_>>();
        if target.len() > words.len() {
            return false;
        }
        let matches =
            |window: &[String]| window.iter().map(String::as_str).eq(target.iter().copied());
        if suffix_only {
            matches(&words[words.len() - target.len()..])
        } else {
            words.windows(target.len()).any(matches)
        }
    }

    let mut marked_segments = Vec::new();
    for (index, open) in title
        .char_indices()
        .filter(|(_, ch)| *ch == '(' || *ch == '[')
    {
        let close = if open == '(' { ')' } else { ']' };
        if let Some(end) = title[index + open.len_utf8()..].find(close) {
            marked_segments.push(&title[index + open.len_utf8()..index + open.len_utf8() + end]);
        }
    }
    if let Some((_, suffix)) = title.rsplit_once(" - ") {
        marked_segments.push(suffix);
    }
    for (marker, kind) in MARKERS {
        if marked_segments
            .iter()
            .any(|segment| has_phrase(segment, marker, false))
            || has_phrase(title, marker, true)
        {
            return kind;
        }
    }
    "unknown"
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CatalogLyricsTrack {
    pub(super) kind: String,
    pub(super) lang: String,
    pub(super) text: String,
}

pub(super) fn sync_type_rank(sync_type: crate::lyrics::LyricsSyncType) -> u8 {
    match sync_type {
        crate::lyrics::LyricsSyncType::RichSync => 0,
        crate::lyrics::LyricsSyncType::Word => 1,
        crate::lyrics::LyricsSyncType::Synced => 2,
        crate::lyrics::LyricsSyncType::Plain => 3,
    }
}

/// Deterministic lyric variant score: sync tier first, then provider pyramid,
/// then richness (timing coverage, romanization/translation layers, line count).
pub(super) fn lyric_variant_score(
    item: &crate::lyrics::LyricsAlternative,
) -> (bool, u8, bool, bool, std::cmp::Reverse<u8>, usize, usize) {
    let non_empty_lines = item
        .lyrics
        .lines
        .iter()
        .filter(|l| !l.text.trim().is_empty())
        .count();
    let has_text = non_empty_lines > 0;
    let quality = 4u8.saturating_sub(sync_type_rank(item.sync_type));
    let has_syllables = crate::lyrics::has_syllable_level_timing(&item.lyrics);
    let has_layers = item.lyrics.lines.iter().any(|l| {
        !l.romanization.trim().is_empty()
            || !l.timed_romanization.is_empty()
            || !l.translation.trim().is_empty()
            || !l.translations.is_empty()
    });
    let timed_parts: usize = item.lyrics.lines.iter().map(|l| l.parts.len()).sum();
    (
        has_text,
        quality,
        has_syllables,
        has_layers,
        std::cmp::Reverse(crate::vey_lrc_core::providers::provider_rank(
            &item.provider,
        )),
        timed_parts,
        non_empty_lines,
    )
}

/// Pack and sort lyric alternatives client-side before sending to Blueberry D1:
/// 1) Normalize sync_type from actual timing density,
/// 2) Keep only the single highest-scoring provider per sync_type (dedup),
/// 3) Drop dominated lower-sync-tier variants from equal-or-worse providers so
///    D1 writes stay minimal (100k writes/day budget),
/// 4) Sort deterministically (RichSync -> Word -> Synced -> Plain, then provider rank),
/// 5) Strip empty lines & whitespace bloat to shrink JSON payload.
pub(super) fn pack_lyric_alternatives(
    raw: impl IntoIterator<Item = crate::lyrics::LyricsAlternative>,
) -> Vec<crate::lyrics::LyricsAlternative> {
    use crate::lyrics::{
        has_any_timing, has_part_level_timing, has_syllable_level_timing, LyricsSyncType,
    };

    let mut best_by_type = BTreeMap::<u8, crate::lyrics::LyricsAlternative>::new();
    for mut alternative in raw {
        alternative.provider = alternative.provider.trim().to_string();
        alternative.format = alternative.format.trim().to_ascii_lowercase();
        alternative
            .lyrics
            .lines
            .retain(|line| !line.text.trim().is_empty());
        if alternative.lyrics.lines.is_empty() {
            continue;
        }
        alternative.sync_type = if has_syllable_level_timing(&alternative.lyrics) {
            LyricsSyncType::RichSync
        } else if has_part_level_timing(&alternative.lyrics) {
            LyricsSyncType::Word
        } else if has_any_timing(&alternative.lyrics) {
            LyricsSyncType::Synced
        } else {
            LyricsSyncType::Plain
        };
        let key = sync_type_rank(alternative.sync_type);
        match best_by_type.get_mut(&key) {
            Some(prior) => {
                if lyric_variant_score(&alternative) > lyric_variant_score(prior) {
                    *prior = alternative;
                }
            }
            None => {
                best_by_type.insert(key, alternative);
            }
        }
    }

    // Keep strictly non-dominated variants: always keep the best (highest sync_type);
    // keep a lower sync_type only if it comes from a strictly better-ranked provider
    // or carries romanization/translation layers that the best variant lacks.
    let mut sorted: Vec<crate::lyrics::LyricsAlternative> = best_by_type.into_values().collect();
    sorted.sort_by(|a, b| {
        sync_type_rank(a.sync_type)
            .cmp(&sync_type_rank(b.sync_type))
            .then_with(|| {
                crate::vey_lrc_core::providers::provider_rank(&a.provider)
                    .cmp(&crate::vey_lrc_core::providers::provider_rank(&b.provider))
            })
            .then_with(|| a.provider.cmp(&b.provider))
    });
    if sorted.len() <= 1 {
        return sorted;
    }
    let best_rank = crate::vey_lrc_core::providers::provider_rank(&sorted[0].provider);
    let best_has_layers = !catalog_lyrics_tracks(&sorted[0].lyrics).is_empty();
    let mut packed = Vec::with_capacity(sorted.len());
    for (idx, item) in sorted.into_iter().enumerate() {
        if idx == 0 {
            packed.push(item);
            continue;
        }
        let rank = crate::vey_lrc_core::providers::provider_rank(&item.provider);
        let adds_layers = !best_has_layers && !catalog_lyrics_tracks(&item.lyrics).is_empty();
        if rank < best_rank || adds_layers {
            packed.push(item);
        }
    }
    packed
}

// Keep each request below the Worker's 1 MiB limit. A track can span requests;
// the caller acknowledges it only after its final fragment succeeds.
pub(super) fn split_catalog_track(
    item: &CatalogImportTrack,
) -> Result<Vec<CatalogImportTrack>, String> {
    const LIMIT: usize = 840_000;
    let mut current = item.clone();
    let variants = std::mem::take(&mut current.lyrics_variants);
    let mut parts = Vec::new();
    for variant in variants {
        if serde_json::to_vec(&variant)
            .map_err(|_| "Помилка тексту".to_string())?
            .len()
            > 800_000
        {
            return Err("Одна версія тексту завелика для сервера каталогу".into());
        }
        current.lyrics_variants.push(variant);
        if current.lyrics_variants.len() > 100
            || serde_json::to_vec(&current)
                .map_err(|_| "Помилка каталогу".to_string())?
                .len()
                > LIMIT
        {
            let variant = current.lyrics_variants.pop().unwrap();
            parts.push(current);
            current = item.clone();
            current.lyrics_text.clear();
            current.lyrics_tracks.clear();
            current.lyrics_variants.clear();
            current.lyrics_variants.push(variant);
            if serde_json::to_vec(&current)
                .map_err(|_| "Помилка каталогу".to_string())?
                .len()
                > LIMIT
            {
                return Err("Одна версія тексту завелика для сервера каталогу".into());
            }
        }
    }
    parts.push(current);
    Ok(parts)
}

pub(super) async fn send_catalog_batch(
    s: &Session,
    batch: &[(String, String, CatalogImportTrack, bool)],
) -> Result<(), String> {
    let paths = batch
        .iter()
        .map(|(_, _, item, _)| item.path.as_str())
        .collect::<BTreeSet<_>>();
    if !(10..=50).contains(&batch.len()) || paths.len() != batch.len() {
        return Err("Пакет каталогу має містити 10–50 унікальних пісень".into());
    }
    let payload = batch
        .iter()
        .map(|(_, _, item, _)| {
            let mut item = item.clone();
            item.signals = None;
            item
        })
        .collect::<Vec<_>>();
    let value = request(
        s,
        "catalog/import",
        "POST",
        Some(json!({"batchVersion":1,"items":payload})),
    )
    .await?;
    if value["catalogVersion"].as_u64() != Some(2) {
        return Err("Сервер каталогу ще не підтримує всі версії текстів".into());
    }
    if batch
        .iter()
        .any(|(_, _, item, _)| item.path.starts_with("local://"))
        && value["localCatalogVersion"].as_u64() != Some(1)
    {
        return Err("Сервер каталогу ще не підтримує локальні записи".into());
    }
    if value["accepted"].as_u64().unwrap_or(0) as usize != batch.len() {
        return Err("Blueberry прийняв лише частину пакета каталогу".into());
    }
    // Items were accepted into the pipeline only if the server reports them
    // eligible/queued; an all-ineligible batch must retry, not silently ack.
    let eligible = value["eligible"].as_u64().unwrap_or(0);
    let queued = value["queued"].as_u64().unwrap_or(0);
    if !batch.is_empty() && eligible == 0 && queued == 0 {
        return Err("Blueberry не прийняв жодної пісні пакета каталогу".into());
    }
    Ok(())
}

pub(super) async fn send_analysis_batch(
    s: &Session,
    batch: &[(String, String, CatalogImportTrack, bool)],
) -> Result<Option<u32>, String> {
    let items = batch.iter().map(|(_, _, item, _)| item).collect::<Vec<_>>();
    let paths = items
        .iter()
        .map(|item| item.path.as_str())
        .collect::<BTreeSet<_>>();
    if !(10..=50).contains(&items.len())
        || paths.len() != items.len()
        || items.iter().any(|item| item.signals.is_none())
    {
        return Err("Пакет аналізу має містити 10–50 унікальних пісень".into());
    }
    let value = request(
        s,
        "analysis/batch",
        "POST",
        Some(json!({"batchVersion":1,"items":items})),
    )
    .await?;
    if value["accepted"].as_u64() != Some(items.len() as u64)
        || value["batchVersion"].as_u64() != Some(1)
    {
        return Err("Blueberry не підтвердив пакет аналізу повністю".into());
    }
    Ok(value["modelVersion"]
        .as_u64()
        .and_then(|v| u32::try_from(v).ok()))
}

pub(super) fn apply_mini_model(store: &mut Store, value: &Value) -> Option<u32> {
    let version = u32::try_from(value["modelVersion"].as_u64()?).ok()?;
    if version == 0 || version <= store.recommendations.model_version {
        return Some(store.recommendations.model_version);
    }
    let w = &value["weights"];
    let num = |key: &str, fallback: f32| {
        w[key]
            .as_f64()
            .filter(|v| v.is_finite())
            .map(|v| v as f32)
            .unwrap_or(fallback)
    };
    let d = crate::services::MiniModelWeights::default();
    store.recommendations.weights = crate::services::MiniModelWeights {
        play: num("play", d.play),
        completion: num("completion", d.completion),
        skip: num("skip", d.skip),
        like: num("like", d.like),
        dislike: num("dislike", d.dislike),
        recency: num("recency", d.recency),
        artist_affinity: num("artistAffinity", d.artist_affinity),
        consensus: num("consensus", d.consensus),
        bias: num("bias", d.bias),
    }
    .sanitized();
    store.recommendations.model_version = version;
    store.recommendations.model_updated_at = value["updatedAt"]
        .as_u64()
        .unwrap_or_else(crate::services::now_ms);
    store.recommendations.trained_samples = value["trainedSamples"]
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(store.recommendations.trained_samples);
    if let Some(map) = value["trackScores"].as_object() {
        store.recommendations.server_track_boosts = map
            .iter()
            .filter(|(k, _)| k.starts_with("yt://") && cloud_key(k))
            .filter_map(|(k, v)| {
                let n = v.as_f64()?.round() as i64;
                Some((k.clone(), n.clamp(-25, 25) as i16))
            })
            .take(500)
            .collect();
    }
    if let Some(map) = value["artistScores"].as_object() {
        store.recommendations.server_artist_boosts = map
            .iter()
            .filter(|(k, _)| !k.trim().is_empty() && k.len() <= 120)
            .filter_map(|(k, v)| {
                let n = v.as_f64()?.round() as i64;
                Some((k.clone(), n.clamp(-25, 25) as i16))
            })
            .take(250)
            .collect();
    }
    store.refresh_recommendation_signals();
    Some(version)
}

pub(super) async fn send_history_batch(
    s: &Session,
    batch: &[(String, String, HistoryBatchEntry, bool)],
) -> Result<(), String> {
    let items = batch.iter().map(|(_, _, item, _)| item).collect::<Vec<_>>();
    let paths = items
        .iter()
        .map(|item| item.track.path.as_str())
        .collect::<BTreeSet<_>>();
    if !(10..=50).contains(&items.len()) || paths.len() != items.len() {
        return Err("Пакет історії має містити 10–50 унікальних пісень".into());
    }
    let value = request(
        s,
        "history/batch",
        "POST",
        Some(json!({"batchVersion":1,"items":items})),
    )
    .await?;
    if value["accepted"].as_u64() != Some(items.len() as u64)
        || value["batchVersion"].as_u64() != Some(1)
    {
        return Err("Blueberry не підтвердив пакет історії".into());
    }
    Ok(())
}

pub(super) fn catalog_lyrics_tracks(
    lyrics: &crate::lyrics::ParsedLyrics,
) -> Vec<CatalogLyricsTrack> {
    let source_language = lyrics.language.as_deref().unwrap_or("und");
    let romanization = lyrics
        .lines
        .iter()
        .map(|line| {
            if !line.romanization.trim().is_empty() {
                line.romanization.trim().to_string()
            } else {
                line.timed_romanization
                    .iter()
                    .map(|part| part.text.as_str())
                    .collect::<String>()
            }
        })
        .collect::<Vec<_>>();
    let mut result = Vec::new();
    if romanization.iter().any(|line| !line.trim().is_empty()) {
        result.push(CatalogLyricsTrack {
            kind: "romanization".into(),
            lang: format!("{}-Latn", source_language),
            text: romanization.join("\n"),
        });
    }

    let mut language_counts = BTreeMap::<String, usize>::new();
    for line in &lyrics.lines {
        for (language, text) in &line.translations {
            if !text.trim().is_empty() {
                *language_counts.entry(language.clone()).or_default() += 1;
            }
        }
    }
    let translation_language = language_counts
        .into_iter()
        .max_by(|(left_lang, left_count), (right_lang, right_count)| {
            left_count
                .cmp(right_count)
                .then_with(|| right_lang.cmp(left_lang))
        })
        .map(|(language, _)| language);
    let translations = lyrics
        .lines
        .iter()
        .map(|line| {
            if !line.translation.trim().is_empty() {
                line.translation.trim().to_string()
            } else {
                translation_language
                    .as_ref()
                    .and_then(|language| line.translations.get(language))
                    .map(|text| text.trim().to_string())
                    .unwrap_or_default()
            }
        })
        .collect::<Vec<_>>();
    if translations.iter().any(|line| !line.trim().is_empty()) {
        result.push(CatalogLyricsTrack {
            kind: "translation".into(),
            lang: translation_language.unwrap_or_else(|| "und".into()),
            text: translations.join("\n"),
        });
    }
    result
}

// Store.tracks is a metadata cache as well as a library index. Only the
// library projection and actual playback events may contribute catalog songs.
pub(super) fn catalog_sources(store: &Store) -> Vec<Track> {
    let mut tracks = store.library_tracks();
    tracks.extend(
        store
            .history
            .iter()
            .filter(|event| {
                event.play_count > 0 || event.completion_count > 0 || event.played_at > 0
            })
            .map(|event| event.track.clone()),
    );
    tracks
}

pub(super) fn catalog_candidates(
    store: &Store,
    uploaded: &BTreeMap<String, String>,
) -> Vec<(String, String, CatalogImportTrack)> {
    catalog_candidates_mode(store, uploaded, false)
}

pub(super) fn analysis_candidates(
    store: &Store,
    uploaded: &BTreeMap<String, String>,
) -> Vec<(String, String, CatalogImportTrack)> {
    catalog_candidates_mode(store, uploaded, true)
}

pub(super) fn history_candidates(
    store: &Store,
    uploaded: &BTreeMap<String, String>,
) -> Vec<(String, String, HistoryBatchEntry)> {
    use sha1::{Digest, Sha1};
    let identities = CloudIdentities::new(store);
    let mut catalog_tracks = catalog_candidates_mode(store, &BTreeMap::new(), false)
        .into_iter()
        .map(|(id, _, track)| (id, track))
        .collect::<BTreeMap<_, _>>();
    for event in &store.history {
        let Some(track) = identities.track(&event.track) else {
            continue;
        };
        let id = track.path.clone();
        if !id.starts_with("yt://") || catalog_tracks.contains_key(&id) {
            continue;
        }
        let mut candidate_store = store.clone();
        candidate_store.tracks.push(track);
        if let Some((_, _, candidate)) =
            catalog_candidates_mode(&candidate_store, &BTreeMap::new(), false)
                .into_iter()
                .find(|(candidate_id, _, _)| candidate_id == &id)
        {
            catalog_tracks.insert(id, candidate);
        }
    }
    let mut latest = BTreeMap::<String, (HistoryBatchEntry, String)>::new();
    for event in &store.history {
        if event.play_count == 0
            && event.completion_count == 0
            && event.skip_count == 0
            && event.played_at == 0
        {
            continue;
        }
        let Some(track) = identities.track(&event.track) else {
            continue;
        };
        if !track.path.starts_with("yt://") {
            continue;
        }
        let id = track.path.clone();
        let Some(mut catalog_track) = catalog_tracks.get(&id).cloned() else {
            continue;
        };
        catalog_track.lyrics_text.clear();
        catalog_track.lyrics_tracks.clear();
        catalog_track.lyrics_variants.clear();
        catalog_track.signals = None;
        let entry = HistoryBatchEntry {
            track: catalog_track,
            played_at: event.played_at,
            duration_played: 0,
        };
        let Ok(bytes) = serde_json::to_vec(&entry) else {
            continue;
        };
        let mut hash = Sha1::new();
        hash.update(b"history-batch-v1\0");
        hash.update(bytes);
        let fingerprint = format!("{:x}", hash.finalize());
        if latest
            .get(&id)
            .is_none_or(|(old, _)| old.played_at < entry.played_at)
        {
            latest.insert(id, (entry, fingerprint));
        }
    }
    latest
        .into_iter()
        .filter_map(|(id, (entry, fingerprint))| {
            (uploaded.get(&id) != Some(&fingerprint)).then_some((id, fingerprint, entry))
        })
        .collect()
}

fn catalog_candidates_mode(
    store: &Store,
    uploaded: &BTreeMap<String, String>,
    for_analysis: bool,
) -> Vec<(String, String, CatalogImportTrack)> {
    use sha1::{Digest, Sha1};

    let identities = CloudIdentities::new(store);
    let tracks = catalog_sources(store);
    let mut listening = BTreeMap::<String, CatalogUserSignals>::new();
    for event in &store.history {
        if let Some(id) = identities.track(&event.track).map(|track| track.path) {
            let signal = listening.entry(id).or_default();
            signal.play_count = signal.play_count.saturating_add(event.play_count);
            signal.completion_count = signal
                .completion_count
                .saturating_add(event.completion_count);
            signal.skip_count = signal.skip_count.saturating_add(event.skip_count);
            signal.played_at = signal.played_at.max(event.played_at);
        }
    }
    for key in &store.likes {
        if let Some(id) = identities.identity(key) {
            listening.entry(id).or_default().liked = true;
        }
    }
    let liked = store
        .likes
        .iter()
        .filter_map(|key| identities.identity(key))
        .collect::<BTreeSet<_>>();
    let track_taste = store
        .recommendations
        .track_weights
        .iter()
        .filter_map(|(key, score)| identities.identity(key).map(|id| (id, *score)))
        .collect::<BTreeMap<_, _>>();
    let disliked = store
        .recommendations
        .disliked_tracks
        .iter()
        .filter_map(|key| identities.identity(key))
        .collect::<BTreeSet<_>>();
    // A local file and its public track may each have different providers.
    let mut local_by_identity = BTreeMap::<String, Vec<&str>>::new();
    for track in &tracks {
        if let Some(id) = identities.track(track).map(|track| track.path) {
            local_by_identity
                .entry(id)
                .or_default()
                .push(track.path.as_str());
        }
    }
    let mut unique = BTreeMap::<String, Track>::new();
    for track in &tracks {
        let Some(track) = identities.track(track) else {
            continue;
        };
        if !track.path.starts_with("yt://")
            || recording_type(
                track
                    .catalog_metadata
                    .as_ref()
                    .map_or(&track.title, |meta| &meta.title),
            ) != "unknown"
            || track
                .catalog_metadata
                .as_ref()
                .map_or(&track.title, |meta| &meta.title)
                .trim()
                .is_empty()
            || track
                .catalog_metadata
                .as_ref()
                .map_or(&track.artist, |meta| &meta.artist)
                .trim()
                .is_empty()
            || track
                .catalog_metadata
                .as_ref()
                .map_or(&track.title, |meta| &meta.title)
                .eq_ignore_ascii_case("unknown title")
            || track
                .catalog_metadata
                .as_ref()
                .map_or(&track.artist, |meta| &meta.artist)
                .eq_ignore_ascii_case("unknown artist")
            || track
                .catalog_metadata
                .as_ref()
                .map_or(&track.title, |meta| &meta.title)
                .chars()
                .count()
                > 512
            || track
                .catalog_metadata
                .as_ref()
                .map_or(&track.artist, |meta| &meta.artist)
                .chars()
                .count()
                > 512
            || track
                .catalog_metadata
                .as_ref()
                .map_or(&track.album, |meta| &meta.album)
                .chars()
                .count()
                > 512
        {
            continue;
        }
        unique.entry(track.path.clone()).or_insert(track);
    }

    // A music video is an extra link on its audio recording. If that video is
    // also present in the library as a standalone YouTube row, send it only
    // through clipVideoId on the main song, never as a second catalog track.
    let attached_video_paths = unique
        .values()
        .filter_map(|track| {
            let song_id = track.path.strip_prefix("yt://")?;
            let clip_id = track.clip_video_id.as_deref()?;
            (clip_id != song_id && crate::services::video_id(clip_id))
                .then(|| format!("yt://{clip_id}"))
        })
        .collect::<HashSet<_>>();
    unique.retain(|path, _| !attached_video_paths.contains(path));

    unique
        .into_iter()
        .filter_map(|(id, track)| {
            let metadata = track.catalog_metadata.as_ref();
            let title = metadata.map_or_else(|| track.title.clone(), |meta| meta.title.clone());
            let artist = metadata.map_or_else(|| track.artist.clone(), |meta| meta.artist.clone());
            let album = metadata.map_or_else(|| track.album.clone(), |meta| meta.album.clone());
            let duration_secs = metadata.map_or(track.duration_secs, |meta| meta.duration_secs);
            let thumbnail_url = metadata.map_or_else(
                || track.thumbnail_url.clone(),
                |meta| {
                    if meta.thumbnail_url.trim().is_empty() {
                        track.thumbnail_url.clone()
                    } else {
                        meta.thumbnail_url.clone()
                    }
                },
            );
            let local_source_key = metadata
                .and_then(|meta| meta.local_source_key.clone())
                .filter(|key| {
                    key.strip_prefix("local://").is_some_and(|hash| {
                        hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
                    })
                })
                .or_else(|| {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        local_by_identity
                            .get(&id)
                            .into_iter()
                            .flatten()
                            .find_map(|path| {
                                if crate::services::key_is_remote(path) {
                                    return None;
                                }
                                tracks
                                    .iter()
                                    .find(|candidate| {
                                        crate::services::normalize_path(&candidate.path)
                                            == crate::services::normalize_path(path)
                                    })
                                    .and_then(local_catalog_track)
                                    .map(|local| local.path)
                            })
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        None
                    }
                });
            let raw_alternatives = std::iter::once(track.path.as_str())
                .chain(local_by_identity.get(&id).into_iter().flatten().copied())
                .flat_map(|path| store.cached_lyrics(path).unwrap_or_default());
            let alternatives = pack_lyric_alternatives(raw_alternatives);
            let selected = alternatives.first();
            // Collect romanization/translation layers from the best variant, falling back
            // to any other packed variant if the top variant lacks a layer.
            let mut lyrics_tracks =
                selected.map_or_else(Vec::new, |item| catalog_lyrics_tracks(&item.lyrics));
            for extra in alternatives.iter().skip(1) {
                for layer in catalog_lyrics_tracks(&extra.lyrics) {
                    if !lyrics_tracks
                        .iter()
                        .any(|existing| existing.kind == layer.kind)
                    {
                        lyrics_tracks.push(layer);
                    }
                }
            }
            let lyrics_provider = selected
                .map(|item| item.provider.clone())
                .filter(|p| !p.is_empty());
            let lyrics_sync_type = selected.map(|item| match item.sync_type {
                crate::lyrics::LyricsSyncType::RichSync => "RichSync".to_string(),
                crate::lyrics::LyricsSyncType::Word => "Word".to_string(),
                crate::lyrics::LyricsSyncType::Synced => "Synced".to_string(),
                crate::lyrics::LyricsSyncType::Plain => "Plain".to_string(),
            });
            let lyrics_language = selected
                .and_then(|item| item.lyrics.language.clone())
                .filter(|lang| !lang.trim().is_empty());
            let lyrics_line_count = selected
                .map(|item| item.lyrics.lines.len())
                .filter(|n| *n > 0);
            let lyrics_has_romanization = lyrics_tracks
                .iter()
                .any(|t| t.kind == "romanization")
                .then_some(true);
            let lyrics_has_translation = lyrics_tracks
                .iter()
                .any(|t| t.kind == "translation")
                .then_some(true);
            let lyrics_text = selected.map_or_else(String::new, |item| {
                if item.sync_type == crate::lyrics::LyricsSyncType::Plain {
                    item.lyrics
                        .lines
                        .iter()
                        .map(|line| line.text.as_str())
                        .collect::<Vec<_>>()
                        .join("\n")
                } else {
                    let mut source = item.lyrics.clone();
                    for line in &mut source.lines {
                        line.translation.clear();
                        line.translations.clear();
                    }
                    crate::lyrics::serialize_lrc(&source)
                }
            });
            let youtube_music_url = id
                .strip_prefix("yt://")
                .map(|video| format!("https://music.youtube.com/watch?v={video}"))
                .unwrap_or_default();
            let artist_taste_score = store
                .recommendations
                .artist_weights
                .get(&crate::services::normalize_music_text(&artist))
                .copied()
                .unwrap_or_default();
            let item = CatalogImportTrack {
                path: id.clone(),
                source_url: youtube_music_url.clone(),
                youtube_music_url,
                local_source_key,
                recording_type: recording_type(&title).into(),
                clip_video_id: track
                    .clip_video_id
                    .clone()
                    .filter(|id| crate::services::video_id(id)),
                title,
                artist,
                album,
                duration_secs,
                thumbnail_url,
                lyrics_provider,
                lyrics_sync_type,
                lyrics_language,
                lyrics_line_count,
                lyrics_has_romanization,
                lyrics_has_translation,
                lyrics_text: if !for_analysis && lyrics_text.len() <= 120_000 {
                    lyrics_text
                } else {
                    String::new()
                },
                lyrics_tracks: if for_analysis {
                    Vec::new()
                } else {
                    lyrics_tracks
                        .into_iter()
                        .filter(|track| track.text.len() <= 120_000)
                        .collect()
                },
                lyrics_variants: if for_analysis {
                    Vec::new()
                } else {
                    alternatives
                },
                signals: for_analysis.then(|| {
                    let mut signals = listening.get(&id).cloned().unwrap_or_default();
                    signals.liked = signals.liked || liked.contains(&id);
                    signals.track_taste_score = track_taste
                        .get(&id)
                        .copied()
                        .unwrap_or_default()
                        .clamp(-100, 100);
                    if disliked.contains(&id) && signals.track_taste_score > 0 {
                        signals.track_taste_score = -signals.track_taste_score;
                    }
                    signals.artist_taste_score = artist_taste_score;
                    signals
                }),
                model_features: None,
            };
            let mut item = item;
            if let Some(signals) = item.signals.as_ref() {
                let w = store.recommendations.weights.sanitized();
                let plays = signals.play_count.min(12) as f32 / 12.0;
                let completions = signals.completion_count.min(8) as f32 / 8.0;
                let skips = signals.skip_count.min(8) as f32 / 8.0;
                let completion_rate = if signals.play_count > 0 {
                    (signals.completion_count as f32 / signals.play_count as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let skip_rate = if signals.play_count > 0 {
                    (signals.skip_count as f32 / signals.play_count as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let z = w.bias + plays * w.play + completions * w.completion - skips * w.skip
                    + if signals.liked { w.like * 0.25 } else { 0.0 }
                    + (signals.artist_taste_score as f32 / 100.0) * w.artist_affinity;
                let predicted_affinity = 1.0 / (1.0 + (-z.clamp(-20.0, 20.0)).exp());
                item.model_features = Some(CatalogModelFeatures {
                    model_version: store.recommendations.model_version,
                    predicted_affinity,
                    completion_rate,
                    skip_rate,
                });
            }
            let serialized = serde_json::to_vec(&item).ok()?;
            let mut hash = Sha1::new();
            hash.update(b"catalog-membership-v3\0");
            hash.update(serialized);
            let fingerprint = format!("{:x}", hash.finalize());
            (uploaded.get(&id) != Some(&fingerprint)).then_some((id, fingerprint, item))
        })
        .take(100)
        .collect()
}

// Match the deployed Worker's settings allowlist. Local extensions must not
// make otherwise valid playlist sync fail with "Unsupported setting".
pub(super) fn serialize_cloud_settings<S: serde::Serializer>(
    settings: &Settings,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let mut value = serde_json::to_value(settings).map_err(serde::ser::Error::custom)?;
    if let Some(object) = value.as_object_mut() {
        object.retain(|key, _| {
            matches!(
                key.as_str(),
                "language"
                    | "color_mode"
                    | "art_mode"
                    | "video_quality"
                    | "download_badge_style"
                    | "download_badge_position"
                    | "lyrics_provider"
                    | "lyrics_translation_language"
                    | "repeat"
                    | "download_badge_shown"
                    | "lyrics_romanization"
                    | "lyrics_translation"
                    | "lyrics_stage"
                    | "lyrics_reduced_motion"
                    | "lyrics_passive_scroll"
                    | "lyrics_secondary_gap"
                    | "home_layout"
                    | "navigation_blur"
                    | "lyric_scroll_motion"
                    | "page_motion"
                    | "artwork_motion"
                    | "theme_sun"
                    | "lyrics_theme_css"
                    | "shuffle"
                    | "volume"
                    | "color_hue"
                    | "kawarp"
            )
        });
    }
    value.serialize(serializer)
}
pub(super) fn cloud_key(key: &str) -> bool {
    key.strip_prefix("yt://").is_some_and(|id| {
        id.len() == 11
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    }) || key
        .strip_prefix("cloud://")
        .is_some_and(|id| id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
}
pub(super) fn portable_track(track: &Track) -> Track {
    let mut result = track.clone();
    let public_art = reqwest::Url::parse(&result.thumbnail_url)
        .ok()
        .is_some_and(|url| {
            url.scheme() == "https" && url.username().is_empty() && url.password().is_none()
        });
    if !public_art {
        result.thumbnail_url.clear();
    }
    result
}

/// Local retry identity based only on song metadata, never the local path.
#[cfg(any(not(target_arch = "wasm32"), test))]
pub(super) fn local_catalog_track(track: &Track) -> Option<Track> {
    use sha2::{Digest, Sha256};
    if crate::services::key_is_remote(&track.path) {
        return None;
    }
    let title = crate::services::normalize_music_text(&track.title);
    let artist = crate::services::normalize_music_text(&track.artist);
    if title.is_empty()
        || artist.is_empty()
        || title == "unknown title"
        || artist == "unknown artist"
    {
        return None;
    }
    let album = crate::services::normalize_music_text(&track.album);
    let duration = if track.duration_secs.is_finite() {
        track.duration_secs.max(0.).round() as u64
    } else {
        0
    };
    let identity = format!("{title}\n{artist}\n{album}\n{duration}");
    let mut result = portable_track(track);
    result.path = format!("local://{:x}", Sha256::digest(identity.as_bytes()));
    Some(result)
}

/// Resolve a batch of account keys without repeatedly scanning the library.
pub(super) struct CloudIdentities {
    pub(super) tracks: BTreeMap<String, Option<String>>,
    pub(super) downloads: BTreeMap<String, String>,
}

impl CloudIdentities {
    pub(super) fn new(store: &Store) -> Self {
        let mut tracks = BTreeMap::new();
        for track in &store.tracks {
            tracks
                .entry(crate::services::normalize_path(&track.path))
                .or_insert_with(|| {
                    track
                        .video_id
                        .as_deref()
                        .filter(|id| crate::services::video_id(id))
                        .map(|id| format!("yt://{id}"))
                });
        }
        let mut downloads = BTreeMap::new();
        for (remote, path) in &store.downloads {
            if cloud_key(remote) {
                downloads
                    .entry(crate::services::normalize_path(path))
                    .or_insert_with(|| remote.clone());
            }
        }
        Self { tracks, downloads }
    }

    pub(super) fn identity(&self, key: &str) -> Option<String> {
        if cloud_key(key) {
            return Some(key.to_owned());
        }
        if let Some(id) = key
            .strip_prefix("vid:")
            .filter(|id| crate::services::video_id(id))
        {
            return Some(format!("yt://{id}"));
        }
        let local = crate::services::normalize_path(key);
        self.tracks
            .get(&local)
            .and_then(Clone::clone)
            .or_else(|| self.downloads.get(&local).cloned())
    }

    pub(super) fn track(&self, track: &Track) -> Option<Track> {
        let key = track
            .video_id
            .as_deref()
            .filter(|id| crate::services::video_id(id))
            .map(|id| format!("yt://{id}"))
            .or_else(|| self.identity(&track.path))?;
        let mut result = portable_track(track);
        result.path = key;
        Some(result)
    }
}
/// The portable key for anything the account may store: cloud keys pass
/// through, and a local file maps to `yt://<id>` when its tags, remembered
/// track or download link expose a YouTube Music identity.
pub(super) fn cloud_identity(store: &Store, key: &str) -> Option<String> {
    if cloud_key(key) {
        return Some(key.to_string());
    }
    if let Some(id) = key
        .strip_prefix("vid:")
        .filter(|id| crate::services::video_id(id))
    {
        return Some(format!("yt://{id}"));
    }
    let local = crate::services::normalize_path(key);
    if let Some(id) = store
        .tracks
        .iter()
        .find(|track| crate::services::normalize_path(&track.path) == local)
        .and_then(|track| track.video_id.as_deref())
        .filter(|id| crate::services::video_id(id))
    {
        return Some(format!("yt://{id}"));
    }
    store
        .downloads
        .iter()
        .find(|(remote, path)| cloud_key(remote) && crate::services::normalize_path(path) == local)
        .map(|(remote, _)| remote.clone())
}
impl CloudLibrary {
    pub(super) fn capture(store: &Store, auto_upload: bool) -> Self {
        let identities = CloudIdentities::new(store);
        let eligible: HashSet<String> = catalog_sources(store)
            .iter()
            .filter_map(|track| identities.track(track).map(|track| track.path))
            .collect();
        let mut seen = BTreeSet::new();
        let tracks: Vec<Track> = store
            .tracks
            .iter()
            .filter_map(|track| identities.track(track))
            .filter(|track| !track.path.starts_with("yt://") || eligible.contains(&track.path))
            .filter(|track| seen.insert(track.path.clone()))
            .collect();
        // Every library entry that resolves to a YouTube Music identity must be
        // declared here, remote or local. Blueberry intersects this set with the
        // snapshot's `tracks` projection to authorize catalog imports; dropping
        // plain yt:// library rows silently skipped them server-side.
        let catalog_library_keys = store
            .library_tracks()
            .into_iter()
            .chain(
                store
                    .history
                    .iter()
                    .filter(|event| {
                        event.play_count > 0 || event.completion_count > 0 || event.played_at > 0
                    })
                    .map(|event| event.track.clone()),
            )
            .filter_map(|track| identities.track(&track).map(|track| track.path))
            .filter(|key| key.starts_with("yt://"))
            .take(20000)
            .collect();
        Self {
            tracks,
            catalog_library_keys,
            likes: store
                .likes
                .iter()
                .filter_map(|key| identities.identity(key))
                .collect(),
            playlists: store
                .playlists
                .iter()
                .map(|p| Playlist {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    tracks: p
                        .tracks
                        .iter()
                        .filter_map(|key| identities.identity(key))
                        .collect(),
                    ..p.clone()
                })
                .collect(),
            history: {
                let mut merged = BTreeMap::<String, History>::new();
                for h in &store.history {
                    let Some(track) = identities.track(&h.track) else {
                        continue;
                    };
                    let path = track.path.clone();
                    if let Some(existing) = merged.get_mut(&path) {
                        existing.played_at = existing.played_at.max(h.played_at);
                        existing.play_count = existing.play_count.saturating_add(h.play_count);
                        existing.completion_count =
                            existing.completion_count.saturating_add(h.completion_count);
                        existing.skip_count = existing.skip_count.saturating_add(h.skip_count);
                    } else {
                        merged.insert(path, History { track, ..h.clone() });
                    }
                }
                let mut list: Vec<History> = merged.into_values().collect();
                list.sort_by(|a, b| b.played_at.cmp(&a.played_at));
                list.truncate(5000);
                list
            },
            recommendations: RecommendationModel {
                schema_version: store.recommendations.schema_version.max(1),
                updated_at: store.recommendations.updated_at,
                profile_updated_at: store.recommendations.profile_updated_at,
                personalized: store.recommendations.personalized,
                model_version: store.recommendations.model_version,
                model_updated_at: store.recommendations.model_updated_at,
                trained_samples: store.recommendations.trained_samples,
                weights: store.recommendations.weights.sanitized(),
                track_weights: store
                    .recommendations
                    .track_weights
                    .iter()
                    .filter(|(key, _)| key.starts_with("yt://") && cloud_key(key))
                    .take(1000)
                    .map(|(key, value)| (key.clone(), *value))
                    .collect(),
                artist_weights: store
                    .recommendations
                    .artist_weights
                    .iter()
                    .filter(|(key, _)| !key.trim().is_empty() && key.len() <= 120)
                    .take(500)
                    .map(|(key, value)| (key.clone(), *value))
                    .collect(),
                server_track_boosts: BTreeMap::new(),
                server_artist_boosts: BTreeMap::new(),
                disliked_tracks: store
                    .recommendations
                    .disliked_tracks
                    .iter()
                    .filter(|key| key.starts_with("yt://") && cloud_key(key))
                    .take(1000)
                    .cloned()
                    .collect(),
                tracks: store
                    .recommendations
                    .tracks
                    .iter()
                    .filter(|t| t.path.starts_with("yt://") && cloud_key(&t.path))
                    .take(12)
                    .map(portable_track)
                    .collect(),
            },
            settings: store.settings.clone(),
            offsets: store
                .offsets
                .iter()
                .filter_map(|(key, value)| identities.identity(key).map(|key| (key, *value)))
                .collect(),
            lyrics_choices: store
                .lyrics_choices
                .iter()
                .filter_map(|(key, value)| identities.identity(key).map(|key| (key, value.clone())))
                .collect(),
            auto_upload,
            #[cfg(not(target_arch = "wasm32"))]
            yt_owner: crate::music_accounts::current_connection().map(|(owner, _, _)| owner),
            #[cfg(target_arch = "wasm32")]
            yt_owner: None,
            #[cfg(not(target_arch = "wasm32"))]
            yt_label: crate::music_accounts::current_connection().map(|(_, label, _)| label),
            #[cfg(target_arch = "wasm32")]
            yt_label: None,
            #[cfg(not(target_arch = "wasm32"))]
            yt_baselines: crate::music_accounts::current_connection()
                .map(|(_, _, baselines)| baselines)
                .unwrap_or_default(),
            #[cfg(target_arch = "wasm32")]
            yt_baselines: std::collections::BTreeMap::new(),
        }
    }
    pub(super) fn restore(self, store: &mut Store) {
        let CloudLibrary {
            tracks,
            likes,
            playlists,
            history,
            catalog_library_keys: _,
            settings,
            offsets,
            lyrics_choices,
            recommendations,
            auto_upload: _,
            yt_owner,
            yt_label,
            yt_baselines,
        } = self;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(owner) = yt_owner.as_deref() {
            crate::music_accounts::apply_synced_connection(
                owner,
                yt_label.as_deref(),
                &yt_baselines,
            );
        }
        store.recommendations.merge_newer(recommendations);
        store.tracks.retain(|t| !cloud_key(&t.path));
        store
            .tracks
            .extend(tracks.into_iter().filter(|t| cloud_key(&t.path)));
        // A local like and its uploaded `yt://` twin are one song. Keep the
        // portable key so a later capture can still send it from this device.
        let duplicates: HashSet<String> = store
            .likes
            .iter()
            .filter(|key| !cloud_key(key))
            .filter(|key| cloud_identity(store, key).is_some_and(|id| likes.contains(&id)))
            .cloned()
            .collect();
        store
            .likes
            .retain(|key| !cloud_key(key) && !duplicates.contains(key));
        store
            .likes
            .extend(likes.into_iter().filter(|key| cloud_key(key)));
        for remote in playlists {
            let remote_tracks: HashSet<String> = remote.tracks.iter().cloned().collect();
            let Some(index) = store.playlists.iter().position(|p| p.id == remote.id) else {
                store.playlists.push(remote);
                continue;
            };
            let local_only: Vec<String> = store.playlists[index]
                .tracks
                .iter()
                .filter(|key| !cloud_key(key))
                .filter(|key| {
                    !cloud_identity(store, key).is_some_and(|id| remote_tracks.contains(&id))
                })
                .cloned()
                .collect();
            let mut merged = remote;
            for key in local_only {
                if !merged.tracks.contains(&key) {
                    merged.tracks.push(key);
                }
            }
            store.playlists[index] = merged;
        }
        store.history.retain(|h| !cloud_key(&h.track.path));
        let local_history_ids: HashMap<String, String> = store
            .history
            .iter()
            .filter_map(|local| {
                let id = cloud_identity(store, &local.track.path)?;
                Some((crate::services::normalize_path(&local.track.path), id))
            })
            .collect();
        for remote in history {
            let remote_id = cloud_identity(store, &remote.track.path);
            if let Some(existing) = store.history.iter_mut().find(|local| {
                remote_id.as_deref().is_some_and(|id| {
                    local_history_ids
                        .get(&crate::services::normalize_path(&local.track.path))
                        .map(String::as_str)
                        == Some(id)
                }) || crate::services::same_track_identity(&local.track, &remote.track)
            }) {
                existing.played_at = existing.played_at.max(remote.played_at);
                existing.play_count = existing.play_count.max(remote.play_count);
                existing.completion_count = existing.completion_count.max(remote.completion_count);
                existing.skip_count = existing.skip_count.max(remote.skip_count);
                if crate::services::track_video_id(&existing.track).is_none() {
                    existing.track.video_id =
                        crate::services::track_video_id(&remote.track).map(str::to_owned);
                }
                if existing.track.thumbnail_url.is_empty() {
                    existing.track.thumbnail_url = remote.track.thumbnail_url;
                }
                if existing.track.album.trim().is_empty() {
                    existing.track.album = remote.track.album;
                }
                if existing.track.catalog_metadata.is_none() {
                    existing.track.catalog_metadata = remote.track.catalog_metadata;
                }
            } else {
                store.history.push(remote);
            }
        }
        store.deduplicate_history_entries(true);
        let duplicates: HashSet<String> = store
            .offsets
            .keys()
            .filter(|key| !cloud_key(key))
            .filter(|key| cloud_identity(store, key).is_some_and(|id| offsets.contains_key(&id)))
            .cloned()
            .collect();
        store
            .offsets
            .retain(|key, _| !cloud_key(key) && !duplicates.contains(key));
        store.offsets.extend(offsets);
        let duplicates: HashSet<String> = store
            .lyrics_choices
            .keys()
            .filter(|key| !cloud_key(key))
            .filter(|key| {
                cloud_identity(store, key).is_some_and(|id| lyrics_choices.contains_key(&id))
            })
            .cloned()
            .collect();
        store
            .lyrics_choices
            .retain(|key, _| !cloud_key(key) && !duplicates.contains(key));
        store.lyrics_choices.extend(lyrics_choices);
        let local_settings = store.settings.clone();
        store.settings = settings;
        store.settings.home_layout = local_settings.home_layout;
        store.settings.home_rotate = local_settings.home_rotate;
        store.settings.lyrics_theme_css = local_settings.lyrics_theme_css;
        store.settings.lyrics_font_family = local_settings.lyrics_font_family;
        store.settings.theme_entire_player = local_settings.theme_entire_player;
        store.settings.navigation_blur = local_settings.navigation_blur;
        store.settings.lyric_scroll_motion = local_settings.lyric_scroll_motion;
        store.settings.page_motion = local_settings.page_motion;
        store.settings.artwork_motion = local_settings.artwork_motion;
        store.settings.lyrics_secondary_gap = local_settings.lyrics_secondary_gap;
    }
}
#[derive(Clone, Default, Deserialize)]
pub(super) struct FileInfo {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) size: u64,
}
#[derive(Clone)]
pub(super) enum Action {
    PreparePush(Store, bool),
    PrepareInitialSnapshot(Store, bool),
    #[cfg(not(target_arch = "wasm32"))]
    PrepareRestore {
        store: Store,
        cloud: CloudLibrary,
        cloud_revision: u64,
        store_revision: u64,
        last_snapshot: String,
        force: bool,
    },
    Prepare {
        store: Store,
        last_snapshot: String,
        verified: bool,
        check_due: bool,
        #[cfg(not(target_arch = "wasm32"))]
        match_attempts: BTreeMap<String, u64>,
        #[cfg(not(target_arch = "wasm32"))]
        match_busy: bool,
    },
    #[cfg(not(target_arch = "wasm32"))]
    MatchLocal(Track),
    Login {
        email: String,
        password: String,
        name: String,
        register: bool,
    },
    Push(CloudLibrary),
    Pull,
    Account,
    SaveProfile {
        email: String,
        name: String,
        nickname: String,
        bio: String,
        discord: String,
        current_password: String,
    },
    SetHistoryPrivacy(bool),
    ChangePassword {
        current_password: String,
        new_password: String,
    },
    #[cfg(not(target_arch = "wasm32"))]
    UploadAvatar(String),
    #[cfg(target_arch = "wasm32")]
    UploadAvatar(Vec<u8>),
    DeleteAvatar,
    Files,
    Device,
    Poll(String),
    Logout,
    Upload(String),
    Auto(Vec<String>),
    CatalogImport(Vec<(String, String, CatalogImportTrack)>),
    AnalysisBatch(Vec<(String, String, CatalogImportTrack)>),
    HistoryBatch(Vec<(String, String, HistoryBatchEntry)>),
    FetchMiniModel,
    Check,
    Download(FileInfo),
}
pub(super) enum Output {
    PreparedPush(CloudLibrary),
    PreparedInitialSnapshot(String, bool),
    #[cfg(not(target_arch = "wasm32"))]
    PreparedRestore {
        store_revision: u64,
        cloud_revision: u64,
        prior_revision: Option<u64>,
        auto_sync: bool,
        prior_auto_upload: bool,
        auto_upload: bool,
        restored: Option<(Store, String)>,
    },
    Prepared(Option<Box<Action>>, bool, bool, Option<u64>),
    Unchanged,
    Session(Session),
    Pushed(u64, String),
    CatalogQueued(Vec<(String, String)>, usize, Option<String>),
    AnalysisQueued(Vec<(String, String)>, usize, Option<u32>, Option<String>),
    HistoryQueued(Vec<(String, String)>, usize, Option<String>),
    MiniModel(Value),
    #[cfg(not(target_arch = "wasm32"))]
    LocalMatched(Track, Option<Track>, u64),
    Pulled(u64, CloudLibrary, bool),
    Account(Value, Option<image::RgbaImage>),
    Privacy(bool),
    Profile(Value),
    Avatar(Value, Option<image::RgbaImage>),
    Password,
    Files(Vec<FileInfo>),
    Device(Value),
    Pending(u64),
    Logout,
    Uploaded(FileInfo, String, String),
    Downloaded(FileInfo, String),
}
