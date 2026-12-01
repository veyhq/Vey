use super::*;
/// One detection and classification path for providers, paste, and migration.
/// Mirrors the original app's Braccato pipeline without a JavaScript runtime.
pub fn parse_payload(raw: &str) -> Option<(ParsedLyrics, &'static str, LyricsSyncType)> {
    parse_payload_depth(raw, 0)
}
/// Recover a complete TTML document from chat prose, stray fence/language
/// markers, or an HTML-escaped transport. Never decode entities inside XML
/// which already has real tags, or search through a JSON/SSE envelope.
pub(crate) fn recover_ttml(raw: &str) -> Option<String> {
    if raw.starts_with(['{', '[', '"'])
        || raw
            .lines()
            .any(|line| line.starts_with("data:") || line.starts_with("event:"))
    {
        return None;
    }
    let mut source = std::borrow::Cow::Borrowed(raw);
    for _ in 0..3 {
        if let Some(root) = TTML_START.find(&source) {
            let name = source[root.start() + 1..]
                .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .next()?;
            let closing = format!("</{name}");
            let end = source.rfind(&closing)? + closing.len();
            let tail = &source[end..];
            let bracket = tail.find('>')?;
            if !tail[..bracket].trim().is_empty() {
                return None;
            }
            let document = &source[root.start()..end + bracket + 1];
            return (document != raw).then(|| document.to_string());
        }
        let decoded = html_escape::decode_html_entities(&source);
        if decoded == source {
            break;
        }
        source = std::borrow::Cow::Owned(decoded.into_owned());
    }
    None
}
pub(crate) fn code_fence_body(raw: &str) -> Option<&str> {
    let marker = raw.chars().next()?;
    let (opening, rest) = raw.split_once('\n')?;
    let width = opening.chars().take_while(|&c| c == marker).count();
    if opening[width..].contains(marker) {
        return None;
    }
    let (body, closing) = rest.rsplit_once('\n')?;
    let closing = closing.trim();
    if closing.len() < width || !closing.chars().all(|c| c == marker) {
        return None;
    }
    Some(body)
}
pub(super) fn parse_payload_depth(
    raw: &str,
    depth: usize,
) -> Option<(ParsedLyrics, &'static str, LyricsSyncType)> {
    if depth > 8 {
        return None;
    }
    let raw = raw.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if raw.is_empty() {
        return None;
    }
    // Chat/provider responses often fence the document, including JSON which
    // can itself contain fenced lyrics. Unwrap before format detection and use
    // the same depth limit as JSON envelopes. Unwrap clean fences first so
    // escaped XML inside a JSON string is not mistaken for raw XML.
    if raw.starts_with("```") || raw.starts_with("~~~") {
        if let Some(body) = code_fence_body(raw) {
            return parse_payload_depth(body, depth + 1);
        }
        return recover_ttml(raw).and_then(|document| parse_payload_depth(&document, depth + 1));
    }
    if let Some(document) = recover_ttml(raw) {
        return parse_payload_depth(&document, depth + 1);
    }
    if raw.starts_with('"') {
        let inner = serde_json::from_str::<String>(raw).ok()?;
        return parse_payload_depth(&inner, depth + 1);
    }
    if raw.starts_with('{') {
        let value: serde_json::Value = serde_json::from_str(raw).ok()?;
        for field in [
            "ttml",
            "xml",
            "wordByWord",
            "syncedLyrics",
            "lrc",
            "qrc",
            "srt",
            "vtt",
            "lyrics",
            "synced",
            "plain",
            "plainLyrics",
            "data",
            "result",
            "raw",
            "content",
            "payload",
            "lines",
            "items",
            "text",
            "lyric",
            "subtitles",
            "captions",
            "transcript",
            "results",
            "response",
            "lyricText",
            "lyricContent",
        ] {
            if let Some(inner) = value.get(field) {
                let encoded;
                let inner = if let Some(text) = inner.as_str() {
                    text
                } else if inner.is_object() || inner.is_array() {
                    encoded = inner.to_string();
                    encoded.as_str()
                } else {
                    continue;
                };
                if let Some(mut result) = parse_payload_depth(inner, depth + 1) {
                    if let Some(language) = value.get("language").and_then(|v| v.as_str()) {
                        result.0.language = Some(language.into());
                    }
                    if let Some(writers) = value.get("songwriters").and_then(|v| v.as_array()) {
                        result.0.songwriters = writers
                            .iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect();
                    }
                    return Some(result);
                }
            }
        }
        return None;
    }
    if raw.starts_with('[') {
        if let Ok(lines) = serde_json::from_str::<Vec<String>>(raw) {
            let joined = lines.join("\n");
            return parse_payload_depth(&joined, depth + 1);
        }
    }
    if raw
        .strip_prefix('[')
        .is_some_and(|s| s.trim_start().starts_with('{'))
    {
        let source: serde_json::Value = serde_json::from_str(raw).ok()?;
        let lyrics: Vec<crate::braccato::types::Lyric> =
            serde_json::from_value(source.clone()).ok()?;
        let source_lines = source.as_array()?;
        let has_start = |value: &serde_json::Value| {
            value.get("startTimeMs").is_some() || value.get("start_time_ms").is_some()
        };
        let has_explicit_timing = source_lines.iter().any(|line| {
            has_start(line)
                || line
                    .get("parts")
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|parts| parts.iter().any(has_start))
        });
        let mut parsed = ParsedLyrics::default();
        for (line_index, line) in lyrics.into_iter().enumerate() {
            if line.words.is_empty() && !line.is_instrumental {
                continue;
            }
            let source_line = &source_lines[line_index];
            let convert = |p: crate::braccato::types::LyricPart| LyricPart {
                start_time_explicit: false,
                start_ms: p.start_time_ms.max(0) as u64,
                duration_ms: p.duration_ms.max(0) as u64,
                text: p.words,
                is_background: p.is_background,
                explicit: p.explicit,
            };
            let mut translations = line
                .translations
                .unwrap_or_default()
                .into_iter()
                .collect::<std::collections::BTreeMap<_, _>>();
            let legacy = line.translation;
            if let Some(t) = &legacy {
                translations.entry(t.lang.clone()).or_insert(t.text.clone());
            }
            let translation = legacy
                .map(|t| t.text)
                .or_else(|| translations.values().next().cloned())
                .unwrap_or_default();
            parsed.lines.push(LyricLine {
                start_ms: line.start_time_ms.max(0) as u64,
                duration_ms: line.duration_ms.max(0) as u64,
                text: line.words,
                parts: line
                    .parts
                    .unwrap_or_default()
                    .into_iter()
                    .enumerate()
                    .map(|(part_index, part)| {
                        let start_time_explicit = source_line
                            .get("parts")
                            .and_then(serde_json::Value::as_array)
                            .and_then(|parts| parts.get(part_index))
                            .is_some_and(has_start);
                        let mut converted = convert(part);
                        converted.start_time_explicit = start_time_explicit;
                        converted
                    })
                    .collect(),
                key: line.key.unwrap_or_default(),
                agent: line.agent.unwrap_or_default(),
                translation,
                translations,
                romanization: line.romanization.unwrap_or_default(),
                timed_romanization: line
                    .timed_romanization
                    .unwrap_or_default()
                    .into_iter()
                    .enumerate()
                    .map(|(index, part)| {
                        let mut converted = convert(part);
                        converted.start_time_explicit = source_line
                            .get("timedRomanization")
                            .and_then(serde_json::Value::as_array)
                            .and_then(|parts| parts.get(index))
                            .is_some_and(has_start);
                        converted
                    })
                    .collect(),
            });
        }
        parsed.lines.sort_by_key(|l| l.start_ms);
        if parsed.lines.is_empty() {
            return None;
        }
        let sync = if has_part_level_timing(&parsed) {
            LyricsSyncType::RichSync
        } else if has_any_timing(&parsed) || has_explicit_timing {
            LyricsSyncType::Synced
        } else {
            LyricsSyncType::Plain
        };
        return Some((parsed, "json", sync));
    }
    let qrc = &*QRC_LINE;
    let lrc = &*LRC_LINE;
    let (lyrics, format) = if raw.starts_with('<') && QRC_CONTENT.is_match(raw) {
        let capture = QRC_CONTENT.captures(raw)?;
        let inner = capture.get(1).or_else(|| capture.get(2))?.as_str();
        let inner = html_escape::decode_html_entities(inner);
        (parse_qrc(&inner), "qrc")
    } else if raw.starts_with('<') {
        // Invalid/unknown markup must not become literal XML in the lyric view.
        let xml = crate::braccato::ttml::prepare_xml(raw);
        let doc = roxmltree::Document::parse(&xml).ok()?;
        if doc.root_element().tag_name().name() != "tt" {
            return None;
        }
        (parse_ttml(raw), "ttml")
    } else if raw.starts_with("WEBVTT") {
        (parse_srt(raw), "vtt")
    } else if SRT_CUE.is_match(raw) {
        (parse_srt(raw), "srt")
    } else if qrc.is_match(raw) {
        (parse_qrc(raw), "qrc")
    } else if lrc.is_match(raw) {
        (parse_lrc(raw), "lrc")
    } else {
        (parse_plain(raw), "txt")
    };
    if lyrics.lines.is_empty() {
        return None;
    }
    let words = has_part_level_timing(&lyrics);
    let syllables = has_syllable_level_timing(&lyrics);
    let has_line_timing = has_any_timing(&lyrics)
        || match format {
            "lrc" => LRC_LINE.is_match(raw),
            "qrc" => QRC_LINE.is_match(raw),
            "ttml" => TTML_TIMING.is_match(raw),
            "srt" | "vtt" => SRT_CUE.is_match(raw),
            _ => false,
        };
    let sync = if format == "txt" || !has_line_timing {
        LyricsSyncType::Plain
    } else if syllables || words && matches!(format, "ttml" | "qrc" | "json") {
        LyricsSyncType::RichSync
    } else if words {
        LyricsSyncType::Word
    } else {
        LyricsSyncType::Synced
    };
    Some((lyrics, format, sync))
}

pub fn parse_plain(input: &str) -> ParsedLyrics {
    let lines = input
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|text| LyricLine {
            translation: String::new(),
            start_ms: 0,
            duration_ms: 0,
            parts: vec![LyricPart {
                start_ms: 0,
                duration_ms: 0,
                text: text.to_string(),
                is_background: false,
                ..Default::default()
            }],
            text: text.to_string(),
            ..Default::default()
        })
        .collect();
    ParsedLyrics {
        title: None,
        artist: None,
        album: None,
        offset_ms: 0,
        lines,
        ..Default::default()
    }
}

/// Fill open-ended line cues without creating part-level timing.
pub fn complete_line_timing(lyrics: &mut ParsedLyrics, duration_ms: u64) {
    for index in 0..lyrics.lines.len() {
        let next = lyrics
            .lines
            .get(index + 1)
            .map(|l| l.start_ms)
            .unwrap_or_else(|| adjust_time(duration_ms, -lyrics.offset_ms));
        let line = &mut lyrics.lines[index];
        if line.duration_ms == 0 {
            line.duration_ms = next.saturating_sub(line.start_ms);
        }
    }
}

/// Kept as the shared timing completion entry point; only line ends are inferred.
pub fn complete_timing(lyrics: &mut ParsedLyrics, duration_ms: u64) {
    complete_line_timing(lyrics, duration_ms);
}

/// Export the current model without dropping word timing, translations or backing vocals.
pub fn serialize_lrc(lyrics: &ParsedLyrics) -> String {
    fn time(ms: u64) -> String {
        format!(
            "{:02}:{:02}.{:03}",
            ms / 60_000,
            ms / 1_000 % 60,
            ms % 1_000
        )
    }
    fn words(parts: &[&LyricPart]) -> String {
        parts
            .iter()
            .map(|p| format!("<{}>{}", time(p.start_ms), p.text))
            .collect()
    }
    let mut lines = Vec::new();
    if let Some(title) = &lyrics.title {
        lines.push(format!("[ti:{title}]"));
    }
    if let Some(artist) = &lyrics.artist {
        lines.push(format!("[ar:{artist}]"));
    }
    for line in &lyrics.lines {
        let lead = line
            .parts
            .iter()
            .filter(|p| !p.is_background)
            .collect::<Vec<_>>();
        let bg = line
            .parts
            .iter()
            .filter(|p| p.is_background)
            .collect::<Vec<_>>();
        let text = if lead.len() > 1 {
            words(&lead)
        } else {
            line.text.clone()
        };
        let suffix = if bg.is_empty() {
            String::new()
        } else {
            format!(" [bg:{}]", words(&bg))
        };
        lines.push(format!("[{}]{text}{suffix}", time(line.start_ms)));
        if !line.translation.is_empty() {
            lines.push(format!("[{}]{}", time(line.start_ms), line.translation));
        }
    }
    lines.join("\n")
}

pub(super) fn add_alternative(
    alternatives: &mut Vec<LyricsAlternative>,
    provider: &str,
    _field: &str,
    raw: &str,
) {
    if let Some((lyrics, format, sync_type)) = parse_payload(raw) {
        alternatives.push(LyricsAlternative {
            provider: provider.to_ascii_lowercase(),
            sync_type,
            format: format.into(),
            lyrics,
        });
    }
}

/// Parse provider `data:` records from the Better Lyrics SSE response. Every
/// usable provider result becomes a typed alternative for the Slint UI.
pub fn parse_provider_sse(input: &str) -> Vec<LyricsAlternative> {
    let mut alternatives = Vec::new();
    let mut records = Vec::new();
    let mut multiline = String::new();
    for line in input.lines().map(str::trim) {
        if let Some(data) = line.strip_prefix("data:") {
            let data = data.trim();
            if serde_json::from_str::<serde_json::Value>(data).is_ok() {
                records.push(data.to_string());
            } else {
                if !multiline.is_empty() {
                    multiline.push('\n');
                }
                multiline.push_str(data);
            }
        } else if line.is_empty() && !multiline.is_empty() {
            records.push(std::mem::take(&mut multiline));
        }
    }
    if !multiline.is_empty() {
        records.push(multiline);
    }
    for record in records {
        let Ok(event) = serde_json::from_str::<serde_json::Value>(&record) else {
            continue;
        };
        let provider = event
            .get("provider")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");
        let Some(results) = event.get("results").and_then(|v| v.as_object()) else {
            continue;
        };
        let start = alternatives.len();
        for field in [
            "ttml",
            "xml",
            "wordByWord",
            "syncedLyrics",
            "lrc",
            "qrc",
            "srt",
            "vtt",
            "lyrics",
            "synced",
            "plain",
            "plainLyrics",
        ] {
            let Some(value) = results.get(field) else {
                continue;
            };
            // Providers may send a lyric document directly, or wrap it in a
            // Braccato JSON model. Preserve objects and arrays so the shared
            // payload parser can handle both shapes instead of silently
            // dropping non-string results.
            let encoded;
            let raw = if let Some(raw) = value.as_str() {
                raw
            } else if value.is_object() || value.is_array() {
                encoded = value.to_string();
                encoded.as_str()
            } else {
                continue;
            };
            add_alternative(&mut alternatives, provider, field, raw);
        }
        let translation = results
            .get("translation")
            .or_else(|| results.get("translated"))
            .and_then(|value| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| (value.is_object() || value.is_array()).then(|| value.to_string()))
            });
        if let Some(raw) = translation {
            let mut translated = parse_payload(&raw);
            // Some providers wrap each language in its own key, for example
            // `{ "uk": "[00:01.00]...", "en": "[...]" }`.
            if translated.is_none() {
                if let Ok(languages) = serde_json::from_str::<serde_json::Value>(&raw) {
                    translated = languages.as_object().and_then(|values| {
                        values
                            .values()
                            .filter_map(serde_json::Value::as_str)
                            .find_map(parse_payload)
                    });
                }
            }
            if let Some((translated, _, translated_sync)) = translated {
                for alt in &mut alternatives[start..] {
                    let same_line_count = translated.lines.len() == alt.lyrics.lines.len();
                    for (index, line) in alt.lyrics.lines.iter_mut().enumerate() {
                        let translation_line = if translated_sync == LyricsSyncType::Plain {
                            same_line_count
                                .then(|| translated.lines.get(index))
                                .flatten()
                        } else {
                            translated
                                .lines
                                .iter()
                                .find(|l| l.start_ms == line.start_ms)
                        };
                        if let Some(translation_line) = translation_line {
                            line.translation = translation_line.text.clone();
                        }
                    }
                }
            }
        }
    }
    alternatives
}
