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

/// Read-only snapshot of the saved Vey account session for sibling modules
/// that only need the identity/API authorization (e.g. YouTube Music
/// connection and catalog home fetch).
#[derive(Clone, Debug, Default)]
pub(crate) struct SavedAccountSession {
    pub api: String,
    pub token: String,
    pub id: String,
    pub email: String,
    pub name: String,
}

impl SavedAccountSession {
    pub(crate) fn owner(&self) -> String {
        let id = self.id.trim();
        if !id.is_empty() {
            return id.to_string();
        }
        let email = self.email.trim();
        if !email.is_empty() {
            return email.to_string();
        }
        "vey-account".to_string()
    }

    pub(crate) fn label(&self) -> String {
        let name = self.name.trim();
        if !name.is_empty() {
            return name.to_string();
        }
        let email = self.email.trim();
        if !email.is_empty() {
            return email.to_string();
        }
        self.owner()
    }
}

pub(crate) fn saved_account_session() -> Option<SavedAccountSession> {
    let session = load_session();
    if session.token.trim().is_empty() || session.expires_at < crate::services::now_ms() {
        return None;
    }
    Some(SavedAccountSession {
        api: if session.api.trim().is_empty() {
            "https://vey.superstilist.workers.dev".to_string()
        } else {
            session.api.trim().trim_end_matches('/').to_string()
        },
        token: session.token,
        id: session.id,
        email: session.email,
        name: session.name,
    })
}

/// Fetch the Vey catalog home feed from the Worker player API. Used by the
/// native discovery controller when a connected account is active.
pub(crate) async fn fetch_catalog_home(base_url: &str, token: &str) -> Result<Value, String> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("Не вказано адресу API Vey".into());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let mut request = client.get(format!("{base}/api/home"));
    if !token.trim().is_empty() {
        request = request.bearer_auth(token.trim());
    }
    let response = request
        .send()
        .await
        .map_err(|e| format!("Помилка мережі: {}", e.without_url()))?;
    if !response.status().is_success() {
        return Err(format!("Сервер повернув {}", response.status()));
    }
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > 2 * 1024 * 1024 {
        return Err("Відповідь каталогу завелика".into());
    }
    serde_json::from_slice(&bytes).map_err(|_| "Некоректна відповідь каталогу".into())
}
