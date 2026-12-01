//! Windows host for the Braccato paste editor. Live lyrics paint in Slint.
use crate::{
    lyrics_widget::{handle, Bridge, Message},
    MainWindow,
};
use slint::ComponentHandle;
use std::cell::Cell;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

struct AssetServer {
    stop: std::sync::Arc<AtomicBool>,
    _thread: std::thread::JoinHandle<()>,
    base: String,
}

fn asset(path: &str) -> Option<(&'static [u8], &'static str)> {
    match path {
        "/" | "/index.html" => Some((
            include_bytes!("../../web/braccato/index.html"),
            "text/html; charset=utf-8",
        )),
        "/widget.js" => Some((
            include_bytes!("../../web/braccato/widget.js"),
            "text/javascript; charset=utf-8",
        )),
        "/widget.css" => Some((
            include_bytes!(concat!(env!("OUT_DIR"), "/braccato-widget.css")),
            "text/css; charset=utf-8",
        )),
        "/roboto.ttf" => Some((crate::FONT_ROBOTO, "font/ttf")),
        _ => None,
    }
}

fn serve(stream: &mut TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    let header_end = loop {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                data.extend_from_slice(&buf[..n]);
                if data.len() > 65536 {
                    return;
                }
                if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                    break i + 4;
                }
            }
        }
    };
    let headers = match std::str::from_utf8(&data[..header_end]) {
        Ok(h) => h,
        Err(_) => return,
    };
    let request = headers.lines().next().unwrap_or("");
    if !request.starts_with("GET ") {
        let _ = write!(
            stream,
            "HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\n\r\n"
        );
        return;
    }
    let path_part = request.split_whitespace().nth(1).unwrap_or("/");
    let path = path_part.split('?').next().unwrap_or("/");
    match asset(path) {
        Some((bytes, content_type)) => {
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", bytes.len());
            let _ = stream.write_all(bytes);
        }
        None => {
            let _ = write!(
                stream,
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"
            );
        }
    }
}

fn start_server() -> Result<AssetServer, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let thread = std::thread::Builder::new()
        .name("vey-braccato-assets".into())
        .spawn(move || {
            while !thread_stop.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, peer)) if peer.ip().is_loopback() => {
                        serve(&mut stream);
                    }
                    Ok(_) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    Err(_) => break,
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(AssetServer {
        stop,
        _thread: thread,
        base: format!("http://127.0.0.1:{port}"),
    })
}

impl Drop for AssetServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn surface_bounds(w: &MainWindow) -> Option<wry::Rect> {
    use wry::dpi::{LogicalPosition, LogicalSize};
    if w.window().is_minimized() {
        return None;
    }
    if w.get_dialog() != "paste" {
        return None;
    }
    let (x, y, width, height) = (
        w.get_lyrics_editor_x(),
        w.get_lyrics_editor_y(),
        w.get_lyrics_editor_width(),
        w.get_lyrics_editor_height(),
    );
    if ![x, y, width, height].iter().all(|v| v.is_finite())
        || x < 0.0
        || y < 0.0
        || width < 8.0
        || height < 8.0
    {
        return None;
    }
    Some(wry::Rect {
        position: LogicalPosition::new(x as f64, y as f64).into(),
        size: LogicalSize::new(width as f64, height as f64).into(),
    })
}

pub fn install(w: &MainWindow) -> slint::Timer {
    // Native lyrics paint in Slint over the actual player background. Keep
    // the child only for the paste editor when the native surface owns lyrics.
    let weak = w.as_weak();
    let mut server = None;
    let mut webview: Option<wry::WebView> = None;
    let mut bounds = None;
    let mut shown = false;
    let mut editor_paint_requested = false;
    let mut ready = Rc::new(Cell::new(false));
    let mut bridge = Bridge::host_owned_ambient();
    let mut started = Instant::now();
    let mut last_json = String::new();
    let mut bridge_hidden = false;
    let mut generation = w.get_lyrics_renderer_generation();
    let mut failed = false;
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(32),
        move || {
            let Some(win) = weak.upgrade() else { return };
            if generation != win.get_lyrics_renderer_generation() {
                generation = win.get_lyrics_renderer_generation();
                webview = None;
                bounds = None;
                shown = false;
                editor_paint_requested = false;
                failed = false;
                ready = Rc::new(Cell::new(false));
                bridge = Bridge::host_owned_ambient();
                last_json.clear();
                bridge_hidden = false;
                win.set_lyrics_web_ready(false);
                win.set_lyrics_renderer_error("".into());
            }
            let target = surface_bounds(&win);
            if target.is_none() {
                editor_paint_requested = false;
            }
            if webview.is_none() && !failed {
                let Some(target) = target else { return };
                let result = (|| {
                    if server.is_none() {
                        server = Some(start_server()?);
                    }
                    let url = format!("{}/index.html", server.as_ref().unwrap().base);
                    let host = win.window().window_handle();
                    let weak_ipc = weak.clone();
                    let ready_ipc = ready.clone();
                    let builder = wry::WebViewBuilder::new()
                        .with_url(&url)
                        .with_bounds(target)
                        .with_transparent(true)
                        .with_background_color((0, 0, 0, 0))
                        .with_visible(false)
                        .with_focused(false)
                        .with_ipc_handler(move |request| {
                            let Ok(msg) = serde_json::from_str::<Message>(request.body()) else {
                                return;
                            };
                            if matches!(msg, Message::Ready) {
                                ready_ipc.set(true);
                            } else if let Some(win) = weak_ipc.upgrade() {
                                if surface_bounds(&win).is_some()
                                    && crate::lyrics_widget::ambient_frame_accepted(&msg)
                                {
                                    handle(&win, msg);
                                }
                            }
                        });
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        builder.build_as_child(&host)
                    }))
                    .map_err(|_| "WebView initialization panicked".to_owned())?
                    .map_err(|e| e.to_string())
                })();
                match result {
                    Ok(view) => {
                        webview = Some(view);
                        bounds = Some(target);
                        started = Instant::now();
                    }
                    Err(error) => {
                        eprintln!("Braccato WebView: {error}");
                        failed = true;
                        win.set_lyrics_renderer_error(
                            "Не вдалося завантажити Braccato. Спробуйте ще раз.".into(),
                        );
                    }
                }
            }
            let Some(view) = webview.as_ref() else { return };
            // The child must never cover the player after the editor closes.
            if shown && target.is_none() && view.set_visible(false).is_ok() {
                shown = false;
            }
            if !ready.get() {
                if started.elapsed() > Duration::from_secs(10) {
                    webview = None;
                    failed = true;
                    win.set_lyrics_renderer_error(
                        "Не вдалося завантажити Braccato. Спробуйте ще раз.".into(),
                    );
                }
                return;
            }
            if let Some(target) = target {
                if bounds != Some(target) {
                    if view.set_bounds(target).is_err() {
                        let _ = view.set_visible(false);
                        shown = false;
                        return;
                    }
                    bounds = Some(target);
                }
            }
            if target.is_none() && bridge_hidden {
                return;
            }
            let json = if target.is_some() {
                bridge.state(&win).to_string()
            } else {
                r#"{"visible":false,"playing":false}"#.to_owned()
            };
            if json != last_json {
                let script = format!("window.PlayerVFBraccato.update({json});");
                if view.evaluate_script(&script).is_err() {
                    bridge = Bridge::host_owned_ambient();
                    last_json.clear();
                    return;
                }
                last_json = json;
            }
            bridge_hidden = target.is_none();
            if !win.get_lyrics_web_ready() {
                win.set_lyrics_web_ready(true);
            }
            if target.is_some() && !shown {
                if !editor_paint_requested {
                    editor_paint_requested = true;
                    win.window().request_redraw();
                } else if view.set_visible(true).is_ok() {
                    shown = true;
                }
            }
        },
    );
    timer
}
