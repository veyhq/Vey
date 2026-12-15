//! Rust/WASM controller with native Slint Vey LRC rendering.
use crate::{lyrics::*, services::*, *};
use futures_util::future::join_all;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
    time::Duration,
};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{spawn_local, JsFuture};
#[wasm_bindgen(module = "/web/bridge.js")]
extern "C" {
    #[wasm_bindgen(js_name=pickFiles)]
    fn pick_files() -> js_sys::Promise;
    #[wasm_bindgen(js_name=pickSingleFile)]
    fn pick_single_file() -> js_sys::Promise;
    #[wasm_bindgen(js_name=readJsonFile)]
    fn read_json() -> js_sys::Promise;
    #[wasm_bindgen(js_name=downloadJson)]
    fn download_json(text: &str);
    #[wasm_bindgen(js_name=readSunFile)]
    fn read_sun_file() -> js_sys::Promise;
    #[wasm_bindgen(js_name=downloadSun)]
    fn download_sun(text: &str);
    #[wasm_bindgen(js_name=fileUrl)]
    fn file_url(path: &str) -> String;
    #[wasm_bindgen(js_name=unlinkFile)]
    fn unlink_file(path: &str);
    #[wasm_bindgen(js_name=cancelDownload)]
    fn cancel_download(id: &str);
    #[wasm_bindgen(js_name=downloadTrack)]
    fn download_track(id: &str, filename: &str, on_progress: &js_sys::Function) -> js_sys::Promise;
    #[wasm_bindgen(js_name=viewportInsets)]
    fn viewport_insets() -> String;
    #[wasm_bindgen(js_name=visualViewportInsets)]
    fn visual_viewport_insets() -> String;
    #[wasm_bindgen(js_name=onStoreFlush)]
    fn on_store_flush(callback: &js_sys::Function);
    #[wasm_bindgen(js_name=installMediaSession)]
    fn install_media_session(callback: &js_sys::Function) -> bool;
    #[wasm_bindgen(js_name=setMediaMetadata)]
    fn set_media_metadata(title: &str, artist: &str, album: &str, artwork: &str, duration: f64);
    #[wasm_bindgen(js_name=setMediaPlayback)]
    fn set_media_playback(playing: bool, position: f64, duration: f64, rate: f64);
}
#[wasm_bindgen(module = "/web/artwork-fetch.js")]
extern "C" {
    #[wasm_bindgen(js_name=fetchArtwork)]
    fn fetch_artwork(url: &str, max_bytes: u32) -> js_sys::Promise;
    #[wasm_bindgen(js_name=decodeArtwork)]
    fn decode_artwork(bytes: &js_sys::Uint8Array, max_edge: u32) -> js_sys::Promise;
}
#[path = "web/callbacks_media.rs"]
mod callbacks_media;
#[path = "web/callbacks_nav.rs"]
mod callbacks_nav;
#[path = "web/playback.rs"]
mod playback;
#[path = "web/runtime.rs"]
mod runtime;
#[path = "web/state.rs"]
mod state;

#[allow(unused_imports)]
use callbacks_media::*;
#[allow(unused_imports)]
use callbacks_nav::*;
#[allow(unused_imports)]
use playback::*;
#[allow(unused_imports)]
pub use runtime::run;
#[allow(unused_imports)]
use state::*;
