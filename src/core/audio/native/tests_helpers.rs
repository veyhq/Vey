use super::*;
pub(super) fn temp_directory(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "vey-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("current time")
            .as_nanos()
    ));
    fs::create_dir_all(&path).expect("create test directory");
    path
}
pub(super) fn write_wav(path: &Path) {
    // A tiny PCM WAV is enough for metadata parsing and keeps these tests self-contained.
    let sample_rate = 8_000u32;
    let samples = [0i16; 8];
    let data_size = (samples.len() * std::mem::size_of::<i16>()) as u32;
    let riff_size = 36 + data_size;
    let mut bytes = Vec::with_capacity((44 + data_size) as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&riff_size.to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_size.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    fs::write(path, bytes).expect("write wav");
}
pub(super) fn write_opus(path: &Path) {
    use opus_pure::{Application, OggOpusWriter, OpusEncoder, OpusHead, MAX_PACKET_BYTES};
    use std::io::BufWriter;

    let mut encoder = OpusEncoder::new(48_000, 1, Application::Audio).expect("create Opus encoder");
    let head = OpusHead::for_encoder(&encoder, 48_000);
    let file = File::create(path).expect("create opus");
    let mut writer =
        OggOpusWriter::new(BufWriter::new(file), head).expect("create Ogg Opus writer");
    let samples = vec![0.25f32; 960];
    let mut packet = vec![0u8; MAX_PACKET_BYTES];
    let packet_len = encoder
        .encode(&samples, 960, &mut packet)
        .expect("encode Opus packet");

    writer
        .write_packet(&packet[..packet_len])
        .expect("write Opus packet");
    writer.finish().expect("finish Opus file");
}
pub(super) fn source(id: &str, kind: LibrarySourceKind, path: &Path) -> LibrarySource {
    LibrarySource {
        id: id.into(),
        kind,
        path: path.to_string_lossy().into_owned(),
    }
}
pub(super) fn renderer_html(id: &str, title: &str, artist: &str, length: &str) -> String {
    format!(
        r#""videoRenderer":{{"videoId":"{id}","title":{{"runs":[{{"text":"{title}"}}]}},"longBylineText":{{"runs":[{{"text":"{artist}"}}]}},"lengthText":{{"runs":[{{"text":"{length}"}}]}}}}"#,
    )
}
pub(super) fn player_json(formats: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "playabilityStatus": { "status": "OK" },
        "videoDetails": {
            "title": "Training Season",
            "author": "Dua Lipa",
            "lengthSeconds": "226",
        },
        "streamingData": formats,
    })
}
pub(super) fn spawn_range_server(
    content: Vec<u8>,
    fail_status: Option<u16>,
    max_requests: usize,
) -> (
    String,
    std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    std::thread::JoinHandle<()>,
) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind test server");
    let url = format!(
        "http://127.0.0.1:{}/audio",
        listener.local_addr().expect("addr").port()
    );
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen_clone = std::sync::Arc::clone(&seen);
    let handle = std::thread::spawn(move || {
        for stream in listener.incoming().take(max_requests) {
            let mut stream = match stream {
                Ok(stream) => stream,
                Err(_) => break,
            };
            let mut request = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        request.extend_from_slice(&buf[..n]);
                        if request.windows(4).any(|w| w == b"\r\n\r\n") || request.len() > 65536 {
                            break;
                        }
                    }
                }
            }
            let head = String::from_utf8_lossy(&request);
            let range = head
                .lines()
                .find_map(|line| {
                    line.strip_prefix("Range:")
                        .or_else(|| line.strip_prefix("range:"))
                })
                .map(str::trim)
                .unwrap_or("none")
                .to_string();
            seen_clone.lock().expect("seen").push(range.clone());
            if let Some(status) = fail_status {
                let body = format!(
                    "HTTP/1.1 {status} Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(body.as_bytes());
                continue;
            }
            let (from, to) = range
                .strip_prefix("bytes=")
                .and_then(|spec| spec.split_once('-'))
                .and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)))
                .unwrap_or((0, 0));
            let from = from.min(content.len());
            let to = to.min(content.len().saturating_sub(1));
            let slice = if to >= from && !content.is_empty() {
                &content[from..=to]
            } else {
                &[][..]
            };
            let head = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{to}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                content.len(),
                slice.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(slice);
        }
    });
    (url, seen, handle)
}
pub(super) fn test_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .expect("test client")
}
pub(super) fn clip_test_song(id: &str, title: &str, kind: &str, has_video: bool) -> YtmSong {
    YtmSong {
        video_id: id.to_string(),
        title: title.to_string(),
        artist: "Oasis".to_string(),
        album: String::new(),
        thumbnail_url: String::new(),
        clip_url: String::new(),
        kind: kind.to_string(),
        video_type: String::new(),
        has_video,
        clip_video_id: String::new(),
        duration_secs: 0,
    }
}
pub(super) fn test_search_row(video_id: &str, title: &str) -> serde_json::Value {
    serde_json::json!({
        "musicResponsiveListItemRenderer": {
            "flexColumns": [
                {
                    "musicResponsiveListItemFlexColumnRenderer": {
                        "text": { "runs": [{ "text": title }] }
                    }
                },
                {
                    "musicResponsiveListItemFlexColumnRenderer": {
                        "text": { "runs": [{ "text": "Artist" }] }
                    }
                }
            ],
            "thumbnail": {
                "musicThumbnailRenderer": {
                    "thumbnail": {
                        "thumbnails": [
                            {
                                "url": "https://lh3.googleusercontent.com/a=w544-h544-l90-rj",
                                "width": 544,
                                "height": 544
                            }
                        ]
                    }
                }
            },
            "overlay": {
                "musicItemThumbnailOverlayRenderer": {
                    "content": {
                        "musicPlayButtonRenderer": {
                            "playNavigationEndpoint": {
                                "watchEndpoint": { "videoId": video_id }
                            }
                        }
                    }
                }
            }
        }
    })
}
