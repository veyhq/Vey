
use super::*;

#[test]
fn cached_kugou_supplement_respects_local_and_richer_lyrics() {
    let line = alternative("LRCLib", "[00:01.00]Line").unwrap();
    assert!(crate::braccato::providers::should_supplement_kugou(&[line]));
    let local = alternative("Власні слова", "[00:01.00]Mine").unwrap();
    assert!(!crate::braccato::providers::should_supplement_kugou(&[
        local
    ]));
    let kugou = alternative("KuGou", "[00:01.00]Line").unwrap();
    assert!(!crate::braccato::providers::should_supplement_kugou(&[
        kugou
    ]));
    let rich = alternative("qq", "[1000,2000]Hello(1000,1000)World(2000,1000)").unwrap();
    assert!(!crate::braccato::providers::should_supplement_kugou(&[
        rich
    ]));
}

#[tokio::test]
async fn kugou_uses_matching_artist_title_duration_and_downloads_lrc() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let mut requests = Vec::new();
        for _ in 0..3 {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut bytes = [0; 4096];
            let size = stream.read(&mut bytes).unwrap();
            let request = String::from_utf8_lossy(&bytes[..size]).into_owned();
            let body = if request.starts_with("GET /api/v3/search/song?") {
                serde_json::json!({"data":{"info":[
                        {"songname":"Song", "singername":"Different", "duration":123, "hash":"11111111111111111111111111111111"},
                        {"songname":"Song", "singername":"Artist", "duration":300, "hash":"22222222222222222222222222222222"},
                        {"songname":"Song", "singername":"Artist", "duration":124, "hash":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}
                    ]}}).to_string()
            } else if request.starts_with("GET /search?") {
                serde_json::json!({"candidates":[{"id":123,"accesskey":"fixture"}]}).to_string()
            } else {
                serde_json::json!({"content":base64::engine::general_purpose::STANDARD.encode("[00:01.00]Hello")}).to_string()
            };
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            requests.push(request);
        }
        requests
    });
    let track = Track {
        title: "Song".into(),
        artist: "Artist".into(),
        duration_secs: 123.0,
        ..Default::default()
    };
    let (found, errors) = fetch_kugou(&track, &reqwest::Client::new(), &base, &base).await;
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].provider, "KuGou");
    assert_eq!(found[0].lyrics.lines[0].text, "Hello");
    assert_ne!(found[0].sync_type, LyricsSyncType::Plain);
    let requests = server.join().unwrap();
    assert!(requests[1].contains("hash=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"));
    assert!(requests[2].starts_with("GET /download?"));
    assert!(requests[2].contains("fmt=lrc"));
}

#[tokio::test]
#[ignore = "requires the public KuGou service and this song to remain available"]
async fn kugou_live_sample_fetches_synchronized_lyrics() {
    let track = Track {
        title: "Hacking to the Gate".into(),
        artist: "いとうかなこ".into(),
        duration_secs: 257.0,
        ..Default::default()
    };
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .unwrap();
    let (found, errors) = fetch_kugou(
        &track,
        &client,
        "https://mobileservice.kugou.com",
        "https://lyrics.kugou.com",
    )
    .await;
    assert!(
        !found.is_empty(),
        "KuGou returned no parsable lyrics: {errors:?}"
    );
    assert_eq!(found[0].provider, "KuGou");
    assert_ne!(found[0].sync_type, LyricsSyncType::Plain);
    assert!(found[0].lyrics.lines.len() > 5);
}

#[tokio::test]
#[ignore = "requires the public KuGou service and an isolated PLAYERVF_DATA_DIR"]
async fn kugou_live_cached_refresh_preserves_previous_source() {
    assert!(
        std::env::var_os("PLAYERVF_DATA_DIR").is_some(),
        "set an isolated data directory"
    );
    let track = Track {
        path: "fixture://kugou-live-sample".into(),
        title: "Hacking to the Gate".into(),
        artist: "いとうかなこ".into(),
        duration_secs: 257.0,
        ..Default::default()
    };
    let previous = alternative("LRCLib", "[00:01.00]Fixture cached line").unwrap();
    save_cache(&track, &[previous]).unwrap();
    let found = fetch(&track, "kugou", true, None)
        .await
        .expect("live KuGou request");
    assert!(found
        .iter()
        .any(|alt| alt.provider == "KuGou" && alt.sync_type == LyricsSyncType::Synced));
    assert!(found.iter().any(|alt| alt.provider == "LRCLib"));
    let saved = load_cache(&track).unwrap();
    assert!(saved.iter().any(|alt| alt.provider == "KuGou"));
    assert!(saved.iter().any(|alt| alt.provider == "LRCLib"));
}

#[test]
fn partial_refresh_preserves_cached_sources_and_prefers_fresh_updates() {
    let old = alternative("qq", "[00:01.00]Original").unwrap();
    let lrclib = alternative("LRCLib", "[00:02.00]Fallback").unwrap();
    let merged = crate::braccato::providers::merge_refreshed_alternatives(vec![lrclib], &[old]);
    assert!(merged
        .iter()
        .any(|alt| alt.provider == "qq" && alt.lyrics.lines[0].text == "Original"));
    assert!(merged.iter().any(|alt| alt.provider == "LRCLib"));
    let updated = alternative("qq", "[00:01.00]Updated").unwrap();
    let merged = crate::braccato::providers::merge_refreshed_alternatives(vec![updated], &merged);
    let qq: Vec<_> = merged.iter().filter(|alt| alt.provider == "qq").collect();
    assert_eq!(qq.len(), 2);
    assert_eq!(qq[0].lyrics.lines[0].text, "Updated");
    assert_eq!(qq[1].lyrics.lines[0].text, "Original");
}

#[test]
fn unison_collects_all_visible_versions_for_the_video() {
    let body = serde_json::json!({"success":true,"data":[
        {"videoId":"abcdefghijk","lyrics":"[00:01.00]First"},
        {"videoId":"abcdefghijk","lyrics":"Second"},
        {"videoId":"abcdefghijk","lyrics":"Hidden","hidden":true},
        {"videoId":"other","lyrics":"Other"}
    ]});
    let versions = parse_unison_versions(&body, "abcdefghijk");
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[0].lyrics.lines[0].text, "First");
    assert_eq!(versions[1].lyrics.lines[0].text, "Second");
}

#[tokio::test]
async fn betterlyrics_falls_back_to_qq_when_ttml_requires_key() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let mut requests = Vec::new();
        for _ in 0..3 {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut bytes = [0; 4096];
            let size = stream.read(&mut bytes).unwrap();
            let request = String::from_utf8_lossy(&bytes[..size]).into_owned();
            let (status, body) = if request.starts_with("GET /qq/getLyrics?") {
                (200, serde_json::json!({"lyrics":"<QrcInfos><LyricInfo><Lyric_1 LyricContent=\"[1000,1000]Hello(1000,1000)\"/></LyricInfo></QrcInfos>","provider":"qq"}).to_string())
            } else if request.starts_with("GET /kugou/getLyrics?") {
                (404, "{}".to_string())
            } else {
                (401, "{}".to_string())
            };
            write!(stream, "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            requests.push(request);
        }
        requests
    });
    let track = Track {
        path: "yt://abcdefghijk".into(),
        title: "Song".into(),
        artist: "Artist".into(),
        duration_secs: 123.0,
        ..Default::default()
    };
    let (found, _) = fetch_betterlyrics_chain(&track, &reqwest::Client::new(), &base).await;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].provider, "Better Lyrics · QQ");
    assert_eq!(found[0].lyrics.lines[0].text, "Hello");
    let requests = server.join().unwrap();
    assert!(requests
        .iter()
        .any(|request| request.starts_with("GET /getLyrics?")
            && request.contains("videoId=abcdefghijk")));
    assert!(requests
        .iter()
        .filter(|request| request.starts_with("GET /qq/") || request.starts_with("GET /kugou/"))
        .all(|request| !request.contains("videoId=")));
}

#[tokio::test]
#[ignore = "requires the public Better Lyrics service and its documented example to be available"]
async fn betterlyrics_live_documented_example_parses_ttml_and_qq() {
    let track = Track {
        title: "E85".into(),
        artist: "Don Toliver".into(),
        album: "OCTANE".into(),
        duration_secs: 154.0,
        ..Default::default()
    };
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .unwrap();
    let (found, errors) =
        fetch_betterlyrics(&track, &client, "https://api.betterlyrics.org/getLyrics").await;
    assert!(
        !found.is_empty(),
        "Better Lyrics returned no parsable lyrics: {errors:?}"
    );
    assert_eq!(found[0].format, "ttml");
    assert!(!found[0].lyrics.lines.is_empty());
    let (qq, errors) = fetch_betterlyrics_fallback(
        &track,
        &client,
        "https://api.betterlyrics.org/qq/getLyrics",
        "Better Lyrics · QQ",
    )
    .await;
    assert!(
        !qq.is_empty(),
        "Better Lyrics QQ returned no parsable lyrics: {errors:?}"
    );
    assert_eq!(qq[0].format, "qrc");
    assert!(!qq[0].lyrics.lines.is_empty());
}

#[tokio::test]
async fn betterlyrics_uses_public_contract_and_reports_cache_miss() {
    use std::io::{Read, Write};
    for status in [200, 401, 404] {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/getLyrics", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut request = [0; 4096];
            let size = stream.read(&mut request).unwrap();
            let body = if status == 200 {
                serde_json::json!({"ttml":"<tt><body><div><p begin='1s' end='3s'>Hello</p></div></body></tt>"}).to_string()
            } else {
                "{}".to_string()
            };
            write!(stream, "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            String::from_utf8_lossy(&request[..size]).into_owned()
        });
        let track = Track {
            path: "yt://abcdefghijk".into(),
            title: "Song & More".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            duration_secs: 123.4,
            ..Default::default()
        };
        let (found, errors) = fetch_betterlyrics(&track, &reqwest::Client::new(), &endpoint).await;
        match status {
            200 => {
                assert_eq!(found.len(), 1);
                assert_eq!(found[0].provider, "Better Lyrics");
                assert_eq!(found[0].lyrics.lines[0].text, "Hello");
                assert!(errors.is_empty());
            }
            401 => {
                assert!(found.is_empty());
                assert!(errors[0].contains("API-ключ"));
            }
            404 => {
                assert!(found.is_empty());
                assert!(errors.is_empty());
            }
            _ => unreachable!(),
        }
        let request = server.join().unwrap();
        assert!(request.starts_with("GET /getLyrics?"));
        assert!(request.contains("s=Song+%26+More"));
        assert!(
            request.contains("a=Artist")
                && request.contains("al=Album")
                && request.contains("d=123")
        );
        assert!(request.contains("videoId=abcdefghijk"));
        assert!(!request.to_ascii_lowercase().contains("authorization:"));
    }
}
#[tokio::test]
async fn public_lyrics_arrive_before_auth_and_upgrade_when_ready() {
    let (release, gate) = tokio::sync::oneshot::channel();
    let mut release = Some(release);
    let primary = async {
        gate.await.unwrap();
        (
            vec![alternative("primary", "[00:01.00]Timed line").unwrap()],
            vec![],
        )
    };
    let public = async { (vec![alternative("public", "Plain line").unwrap()], vec![]) };
    let unavailable = async { (vec![], vec!["unavailable".into()]) };
    let mut modes = Vec::new();
    let (found, errors) = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        collect_provider_results(
            primary,
            async { (vec![], vec![]) },
            public,
            unavailable,
            async { (vec![], vec![]) },
            10.,
            |alts| {
                modes.push(alts[0].sync_type);
                // Authentication can only finish after the public result is shown.
                if let Some(release) = release.take() {
                    release.send(()).unwrap();
                }
            },
        ),
    )
    .await
    .expect("public lyrics must not wait for authentication");
    assert_eq!(modes, [LyricsSyncType::Plain, LyricsSyncType::Synced]);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].provider, "primary");
    assert_eq!(found[0].lyrics.lines[0].duration_ms, 9000);
    assert_eq!(errors, ["unavailable"]);
}

#[test]
fn missing_jwt_requires_manual_verification() {
    assert_eq!(
        saved_token_or_manual(&JwtCache::default()).unwrap_err(),
        MANUAL_AUTH_REQUIRED
    );
    let saved = JwtCache {
        token: "fixture".into(),
        exp: crate::services::now_ms() / 1000 + 60,
    };
    assert_eq!(saved_token_or_manual(&saved).unwrap(), "fixture");
}
#[test]
fn jwt_renewal_boundary_and_malformed() {
    let c = JwtCache {
        token: "x".into(),
        exp: 10000,
    };
    assert!(c.usable(6399));
    assert!(c.usable(6400));
    assert!(c.usable(9999));
    assert!(!c.usable(10000));
    assert!(!c.should_renew(6399));
    assert!(c.should_renew(6400));
    let mut c = JwtCache::default();
    assert!(c.accept("bad".into()).is_err());
}
fn fixture_jwt(exp: u64) -> String {
    format!(
        "e30.{}.fixture",
        base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(serde_json::to_vec(&serde_json::json!({"exp":exp})).unwrap())
    )
}

#[test]
fn jwt_exchange_envelopes_and_quoted_bearer_tokens_are_normalized() {
    let valid = fixture_jwt(crate::services::now_ms() / 1000 + 7200);
    for raw in [
        serde_json::json!({"data":{"access_token":valid}}).to_string(),
        serde_json::json!(format!("Bearer {valid}")).to_string(),
        serde_json::json!({"result":{"jwt":format!("Bearer {valid}")}}).to_string(),
    ] {
        let mut cache = JwtCache::default();
        cache.accept(raw).unwrap();
        assert_eq!(cache.token().as_deref(), Some(valid.as_str()));
    }
    assert!(JwtCache::default()
        .accept("Bearer not.a.jwt".into())
        .is_err());
}

#[test]
fn provider_envelopes_preserve_alternatives_and_source_timing() {
    let response = serde_json::json!({"data":[
        {"provider":"first","results":{"synced":"[00:00.00]First\n[00:02.25]Second"}},
        {"provider":"second","results":{"plain":"Untimed words"}}
    ]});
    let parsed = parse_lyrics_response(&response.to_string());
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].provider, "first");
    assert_eq!(parsed[0].sync_type, LyricsSyncType::Synced);
    assert_eq!(parsed[0].lyrics.lines[1].start_ms, 2250);
    assert_eq!(parsed[1].sync_type, LyricsSyncType::Plain);
    assert!(!crate::lyrics::has_word_level_timing(&parsed[0].lyrics));
    assert!(parse_lyrics_response(r#"{"error":"unauthorized"}"#).is_empty());
}
#[test]
fn jwt_inputs_are_trimmed_decoded_and_expiry_is_validated() {
    let valid = fixture_jwt(crate::services::now_ms() / 1000 + 1200);
    let mut cache = JwtCache::default();
    cache.accept(format!("  Bearer {valid} ")).unwrap();
    assert_eq!(cache.token(), Some(valid.clone()));
    cache
        .accept(serde_json::json!({"jwt":valid}).to_string())
        .unwrap();
    assert!(cache.accept(fixture_jwt(1)).is_err());
    for malformed in [
        "header.payload",
        "a.!.b",
        "a..c",
        "a.e30.c",
        "a.e30.c.extra",
    ] {
        assert!(cache.accept(malformed.into()).is_err());
    }
    // Invalid input cannot destroy an existing valid token.
    assert!(cache.token().is_some());
}
#[test]
fn matches_original_v2_request_fields() {
    let track = Track {
        title: " Song ".into(),
        artist: " Artist ".into(),
        album: "Record - Single".into(),
        duration_secs: 132.4,
        ..Default::default()
    };
    let form = v2_lyrics_form(&track, "abcdefghijk", "fixture");
    assert_eq!(form.len(), 7);
    assert_eq!(form["alwaysFetchMetadata"], "false");
    assert_eq!(form["videoId"], "abcdefghijk");
    assert_eq!(form["song"], "Song");
    assert_eq!(form["artist"], "Artist");
    assert_eq!(form["duration"], "132");
    assert_eq!(form["album"], "Record");
    assert_eq!(form["token"], "fixture");
}
#[test]
fn response_decoding_handles_sse_json_and_direct_formats() {
    assert_eq!(
        parse_lyrics_response("[00:01.00]Hello")[0].lyrics.lines[0].text,
        "Hello"
    );
    assert_eq!(
        parse_lyrics_response(r#"{"lyrics":"[00:01.00]Hello"}"#)[0]
            .lyrics
            .lines[0]
            .text,
        "Hello"
    );
    let event = r#"{"provider":"lrclib","results":{"synced":"[00:01.00]Hello"}}"#;
    assert_eq!(parse_lyrics_response(event)[0].provider, "lrclib");
    assert_eq!(
        parse_lyrics_response(&format!("data: {event}\n\n"))[0].provider,
        "lrclib"
    );
    assert!(parse_lyrics_response("event: provider\ndata: broken\n\n").is_empty());
    assert!(parse_lyrics_response("null").is_empty());
    let fenced = format!("```json\n{event}\n```");
    assert_eq!(parse_lyrics_response(&fenced)[0].provider, "lrclib");
    let encoded = serde_json::to_string(&fenced).unwrap();
    assert_eq!(parse_lyrics_response(&encoded)[0].provider, "lrclib");
    let xml = "```xml\n<tt><body><p begin='1s' end='3s'>Fixture</p></body></tt>\n```";
    let event =
        serde_json::json!({"provider":"fixture", "results":{"xml":xml, "plainLyrics":"Fallback"}});
    let found = parse_lyrics_response(&format!("```json\n{event}\n```"));
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].provider, "fixture");
    assert_eq!(found[0].format, "ttml");
    assert_eq!(found[0].sync_type, LyricsSyncType::Synced);
    assert_eq!(found[1].format, "txt");
    assert!(parse_lyrics_response("```xml\n<tt invalid\n```").is_empty());
    let messy = "````sql\nxml ``` <tt><body><p begin='1s' end='2s'>First&amp;#x20;line</p></body></tt> ```\n````";
    let parsed = parse_lyrics_response(messy);
    assert_eq!(parsed[0].format, "ttml");
    assert_eq!(parsed[0].lyrics.lines[0].text, "First line");
}
#[test]
fn parses_plain_and_timed_paste() {
    assert_eq!(parse("Hello\nWorld").lines.len(), 2);
    assert_eq!(parse("[00:02.00]Hello").lines[0].start_ms, 2000);
}
