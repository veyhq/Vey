use super::*;
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Catalog {
    pub updated_at: u64,
    pub sections: Vec<Section>,
}
#[derive(Serialize, Deserialize)]
pub struct Selection {
    pub tracks: Vec<Track>,
    pub index: usize,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ArtistPage {
    pub name: String,
    pub description: String,
    pub subscribers: String,
    pub thumbnail_url: String,
    pub tracks: Vec<Track>,
    pub catalog: Catalog,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Section {
    pub key: String,
    pub title: String,
    pub subtitle: String,
    pub kind: String,
    pub items: Vec<Item>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Item {
    pub key: String,
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub artist: String,
    pub album: String,
    pub path: String,
    pub video_id: String,
    pub browse_id: String,
    pub thumbnail_url: String,
    pub duration_secs: f64,
}
impl Item {
    pub fn song(track: &Track) -> Self {
        Self {
            key: track.path.clone(),
            kind: "song".into(),
            title: track.title.clone(),
            subtitle: track.artist.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            path: track.path.clone(),
            video_id: crate::services::track_video_id(track)
                .unwrap_or_default()
                .into(),
            thumbnail_url: track.thumbnail_url.clone(),
            duration_secs: track.duration_secs,
            ..Self::default()
        }
    }
    pub fn track(&self) -> Option<Track> {
        ["song", "video"]
            .contains(&self.kind.as_str())
            .then(|| Track {
                path: self.path.clone(),
                title: self.title.clone(),
                artist: self.artist.clone(),
                album: self.album.clone(),
                video_id: crate::services::video_id(&self.video_id).then(|| self.video_id.clone()),
                clip_video_id: (self.kind == "video").then(|| self.video_id.clone()),
                thumbnail_url: self.thumbnail_url.clone(),
                duration_secs: self.duration_secs,
                catalog_metadata: None,
            })
    }
    pub(super) fn artwork_track(&self) -> Track {
        Track {
            path: self.path.clone(),
            thumbnail_url: self.thumbnail_url.clone(),
            video_id: crate::services::video_id(&self.video_id).then(|| self.video_id.clone()),
            ..Track::default()
        }
    }
    pub fn collection_tracks(&self, mut tracks: Vec<Track>) -> Vec<Track> {
        if self.kind == "album" || self.kind == "artist" {
            for track in &mut tracks {
                if self.kind == "album" && track.album.trim().is_empty() {
                    track.album = self.title.clone();
                }
                if track.artist.trim().is_empty() {
                    track.artist = if self.kind == "artist" {
                        self.title.clone()
                    } else {
                        self.artist.clone()
                    };
                }
            }
        }
        tracks
    }
    pub fn local_collection(&self, store: &Store) -> Option<Vec<Track>> {
        let tracks = store.library_tracks();
        if self.key.starts_with("local-album:") {
            return Some(
                tracks
                    .into_iter()
                    .filter(|track| {
                        crate::services::normalize_music_text(&track.album)
                            == crate::services::normalize_music_text(&self.album)
                            && crate::services::normalize_music_text(&track.artist)
                                == crate::services::normalize_music_text(&self.artist)
                    })
                    .collect(),
            );
        }
        if let Some(key) = self.key.strip_prefix("local-artist:") {
            return Some(
                tracks
                    .into_iter()
                    .filter(|track| crate::services::normalize_music_text(&track.artist) == key)
                    .collect(),
            );
        }
        None
    }
}
pub(super) fn text(value: &Value) -> String {
    value
        .get("simpleText")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            value
                .get("runs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|run| run.get("text").and_then(Value::as_str))
                .collect()
        })
}
pub(super) fn image(value: &Value) -> (String, f64) {
    fn visit(value: &Value, best: &mut (u64, String, f64)) {
        if let Some(thumbnails) = value.get("thumbnails").and_then(Value::as_array) {
            for thumb in thumbnails {
                let url = thumb.get("url").and_then(Value::as_str).unwrap_or_default();
                let width = thumb.get("width").and_then(Value::as_u64).unwrap_or(1);
                let height = thumb
                    .get("height")
                    .and_then(Value::as_u64)
                    .unwrap_or(1)
                    .max(1);
                if url.starts_with("https://") && width.saturating_mul(height) > best.0 {
                    *best = (
                        width.saturating_mul(height),
                        url.into(),
                        width as f64 / height as f64,
                    );
                }
            }
        }
        match value {
            Value::Object(map) => {
                for (key, child) in map {
                    if key != "thumbnails" {
                        visit(child, best);
                    }
                }
            }
            Value::Array(values) => {
                for child in values {
                    visit(child, best);
                }
            }
            _ => {}
        }
    }
    let mut best = (0, String::new(), 1.0);
    visit(value, &mut best);
    (best.1, best.2)
}
pub(super) fn endpoint<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    if let Some(found) = value.get(name) {
        return Some(found);
    }
    match value {
        Value::Object(map) => map.values().find_map(|child| endpoint(child, name)),
        Value::Array(values) => values.iter().find_map(|child| endpoint(child, name)),
        _ => None,
    }
}
pub(super) fn duration(value: &str) -> f64 {
    value
        .split(['•', '·'])
        .map(str::trim)
        .find_map(|part| {
            let fields: Vec<_> = part.split(':').collect();
            if !(2..=3).contains(&fields.len()) {
                return None;
            }
            fields.into_iter().try_fold(0u64, |total, field| {
                field.parse::<u64>().ok().map(|n| total * 60 + n)
            })
        })
        .unwrap_or(0) as f64
}
pub(super) fn item(value: &Value) -> Option<Item> {
    let row = value
        .get("musicTwoRowItemRenderer")
        .or_else(|| value.get("musicResponsiveListItemRenderer"))?;
    if row
        .get("musicItemRendererDisplayPolicy")
        .and_then(Value::as_str)
        == Some("MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT")
    {
        return None;
    }
    let title = row.get("title").map(text).or_else(|| {
        row.pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text")
            .map(text)
    })?;
    if title.trim().is_empty() {
        return None;
    }
    let subtitle_value = row
        .get("subtitle")
        .or_else(|| row.pointer("/flexColumns/1/musicResponsiveListItemFlexColumnRenderer/text"));
    let subtitle = subtitle_value.map(text).unwrap_or_default();
    let artist = subtitle_value
        .and_then(|v| v.get("runs"))
        .and_then(Value::as_array)
        .map(|runs| {
            runs.iter()
                .filter(|run| {
                    run.pointer("/navigationEndpoint/browseEndpoint/browseId")
                        .and_then(Value::as_str)
                        .is_some_and(|id| id.starts_with("UC"))
                })
                .filter_map(|run| run.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|artist| !artist.is_empty())
        .unwrap_or_else(|| {
            subtitle
                .split(['•', '·'])
                .next()
                .unwrap_or_default()
                .trim()
                .into()
        });
    let (thumbnail_url, ratio) = image(
        row.get("thumbnailRenderer")
            .or_else(|| row.get("thumbnail"))
            .unwrap_or(row),
    );
    let main_endpoint = row.get("navigationEndpoint").unwrap_or(&Value::Null);
    let browse = endpoint(main_endpoint, "browseEndpoint");
    let mut browse_id = browse
        .and_then(|v| v.get("browseId"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    if browse_id.is_empty() {
        if let Some(id) = endpoint(main_endpoint, "watchPlaylistEndpoint")
            .and_then(|v| v.get("playlistId"))
            .and_then(Value::as_str)
        {
            browse_id = format!("VL{id}");
        }
    }
    let page_type = browse
        .and_then(|v| {
            v.pointer(
                "/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType",
            )
        })
        .and_then(Value::as_str)
        .unwrap_or_default();
    let watch = endpoint(main_endpoint, "watchEndpoint")
        .or_else(|| endpoint(row.get("overlay").unwrap_or(&Value::Null), "watchEndpoint"));
    let video_type = watch
        .and_then(|v| v.get("videoType"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let video_id = watch
        .and_then(|v| v.get("videoId"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let kind = if !browse_id.is_empty() {
        if browse_id.starts_with("MPRE") || page_type.contains("ALBUM") {
            "album"
        } else if browse_id.starts_with("UC") || page_type.contains("ARTIST") {
            "artist"
        } else if browse_id.starts_with("VL") || page_type.contains("PLAYLIST") {
            "playlist"
        } else {
            return None;
        }
    } else if crate::services::video_id(video_id) {
        if video_type == "MUSIC_VIDEO_TYPE_OMV"
            || (ratio > 1.3
                && !matches!(
                    video_type,
                    "MUSIC_VIDEO_TYPE_ATV"
                        | "MUSIC_VIDEO_TYPE_PODCAST_EPISODE"
                        | "MUSIC_VIDEO_TYPE_UGC"
                ))
        {
            "video"
        } else {
            "song"
        }
    } else {
        return None;
    };
    let key = if browse_id.is_empty() {
        format!("yt://{video_id}")
    } else {
        format!("catalog://{browse_id}")
    };
    let duration_secs = duration(&subtitle).max(
        row.get("fixedColumns")
            .and_then(|v| v.pointer("/0/musicResponsiveListItemFixedColumnRenderer/text"))
            .map(text)
            .map(|v| duration(&v))
            .unwrap_or(0.0),
    );
    Some(Item {
        path: key.clone(),
        key,
        kind: kind.into(),
        title,
        subtitle,
        artist,
        video_id: video_id.into(),
        browse_id: browse_id.into(),
        thumbnail_url,
        duration_secs,
        ..Item::default()
    })
}
/// Preserve browse targets and media shape from the actual Home carousels.
pub fn parse(value: &Value) -> Catalog {
    fn visit(value: &Value, out: &mut Vec<Section>) {
        if out.len() >= 12 {
            return;
        }
        if let Some(shelf) = value
            .get("musicCarouselShelfRenderer")
            .or_else(|| value.get("musicShelfRenderer"))
        {
            let title = shelf
                .pointer("/header/musicCarouselShelfBasicHeaderRenderer/title")
                .or_else(|| shelf.get("title"))
                .map(text)
                .unwrap_or_default();
            let subtitle = shelf
                .pointer("/header/musicCarouselShelfBasicHeaderRenderer/strapline")
                .map(text)
                .unwrap_or_default();
            if let Some(rows) = shelf.get("contents").and_then(Value::as_array) {
                let mut groups: Vec<(String, Vec<Item>)> = Vec::new();
                let mut seen = HashSet::new();
                for entry in rows.iter().filter_map(item) {
                    if !seen.insert(entry.key.clone()) {
                        continue;
                    }
                    let index = groups
                        .iter()
                        .position(|(kind, _)| kind == &entry.kind)
                        .unwrap_or_else(|| {
                            groups.push((entry.kind.clone(), vec![]));
                            groups.len() - 1
                        });
                    if groups[index].1.len() < 10 {
                        groups[index].1.push(entry);
                    }
                }
                for (kind, items) in groups {
                    if out.len() < 8 && !items.is_empty() {
                        out.push(Section {
                            key: format!("public-{}-{kind}", out.len()),
                            title: title.clone(),
                            subtitle: subtitle.clone(),
                            kind,
                            items,
                        });
                    }
                }
            }
            return;
        }
        match value {
            Value::Object(map) => {
                for child in map.values() {
                    visit(child, out);
                }
            }
            Value::Array(values) => {
                for child in values {
                    visit(child, out);
                }
            }
            _ => {}
        }
    }
    let mut sections = vec![];
    visit(value, &mut sections);
    Catalog {
        updated_at: crate::services::now_ms(),
        sections,
    }
}
