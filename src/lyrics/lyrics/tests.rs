use super::*;

#[test]
fn parses_lrc_metadata_multiple_timestamps_and_offsets() {
    let parsed = parse_lrc("[ti:Song]\n[ar:Artist]\n[offset:-250]\n[00:01.23][00:02.00]Hello\n");
    assert_eq!(parsed.title.as_deref(), Some("Song"));
    assert_eq!(parsed.artist.as_deref(), Some("Artist"));
    assert_eq!(parsed.offset_ms, -250);
    assert_eq!(
        parsed
            .lines
            .iter()
            .map(|line| line.start_ms)
            .collect::<Vec<_>>(),
        vec![1480, 2250]
    );
    assert_eq!(parsed.lines[0].duration_ms, 770);
}

#[test]
fn parses_enhanced_lrc_word_markers() {
    let parsed = parse_lrc("[00:01.00]<00:01.00>Hello <00:01.50>world");
    let line = &parsed.lines[0];
    assert_eq!(line.text, "Hello world");
    assert_eq!(
        line.parts
            .iter()
            .map(|part| part.text.as_str())
            .collect::<Vec<_>>(),
        vec!["Hello ", "world"]
    );
    assert_eq!(line.parts[0].start_ms, 1_000);
    assert_eq!(line.parts[1].start_ms, 1_500);
}

#[test]
fn retains_background_vocal_parts_after_the_lead() {
    let parsed = parse_lrc("[00:04.00]Lead line [bg:(backing words)]");
    let line = &parsed.lines[0];
    assert_eq!(line.text, "Lead line");
    assert_eq!(line.parts.len(), 2);
    assert!(!line.parts[0].is_background);
    assert!(line.parts[1].is_background);
    assert_eq!(line.parts[1].text, "(backing words)");
}

#[test]
fn parses_hour_form_long_minutes_and_rounds_fraction() {
    let parsed = parse_lrc(
        "[1:02:03.5]Hour\n[00:59.9999]Carry\n[75:20.00]Long\n[00:01.2345]Round\n[00:01.2344]Down",
    );
    let start = |text: &str| {
        parsed
            .lines
            .iter()
            .find(|line| line.text == text)
            .map(|line| line.start_ms)
    };
    assert_eq!(start("Hour"), Some(3_723_500));
    assert_eq!(start("Carry"), Some(60_000));
    assert_eq!(start("Long"), Some(4_520_000));
    assert_eq!(start("Round"), Some(1_235));
    assert_eq!(start("Down"), Some(1_234));
}

#[test]
fn malformed_timestamps_and_plain_text_are_skipped() {
    let parsed = parse_lrc("plain text\n[00:99.00]bad\n[00:01.00]good");
    assert_eq!(parsed.lines.len(), 1);
    assert_eq!(parsed.lines[0].text, "good");
}

#[test]
fn parses_qrc_syllable_timing() {
    let parsed = parse_qrc("[ti:Song]\n[0,2000]Hello(0,1000)World(1000,1000)");
    assert_eq!(parsed.title.as_deref(), Some("Song"));
    assert_eq!(parsed.lines[0].text, "HelloWorld");
    assert_eq!(parsed.lines[0].parts.len(), 2);
    assert_eq!(parsed.lines[0].parts[1].start_ms, 1_000);
}

#[test]
fn parses_ttml_word_timing_and_background_role() {
    let xml = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata"><body><p begin="00:00:10.000" end="00:00:14.000"><span begin="00:00:10.000" end="00:00:12.000">Hello</span><span begin="00:00:12.000" end="00:00:14.000" ttm:role="x-bg">(yeah)</span></p></body></tt>"#;
    let parsed = parse_ttml(xml);
    assert_eq!(parsed.lines.len(), 1);
    assert_eq!(parsed.lines[0].text, "Hello");
    assert_eq!(parsed.lines[0].parts.len(), 2);
    assert!(parsed.lines[0].parts[1].is_background);
}

#[test]
fn recover_ttml_rejects_closing_tag_before_root_start() {
    assert_eq!(recover_ttml("</tt> <tt>"), None);
    assert_eq!(parse_payload("</tt> <tt>"), None);
    assert_eq!(
        recover_ttml("junk </tt> <tt><body><p>hi</p></body></tt> tail").as_deref(),
        Some("<tt><body><p>hi</p></body></tt>")
    );
}

#[test]
fn extreme_min_lrc_offset_saturates_without_overflow() {
    let mut parsed = parse_lrc("[offset:-9223372036854775808]\n[00:01.00]<00:01.00>Hello\n");
    assert_eq!(parsed.offset_ms, i64::MIN);
    assert_eq!(parsed.lines[0].start_ms, i64::MAX as u64 + 1_000);
    assert_eq!(parsed.lines[0].parts[0].start_ms, i64::MAX as u64 + 1_000);
    complete_line_timing(&mut parsed, 5_000);
    assert_eq!(parsed.lines[0].duration_ms, 4_000);
}
