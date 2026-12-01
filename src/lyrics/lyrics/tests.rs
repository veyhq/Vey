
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
fn parses_provider_sse_into_timed_alternatives() {
    let sse = "event: provider\ndata: {\"provider\":\"lrclib\",\"results\":{\"synced\":\"[00:01.00]First\\n[00:02.00]Second\",\"plain\":\"First\\nSecond\"}}\n";
    let alternatives = parse_provider_sse(sse);
    assert_eq!(alternatives.len(), 2);
    assert_eq!(alternatives[0].provider, "lrclib");
    assert_eq!(alternatives[0].sync_type, LyricsSyncType::Synced);
    assert_eq!(alternatives[0].lyrics.lines[0].text, "First");
}
