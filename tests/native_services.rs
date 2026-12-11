#![cfg(not(target_arch = "wasm32"))]
use std::time::Duration;
use vey::{native, services::*};

#[test]
fn backup_roundtrip_keeps_local_state_and_lyrics() {
    let mut store = Store::default();
    store.sources.push(Source {
        id: "a".into(),
        kind: "folder".into(),
        path: "C:/Music".into(),
    });
    let t = Track {
        path: "C:/Music/test.wav".into(),
        title: "Пісня".into(),
        ..Default::default()
    };
    store.record(&t);
    store.toggle_like(&t.path);
    store.offsets.insert(t.path.clone(), -300);
    let p = store.create_playlist("Мій список").unwrap();
    store.playlist_add(&p, &t.path);
    store.cache_lyrics(
        t.path.clone(),
        vec![vey::lyrics::LyricsAlternative {
            provider: "fixture".into(),
            sync_type: vey::lyrics::LyricsSyncType::Synced,
            format: "lrc".into(),
            lyrics: vey::lyrics::parse_lrc("[00:01.00]Слова"),
                    ..Default::default()
        }],
    );
    let restored: Store = serde_json::from_str(&serde_json::to_string(&store).unwrap()).unwrap();
    assert_eq!(restored.history.len(), 1);
    assert!(restored.likes.contains(&t.path));
    assert_eq!(restored.playlists[0].tracks, vec![t.path.clone()]);
    assert_eq!(restored.offset_for(&t), -300);
    assert_eq!(
        restored.cached_lyrics(&t.path).unwrap()[0].lyrics.lines[0].text,
        "Слова"
    );
}

#[test]
#[ignore = "requires a native output device; plays silent fixture audio"]
fn native_audio_play_pause_seek_rate_volume_and_failed_load() {
    let path =
        std::env::temp_dir().join(format!("vey-audio-smoke-{}.wav", std::process::id()));
    let samples = vec![0u8; 32000];
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + samples.len() as u32).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&8000u32.to_le_bytes());
    bytes.extend_from_slice(&16000u32.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(samples.len() as u32).to_le_bytes());
    bytes.extend(samples);
    std::fs::write(&path, bytes).unwrap();
    let audio = native::start_audio();
    native::player_load(&audio, path.to_string_lossy().into(), false).unwrap();
    std::thread::sleep(Duration::from_millis(180));
    assert_eq!(
        native::player_status(&audio).unwrap().state,
        native::PlaybackState::Paused
    );
    native::player_seek(&audio, 0.5).unwrap();
    native::player_volume(&audio, 0.25).unwrap();
    native::player_rate(&audio, 1.5).unwrap();
    native::player_play(&audio).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let s = native::player_status(&audio).unwrap();
    assert_eq!(s.state, native::PlaybackState::Playing);
    assert!(s.position_secs >= 0.5);
    assert_eq!(s.volume, 0.25);
    assert_eq!(s.rate, 1.5);
    assert!(native::player_load(&audio, "missing-test-fixture.flac".into(), true).is_err());
    assert_eq!(
        native::player_status(&audio)
            .unwrap()
            .current_path
            .as_deref(),
        Some(path.to_string_lossy().as_ref())
    );
    native::player_pause(&audio).unwrap();
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(
        native::player_status(&audio).unwrap().state,
        native::PlaybackState::Paused
    );
    native::player_stop(&audio).unwrap();
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(
        native::player_status(&audio).unwrap().state,
        native::PlaybackState::Stopped
    );
    drop(audio);
    let _ = std::fs::remove_file(path);
}
