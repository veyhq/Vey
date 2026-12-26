//! Bounded mixed-media Home feed. Account history stays local; public catalog
//! cards retain their real navigation targets instead of becoming fake songs.
use crate::{
    services::{Store, Track},
    HomeItemRow, HomeShelfRow, MainWindow,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use slint::{ComponentHandle, Model, VecModel};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::mpsc,
    time::Duration,
};

#[path = "discovery/catalog.rs"]
mod catalog;
#[path = "discovery/controller.rs"]
mod controller;
#[cfg(test)]
#[path = "discovery/tests.rs"]
mod tests;

#[allow(unused_imports)]
use catalog::*;
pub use catalog::{parse, ArtistPage, Catalog, Item, Section, Selection};
#[allow(unused_imports)]
use controller::*;
pub use controller::{compose, install, request_artist_art, sync_artist_page, update_art};
