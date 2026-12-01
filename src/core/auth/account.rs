//! Vey account metadata and private audio. Credentials never enter Store/exports.
use crate::{
    services::{History, Playlist, RecommendationModel, Settings, Store, Track},
    MainWindow,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use slint::{ComponentHandle, Model};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    rc::Rc,
    time::Duration,
};
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(module = "/web/account.js")]
extern "C" {
    #[wasm_bindgen::prelude::wasm_bindgen(js_name=accountRequest)]
    fn browser_request(url: &str, method: &str, token: &str, body: &str) -> js_sys::Promise;
    #[wasm_bindgen::prelude::wasm_bindgen(js_name=accountBinaryRequest)]
    fn browser_binary_request(
        url: &str,
        method: &str,
        token: &str,
        content_type: &str,
        bytes: &js_sys::Uint8Array,
    ) -> js_sys::Promise;
    #[wasm_bindgen::prelude::wasm_bindgen(js_name=accountAvatarRequest)]
    fn browser_avatar_request(url: &str, token: &str) -> js_sys::Promise;
    #[wasm_bindgen::prelude::wasm_bindgen(js_name=pickAccountAvatar)]
    fn browser_pick_avatar() -> js_sys::Promise;
    #[wasm_bindgen::prelude::wasm_bindgen(js_name=uploadAccountFile)]
    fn browser_upload(api: &str, token: &str, path: &str) -> js_sys::Promise;
    #[wasm_bindgen::prelude::wasm_bindgen(js_name=downloadAccountFile)]
    fn browser_download(api: &str, token: &str, id: &str) -> js_sys::Promise;
    #[wasm_bindgen::prelude::wasm_bindgen(js_name=cancelAccountUpload)]
    fn browser_cancel();
    #[wasm_bindgen::prelude::wasm_bindgen(js_name=openAccountLogin)]
    fn browser_open_login(url: &str);
}
#[path = "account/catalog_sync.rs"]
mod catalog_sync;
#[path = "account/controller.rs"]
mod controller;
#[path = "account/http.rs"]
mod http;
#[cfg(test)]
#[path = "account/tests.rs"]
mod tests;
#[path = "account/transfers.rs"]
mod transfers;

pub(crate) use catalog_sync::recording_type;
#[allow(unused_imports)]
use catalog_sync::*;
pub use controller::install;
#[allow(unused_imports)]
use controller::*;
#[allow(unused_imports)]
use http::*;
pub(crate) use http::{recommendation_catalog_base, snapshot};
#[allow(unused_imports)]
use transfers::*;
