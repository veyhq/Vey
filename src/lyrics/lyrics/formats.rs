use super::*;
pub(super) fn parse_lrc_time(value: &str) -> Option<u64> {
    // Accept `mm:ss(.frac)` and `hh:mm:ss(.frac)`. The previous split on the
    // first ':' made the hour form fail: for `1:02:03.5` the fraction became
    // `"03."`, which never parsed, silently dropping long-form cues.
    let value = value.trim();
    let mut fields = value.split(':');
    let first = fields.next()?.trim();
    let (hours, minutes, seconds_field) = match (fields.next(), fields.next()) {
        (Some(second), None) => (0u64, first, second.trim()),
        (Some(second), Some(third)) => {
            if fields.next().is_some() {
                return None;
            }
            (first.parse::<u64>().ok()?, second.trim(), third.trim())
        }
        _ => return None,
    };
    let minutes = minutes.parse::<u64>().ok()?;
    if minutes >= 60 && hours > 0 {
        return None;
    }
    let (seconds, fraction) = seconds_field
        .split_once(['.', ','])
        .unwrap_or((seconds_field, ""));
    if seconds.is_empty()
        || !seconds.bytes().all(|b| b.is_ascii_digit())
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let seconds = seconds.parse::<u64>().ok()?;
    if seconds >= 60 {
        return None;
    }
    // Round (do not truncate) sub-millisecond digits: `.9999` is 1000 ms,
    // and the carry falls out of the saturating sum below.
    let mut millis: u64 = 0;
    let mut fraction_digits = fraction.bytes();
    for scale in [100u64, 10, 1] {
        if let Some(digit) = fraction_digits.next() {
            millis += u64::from(digit - b'0') * scale;
        }
    }
    if fraction_digits.next().is_some_and(|d| d >= b'5') {
        millis += 1;
    }
    Some(
        hours
            .saturating_mul(3_600_000)
            .saturating_add(minutes.saturating_mul(60_000))
            .saturating_add(seconds.saturating_mul(1_000))
            .saturating_add(millis),
    )
}

pub(super) fn parse_media_time(value: &str) -> Option<u64> {
    let value = value.trim();
    if let Some(ms) = value.strip_suffix("ms") {
        return ms
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .map(|n| n.max(0.0).round() as u64);
    }
    if let Some(seconds) = value.strip_suffix('s') {
        return seconds
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .map(|n| (n.max(0.0) * 1_000.0).round() as u64);
    }
    let fields = value.split(':').collect::<Vec<_>>();
    match fields.as_slice() {
        [hours, minutes, seconds] => {
            let h = hours.parse::<u64>().ok()?;
            let m = minutes.parse::<u64>().ok()?;
            let s = seconds.parse::<f64>().ok()?;
            if m >= 60 || !s.is_finite() || !(0.0..60.0).contains(&s) {
                return None;
            }
            Some(
                h.saturating_mul(3_600_000)
                    .saturating_add(m.saturating_mul(60_000))
                    .saturating_add((s * 1_000.0).round().max(0.0) as u64),
            )
        }
        _ => parse_lrc_time(value),
    }
}

pub(super) fn adjust_time(time: u64, offset: i64) -> u64 {
    if offset < 0 {
        time.saturating_sub(offset.unsigned_abs())
    } else {
        time.saturating_add(offset as u64)
    }
}

pub(super) fn parse_time_tag(
    line: &str,
    open: char,
    close: char,
    from: usize,
) -> Option<(u64, usize)> {
    let relative_open = line[from..].find(open)?;
    let start = from + relative_open;
    let relative_close = line[start + open.len_utf8()..].find(close)?;
    let end = start + open.len_utf8() + relative_close;
    let time = parse_lrc_time(&line[start + open.len_utf8()..end])?;
    Some((time, end + close.len_utf8()))
}

pub(super) fn split_background(raw: &str) -> (&str, Option<&str>) {
    let Some((lead, suffix)) = raw.rsplit_once("[bg:") else {
        return (raw, None);
    };
    let Some(end) = suffix.rfind(']') else {
        return (raw, None);
    };
    (lead.trim_end(), Some(suffix[..end].trim()))
}

pub(super) fn parse_word_parts(
    raw: &str,
    line_start_ms: u64,
    is_background: bool,
) -> (String, Vec<LyricPart>) {
    let mut parts = Vec::new();
    let mut plain = String::new();
    let mut cursor = 0;
    let mut active_start = line_start_ms;
    let mut active_start_explicit = false;
    let mut segment_start = 0;

    while let Some((start_ms, after_tag)) = parse_time_tag(raw, '<', '>', cursor) {
        let tag_start = raw[cursor..after_tag]
            .find('<')
            .map(|n| cursor + n)
            .unwrap_or(cursor);
        let text = raw[segment_start..tag_start].to_string();
        if !text.is_empty() && !(parts.is_empty() && text.trim().is_empty()) {
            plain.push_str(&text);
            parts.push(LyricPart {
                start_ms: active_start,
                start_time_explicit: active_start_explicit,
                duration_ms: start_ms.saturating_sub(active_start),
                text,
                is_background,
                ..Default::default()
            });
        }
        active_start = start_ms;
        active_start_explicit = true;
        cursor = after_tag;
        segment_start = after_tag;
    }

    let remainder = &raw[segment_start..];
    if !remainder.is_empty() {
        plain.push_str(remainder);
        parts.push(LyricPart {
            start_ms: active_start,
            start_time_explicit: active_start_explicit,
            duration_ms: 0,
            text: remainder.to_string(),
            is_background,
            ..Default::default()
        });
    }
    let _ = cursor;

    if parts.is_empty() && !raw.is_empty() {
        parts.push(LyricPart {
            start_ms: line_start_ms,
            duration_ms: 0,
            text: raw.to_string(),
            is_background,
            ..Default::default()
        });
        plain.push_str(raw);
    }
    (plain.trim().to_string(), parts)
}

/// Parse LRC, enhanced LRC (`<mm:ss.xx>` word markers), and Vey's
/// trailing `[bg:...]` background-vocal group.
pub fn parse_lrc(input: &str) -> ParsedLyrics {
    let mut result = ParsedLyrics {
        title: None,
        artist: None,
        album: None,
        offset_ms: 0,
        lines: Vec::new(),
        ..Default::default()
    };

    for raw_line in input.trim_start_matches('\u{feff}').lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            if let Some(end) = line.find(']') {
                let tag = &line[1..end];
                let value = line[end + 1..].trim();
                let (name, meta_value) = tag.split_once(':').unwrap_or((tag, value));
                match name.to_ascii_lowercase().as_str() {
                    "ti" => {
                        result.title = Some(meta_value.to_string());
                        continue;
                    }
                    "ar" => {
                        result.artist = Some(meta_value.to_string());
                        continue;
                    }
                    "al" => {
                        result.album = Some(meta_value.to_string());
                        continue;
                    }
                    "au" | "lr" => {
                        result
                            .songwriters
                            .extend(crate::vey_lrc_core::credits::split_names(meta_value));
                        continue;
                    }
                    "by" | "length" | "re" | "tool" | "ve" => {
                        continue;
                    }
                    "offset" => {
                        result.offset_ms = if meta_value.contains('.') {
                            meta_value
                                .parse::<f64>()
                                .map(|value| (value * 1_000.0).round() as i64)
                                .unwrap_or(0)
                        } else {
                            meta_value.parse().unwrap_or(0)
                        };
                        continue;
                    }
                    _ => {}
                }
            }
        }

        let mut positions = Vec::new();
        let mut cursor = 0;
        while line[cursor..].starts_with('[') {
            let Some((time, after)) = parse_time_tag(line, '[', ']', cursor) else {
                break;
            };
            positions.push(time);
            cursor = after;
        }
        if positions.is_empty() {
            continue;
        }
        let payload = line[cursor..].trim();
        let (lead_raw, bg_raw) = split_background(payload);
        // Most lines contain colons only inside timestamps. Avoid allocating a
        // stripped copy and running the regex for every sung line.
        if lead_raw
            .split('>')
            .any(|chunk| chunk.split('<').next().unwrap_or("").contains([':', '：']))
        {
            let clean_credit = LRC_WORD.replace_all(lead_raw, "");
            if let Some(names) = crate::vey_lrc_core::credits::credit_line(&clean_credit) {
                result.songwriters.extend(names);
                continue;
            }
        }
        let original_start = positions[0];
        positions.sort_unstable();
        positions.dedup();
        for start_ms in positions {
            let (agent, lead_raw) = lead_raw
                .split_once(':')
                .filter(|(v, _)| {
                    v.trim() == "bg"
                        || v.trim()
                            .strip_prefix('v')
                            .is_some_and(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()))
                })
                .map(|(v, t)| (v.trim().to_string(), t.trim_start()))
                .unwrap_or((String::new(), lead_raw));
            let (text, mut parts) = parse_word_parts(lead_raw, start_ms, agent == "bg");
            // Repeated line timestamps repeat the word timing relative to the first line.
            let delta = start_ms.saturating_sub(original_start);
            for part in &mut parts {
                if lead_raw.contains('<') {
                    part.start_ms = part.start_ms.saturating_add(delta);
                }
            }
            if let Some(bg_raw) = bg_raw {
                let (_, mut bg_parts) = parse_word_parts(bg_raw, start_ms, true);
                if bg_raw.contains('<') {
                    for part in &mut bg_parts {
                        part.start_ms = part.start_ms.saturating_add(delta);
                    }
                }
                parts.append(&mut bg_parts);
            }
            result.lines.push(LyricLine {
                translation: String::new(),
                agent,
                start_ms,
                duration_ms: [Some(lead_raw), bg_raw]
                    .into_iter()
                    .flatten()
                    .filter_map(|raw| {
                        raw.rfind('<')
                            .and_then(|i| parse_time_tag(raw, '<', '>', i))
                            .filter(|(_, after)| raw[*after..].trim().is_empty())
                            .map(|(end, _)| end)
                    })
                    .max()
                    .map(|end| end.saturating_add(delta).saturating_sub(start_ms))
                    .unwrap_or(0),
                text,
                parts,
                ..Default::default()
            });
        }
    }

    let offset_ms = result.offset_ms.saturating_neg();
    for line in &mut result.lines {
        line.start_ms = adjust_time(line.start_ms, offset_ms);
        for part in &mut line.parts {
            part.start_ms = adjust_time(part.start_ms, offset_ms);
        }
    }
    result.lines.sort_by_key(|line| line.start_ms);
    let mut merged: Vec<LyricLine> = Vec::new();
    for line in std::mem::take(&mut result.lines) {
        if let Some(previous) = merged
            .last_mut()
            .filter(|p| p.start_ms == line.start_ms && p.agent.is_empty() && line.agent.is_empty())
        {
            if previous.text != line.text {
                if !previous.translation.is_empty() {
                    previous.translation.push('\n');
                }
                previous.translation.push_str(&line.text);
            }
        } else {
            merged.push(line);
        }
    }
    result.lines = merged;
    result.songwriters = crate::vey_lrc_core::credits::unique_names(result.songwriters);
    for index in 0..result.lines.len() {
        if let Some(next) = result
            .lines
            .get(index + 1)
            .filter(|_| result.lines[index].duration_ms == 0)
        {
            result.lines[index].duration_ms =
                next.start_ms.saturating_sub(result.lines[index].start_ms);
        }
    }
    result
}

/// Parse QQ QRC timing (`[start,duration]word(absolute-time,duration,...)word`).
pub fn parse_qrc(input: &str) -> ParsedLyrics {
    let mut result = ParsedLyrics {
        title: None,
        artist: None,
        album: None,
        offset_ms: 0,
        lines: Vec::new(),
        ..Default::default()
    };
    let timing_pattern = &*QRC_WORD;
    let mut singers = std::collections::BTreeMap::<String, String>::new();
    let mut current_singer = String::new();
    for source in input.trim_start_matches('\u{feff}').lines() {
        let line = source.trim();
        if let Some(value) = line.strip_prefix("[ti:").and_then(|s| s.strip_suffix(']')) {
            result.title = Some(value.to_string());
            continue;
        }
        if let Some(value) = line.strip_prefix("[ar:").and_then(|s| s.strip_suffix(']')) {
            result.artist = Some(value.to_string());
            continue;
        }
        if let Some(value) = line.strip_prefix("[al:").and_then(|s| s.strip_suffix(']')) {
            result.album = Some(value.to_string());
            continue;
        }
        if !line.starts_with('[') {
            continue;
        }
        let Some(header_end) = line.find(']') else {
            continue;
        };
        let Some((start, duration)) = line[1..header_end].split_once(',') else {
            continue;
        };
        let Ok(start_ms) = start.parse::<u64>() else {
            continue;
        };
        let Ok(duration_ms) = duration.parse::<u64>() else {
            continue;
        };
        let body = &line[header_end + 1..];
        let mut parts = Vec::new();
        let mut text = String::new();
        let mut cursor = 0;
        for captures in timing_pattern.captures_iter(body) {
            let marker = captures.get(0).unwrap();
            let word = &body[cursor..marker.start()];
            text.push_str(word);
            if !word.is_empty() {
                parts.push(LyricPart {
                    // QQ and the original Braccato parser use absolute song times.
                    start_ms: captures[1].parse().unwrap_or(start_ms),
                    start_time_explicit: true,
                    duration_ms: captures[2].parse().unwrap_or(0),
                    text: word.to_string(),
                    is_background: false,
                    ..Default::default()
                });
            }
            cursor = marker.end();
        }
        let remainder = &body[cursor..];
        if !remainder.is_empty() {
            text.push_str(remainder);
            if let Some(last) = parts.last_mut() {
                last.text.push_str(remainder);
            } else {
                parts.push(LyricPart {
                    start_ms,
                    duration_ms: 0,
                    text: remainder.to_string(),
                    is_background: false,
                    ..Default::default()
                });
            }
        }
        if let Some(names) = crate::vey_lrc_core::credits::credit_line(&text) {
            result.songwriters.extend(names);
            continue;
        }
        let mut line_start = start_ms;
        let mut line_duration = duration_ms;
        if let Some((name, _)) = text
            .split_once([':', '：'])
            .filter(|(name, _)| name.chars().count() <= 20)
        {
            let bytes = name.len() + text[name.len()..].chars().next().unwrap().len_utf8();
            let name = name.trim().to_string();
            let next = singers.len() + 1;
            current_singer = singers
                .entry(name.clone())
                .or_insert_with(|| {
                    if matches!(name.to_uppercase().as_str(), "合" | "合唱" | "ALL") {
                        "v1000".into()
                    } else {
                        format!("v{next}")
                    }
                })
                .clone();
            text = text[bytes..].trim_start().into();
            let mut remaining = bytes;
            for part in &mut parts {
                if remaining == 0 {
                    break;
                }
                let take = remaining.min(part.text.len());
                part.text.drain(..take);
                remaining -= take;
            }
            parts.retain(|p| !p.text.is_empty());
            if let (Some(first), Some(last)) = (parts.first(), parts.last()) {
                line_start = first.start_ms;
                line_duration = last
                    .start_ms
                    .saturating_add(last.duration_ms)
                    .saturating_sub(line_start);
            }
        }
        if !text.trim().is_empty() {
            result.lines.push(LyricLine {
                translation: String::new(),
                agent: current_singer.clone(),
                start_ms: line_start,
                duration_ms: line_duration,
                text: text.trim().to_string(),
                parts,
                ..Default::default()
            });
        }
    }
    result.songwriters = crate::vey_lrc_core::credits::unique_names(result.songwriters);
    result.lines.sort_by_key(|line| line.start_ms);
    result
}

/// Parse timed-text markup with line and word spans into the shared lyric
/// model. Unknown styling is intentionally ignored by the native renderer.
pub fn parse_ttml(input: &str) -> ParsedLyrics {
    crate::vey_lrc_core::ttml::parse(input)
}

/// SubRip cues keep their explicit end times, including multiline text.
pub fn parse_srt(input: &str) -> ParsedLyrics {
    let mut result = parse_plain("");
    let normalized = input.replace("\r\n", "\n");
    let mut cue: Option<LyricLine> = None;
    for source in normalized
        .trim_start_matches('\u{feff}')
        .lines()
        .chain(std::iter::once(""))
    {
        let line = source.trim();
        if line.is_empty() {
            if let Some(mut c) = cue.take() {
                if !c.text.is_empty() {
                    c.parts.push(LyricPart {
                        start_ms: c.start_ms,
                        duration_ms: c.duration_ms,
                        text: c.text.clone(),
                        is_background: false,
                        ..Default::default()
                    });
                    result.lines.push(c);
                }
            }
        } else if let Some((start, end)) = line.split_once("-->") {
            let start = parse_media_time(&start.trim().replace(',', "."));
            let end = end
                .split_whitespace()
                .next()
                .and_then(|v| parse_media_time(&v.replace(',', ".")));
            cue = start
                .zip(end)
                .filter(|(s, e)| e > s)
                .map(|(s, e)| LyricLine {
                    start_ms: s,
                    duration_ms: e - s,
                    text: String::new(),
                    parts: vec![],
                    translation: String::new(),
                    ..Default::default()
                });
        } else if let Some(c) = &mut cue {
            if !c.text.is_empty() {
                c.text.push('\n');
            }
            // Preserve literal text; Slint escapes it at rendering time.
            let literal = SUBTITLE_TAG.replace_all(line, "");
            c.text
                .push_str(&html_escape::decode_html_entities(&literal));
        }
    }
    result.lines.sort_by_key(|l| l.start_ms);
    result
}
