//! Localhost transfer channel for the YouTube Music bookmarklet.
//!
//! The system browser runs the bookmarklet on `music.youtube.com`; the
//! bookmarklet posts the exported account data here with a one-time code.
//! The listener is loopback-only, validates the browser Origin, accepts JSON
//! only, bounds the body size and serves the instructions page.

use serde_json::Value;
use std::{
    collections::HashMap,
    net::{Ipv4Addr, TcpListener as StdTcpListener},
    sync::mpsc::Sender,
    time::Duration,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const MAX_BODY: usize = 64 * 1024 * 1024;
const MAX_HEAD: usize = 32 * 1024;
const WAIT: Duration = Duration::from_secs(1800);
const BROWSER_ORIGIN: &str = "https://music.youtube.com";
const SCRIPT: &str = include_str!("../../../assets/ytm-bookmarklet.js");

pub enum Event {
    Payload(Value),
    Failed(String),
}

pub struct Started {
    pub port: u16,
    pub abort: tokio::task::AbortHandle,
}

/// Bind the transfer port and start serving. The caller opens the browser:
/// YouTube Music itself plus the instructions page on the returned port.
pub fn start(runtime: &tokio::runtime::Runtime, tx: Sender<Event>) -> Result<Started, String> {
    let listener = StdTcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .map_err(|error| format!("Не вдалося відкрити локальний порт: {error}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|error| error.to_string())?;
    let port = listener
        .local_addr()
        .map_err(|error| error.to_string())?
        .port();
    let code = transfer_code();
    let task = runtime.spawn(run(listener, code, tx));
    Ok(Started {
        port,
        abort: task.abort_handle(),
    })
}

fn transfer_code() -> String {
    use rand::RngCore as _;
    let mut bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Percent-encode the bookmarklet body like JavaScript's `encodeURIComponent`.
/// Raw newlines are stripped by the browser's URL parser, which used to turn
/// the first `//` comment into a comment over the rest of the script; `#`,
/// quotes and non-ASCII characters also need encoding to survive as a URL.
fn percent_encode(source: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(source.len() * 2);
    for byte in source.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            )
        {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn bookmarklet(port: u16, code: &str) -> String {
    let raw = format!("(async()=>{{const VEY_PORT={port},VEY_CODE=\"{code}\";{SCRIPT}}})()");
    format!("javascript:{}", percent_encode(&raw))
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn instructions(port: u16, code: &str) -> String {
    let link = escape_html(&bookmarklet(port, code));
    format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Vey · YouTube Music</title>
<style>
body{{font-family:system-ui,sans-serif;max-width:42rem;margin:0 auto;padding:2rem 1.25rem;background:#f7f4ef;color:#1d1b19}}
h1{{font-size:1.5rem}} li{{margin:.6rem 0}} .bm{{display:inline-block;padding:.7rem 1.1rem;border-radius:10px;background:#1d1b19;color:#fff;text-decoration:none;font-weight:700}}
.note{{color:#6b655e;font-size:.9rem}} code{{background:#e9e3da;padding:.1rem .35rem;border-radius:5px}}
</style></head>
<body>
<h1>Connect YouTube Music to Vey</h1>
<ol>
<li><a href="https://music.youtube.com/" target="_blank" rel="noreferrer">Open YouTube Music</a> and sign in to the Google account you want to import.</li>
<li>Add the bookmarklet below to your bookmarks. On a computer, drag it to the bookmarks bar. On Android, long-press it, copy the link address, then create a bookmark and paste it as the URL (Chrome may not run bookmarklets on Android).</li>
<li>Open YouTube Music and click the <strong>Vey</strong> bookmarklet. Keep the tab open while it exports.</li>
<li>Return to Vey. The account and library are imported automatically.</li>
</ol>
<p><a class="bm" href="{link}">Vey · import YouTube Music</a></p>
<p class="note">Transfer code <code>{code}</code>. This page and the transfer port stay open for 30 minutes. The code is one-time and only accepted from music.youtube.com on this computer.</p>
</body></html>"#
    )
}

async fn run(listener: StdTcpListener, code: String, tx: Sender<Event>) {
    let listener = match tokio::net::TcpListener::from_std(listener) {
        Ok(listener) => listener,
        Err(error) => {
            let _ = tx.send(Event::Failed(error.to_string()));
            return;
        }
    };
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            let _ = tx.send(Event::Failed(
                "Час підключення YouTube Music минув. Спробуйте ще раз.".into(),
            ));
            return;
        }
        let accepted = tokio::time::timeout(remaining, listener.accept()).await;
        let Ok(Ok((mut stream, _))) = accepted else {
            continue;
        };
        match serve(&mut stream, &code).await {
            Ok(Some(payload)) => {
                let _ = tx.send(Event::Payload(payload));
                return;
            }
            Ok(None) => {}
            Err(error) => {
                let _ = tx.send(Event::Failed(error));
                return;
            }
        }
    }
}

struct Request {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .map(String::as_str)
            .unwrap_or_default()
    }
}

async fn read_request(stream: &mut tokio::net::TcpStream) -> Result<Request, String> {
    let mut raw = Vec::with_capacity(4096);
    let head_end = loop {
        let mut chunk = [0u8; 4096];
        let count = stream.read(&mut chunk).await.map_err(|e| e.to_string())?;
        if count == 0 {
            return Err("Порожній запит".into());
        }
        raw.extend_from_slice(&chunk[..count]);
        if let Some(at) = raw.windows(4).position(|part| part == b"\r\n\r\n") {
            break at;
        }
        if raw.len() > MAX_HEAD {
            return Err("Заголовки запиту завеликі".into());
        }
    };
    let head = String::from_utf8_lossy(&raw[..head_end]).to_string();
    let mut lines = head.lines();
    let mut first = lines.next().unwrap_or_default().split_whitespace();
    let method = first.next().unwrap_or_default().to_string();
    let path = first.next().unwrap_or_default().to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    let length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    if length > MAX_BODY {
        return Err("Дані YouTube Music завеликі".into());
    }
    let mut body = raw[head_end + 4..].to_vec();
    while body.len() < length {
        let mut chunk = vec![0u8; (length - body.len()).min(64 * 1024)];
        let count = stream.read(&mut chunk).await.map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..count]);
    }
    if body.len() != length {
        return Err("Запит обірвано".into());
    }
    Ok(Request {
        method,
        path,
        headers,
        body,
    })
}

async fn respond(
    stream: &mut tokio::net::TcpStream,
    status: &str,
    headers: &[(&str, String)],
    body: &[u8],
) -> Result<(), String> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (name, value) in headers {
        out.push_str(name);
        out.push_str(": ");
        out.push_str(value);
        out.push_str("\r\n");
    }
    out.push_str("\r\n");
    stream
        .write_all(out.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    stream.write_all(body).await.map_err(|e| e.to_string())?;
    stream.flush().await.map_err(|e| e.to_string())
}

fn cors() -> Vec<(&'static str, String)> {
    vec![
        ("Access-Control-Allow-Origin", BROWSER_ORIGIN.into()),
        ("Access-Control-Allow-Methods", "POST, OPTIONS".into()),
        ("Access-Control-Allow-Headers", "content-type".into()),
        ("Access-Control-Allow-Private-Network", "true".into()),
        ("Access-Control-Max-Age", "600".into()),
        ("Cache-Control", "no-store".into()),
    ]
}

/// One HTTP exchange. `Ok(Some(payload))` is a validated export.
async fn serve(stream: &mut tokio::net::TcpStream, code: &str) -> Result<Option<Value>, String> {
    let request = read_request(stream).await?;
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => {
            let html = instructions(stream.local_addr().map_err(|e| e.to_string())?.port(), code);
            respond(
                stream,
                "200 OK",
                &[
                    ("Content-Type", "text/html; charset=utf-8".into()),
                    ("Cache-Control", "no-store".into()),
                    ("Referrer-Policy", "no-referrer".into()),
                ],
                html.as_bytes(),
            )
            .await?;
            Ok(None)
        }
        ("OPTIONS", "/ytm") => {
            respond(stream, "204 No Content", &cors(), b"").await?;
            Ok(None)
        }
        ("POST", "/ytm") => {
            if request.header("origin") != BROWSER_ORIGIN {
                respond(stream, "403 Forbidden", &cors(), b"origin").await?;
                return Ok(None);
            }
            if !request
                .header("content-type")
                .starts_with("application/json")
            {
                respond(stream, "415 Unsupported Media Type", &cors(), b"json").await?;
                return Ok(None);
            }
            let value: Value = match serde_json::from_slice(&request.body) {
                Ok(value) => value,
                Err(_) => {
                    respond(stream, "400 Bad Request", &cors(), b"json").await?;
                    return Ok(None);
                }
            };
            if value["code"].as_str() != Some(code) {
                respond(stream, "403 Forbidden", &cors(), b"code").await?;
                return Ok(None);
            }
            respond(stream, "204 No Content", &cors(), b"").await?;
            Ok(Some(value))
        }
        _ => {
            respond(stream, "404 Not Found", &[], b"").await?;
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmarklet_is_percent_encoded_for_url_transport() {
        let text = bookmarklet(41234, "abc123");
        assert!(text.starts_with("javascript:(async()%3D%3E%7B"));
        assert!(text.contains("VEY_PORT%3D41234"));
        assert!(text.contains("VEY_CODE%3D%22abc123%22"));
        assert!(text.contains("music.youtube.com"));
        // Raw line breaks or fragments would truncate the bookmarklet.
        assert!(!text.contains('\n'));
        assert!(!text.contains('\r'));
        assert!(!text.contains('#'));
        assert!(!text.contains('"'));
        assert!(text.contains("%0A"));
        assert!(text.contains("%23"));
    }

    #[test]
    fn instructions_escape_the_bookmarklet_for_html() {
        let html = instructions(41234, "abc123");
        assert!(html.contains("VEY_PORT%3D41234"));
        assert!(html.contains("%22abc123%22"));
        assert!(html.contains("Transfer code <code>abc123</code>"));
    }

    #[tokio::test]
    async fn only_the_expected_origin_and_code_can_post_an_export() {
        let listener = StdTcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        let task = tokio::spawn(run(listener, "secret-code".into(), tx));
        async fn post(port: u16, origin: &str, code: &str) -> String {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            let body = format!("{{\"code\":\"{code}\",\"hello\":1}}");
            let request = format!(
                "POST /ytm HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: {origin}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(request.as_bytes()).await.unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).await.unwrap();
            response.lines().next().unwrap_or_default().to_string()
        }
        assert!(post(port, "https://evil.example", "secret-code")
            .await
            .contains("403"));
        assert!(post(port, BROWSER_ORIGIN, "wrong-code")
            .await
            .contains("403"));
        assert!(post(port, BROWSER_ORIGIN, "secret-code")
            .await
            .contains("204"));
        let payload = rx.recv().unwrap();
        let Event::Payload(value) = payload else {
            panic!("payload expected")
        };
        assert_eq!(value["hello"], 1);
        task.await.unwrap();
    }
}
