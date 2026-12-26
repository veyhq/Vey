use super::*;
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum LibraryFilter {
    #[default]
    All,
    Local,
    Downloaded,
    Liked,
    Missing,
    Excluded,
}

impl LibraryFilter {
    pub(crate) fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Local,
            2 => Self::Downloaded,
            3 => Self::Liked,
            4 => Self::Missing,
            5 => Self::Excluded,
            _ => Self::All,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum LibrarySort {
    #[default]
    Artist,
    Title,
    Album,
    Duration,
    Source,
    RecentlyPlayed,
}

impl LibrarySort {
    pub(crate) fn from_index(index: i32) -> Self {
        match index {
            2 => Self::Album,
            3 => Self::Duration,
            4 => Self::Source,
            5 => Self::RecentlyPlayed,
            1 => Self::Title,
            _ => Self::Artist,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum LibraryCategory {
    #[default]
    Songs,
    Albums,
    Artists,
    Playlists,
    Downloads,
}

impl LibraryCategory {
    pub(crate) fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Albums,
            2 => Self::Artists,
            3 => Self::Playlists,
            4 => Self::Downloads,
            _ => Self::Songs,
        }
    }
}

/// A session-facing local album, artist, or playlist projection. It is built
/// from Store v1 data and never persisted independently.
#[derive(Debug, Clone, Default)]
pub(crate) struct LibraryCollection {
    pub kind: String,
    pub key: String,
    pub title: String,
    pub subtitle: String,
    pub tracks: Vec<Track>,
    pub track_count: usize,
    pub representative: Track,
    pub last_played: u64,
}

pub(crate) fn normalize_music_text(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub(crate) fn shuffle_tracks(mut tracks: Vec<Track>) -> Vec<Track> {
    use std::hash::{Hash, Hasher};
    let seed = now_ms();
    tracks.sort_by(|left, right| {
        let score = |track: &Track| {
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            seed.hash(&mut hash);
            track.path.hash(&mut hash);
            hash.finish()
        };
        score(left)
            .cmp(&score(right))
            .then_with(|| left.path.cmp(&right.path))
    });
    tracks
}

/// Session-only controls for the Library route. Selected keys are canonical
/// track identities, so sorting and filtering never change which rows are
/// selected.
#[derive(Debug, Default)]
pub(crate) struct LibraryViewState {
    pub query: String,
    pub filter: LibraryFilter,
    pub sort: LibrarySort,
    pub category: LibraryCategory,
    pub selected: BTreeSet<String>,
}

impl LibraryViewState {
    pub(crate) fn apply(
        &self,
        store: &Store,
        tracks: &[Track],
        mut available_locally: impl FnMut(&Track) -> bool,
    ) -> Vec<Track> {
        let query = self.query.trim().to_lowercase();
        let mut result: Vec<_> = tracks
            .iter()
            .filter(|track| {
                let local = !key_is_remote(&track.path);
                let available = available_locally(track);
                let downloaded = available
                    || store.downloads.contains_key(&track.path)
                    || store.downloads.contains_key(&store.identity_key(track));
                let matches_filter = match self.filter {
                    LibraryFilter::All => true,
                    LibraryFilter::Local => local,
                    LibraryFilter::Downloaded => downloaded,
                    LibraryFilter::Liked => store.is_liked(track),
                    LibraryFilter::Missing => local && !available,
                    LibraryFilter::Excluded => store.is_library_excluded(track),
                };
                if !matches_filter || (self.category == LibraryCategory::Downloads && !downloaded) {
                    return false;
                }
                query.is_empty()
                    || track.title.to_lowercase().contains(&query)
                    || track.artist.to_lowercase().contains(&query)
                    || track.album.to_lowercase().contains(&query)
                    || track.path.to_lowercase().contains(&query)
            })
            .cloned()
            .collect();
        if self.sort == LibrarySort::RecentlyPlayed {
            // Identity matching can scan the history and normalize metadata. Do
            // that once per row, rather than for every sort comparison.
            result.sort_by_cached_key(|track| {
                let identity = store.identity_key(track);
                let played_at = store
                    .history
                    .iter()
                    .filter(|entry| {
                        store.identity_key(&entry.track) == identity
                            || same_track_identity(&entry.track, track)
                    })
                    .map(|entry| entry.played_at)
                    .max()
                    .unwrap_or_default();
                (
                    std::cmp::Reverse(played_at),
                    track.artist.to_lowercase(),
                    track.title.to_lowercase(),
                )
            });
            return result;
        }
        result.sort_by(|left, right| {
            let text_cmp = |a: &str, b: &str| a.to_lowercase().cmp(&b.to_lowercase());
            match self.sort {
                LibrarySort::Artist => text_cmp(&left.artist, &right.artist)
                    .then_with(|| text_cmp(&left.title, &right.title)),
                LibrarySort::Title => text_cmp(&left.title, &right.title)
                    .then_with(|| text_cmp(&left.artist, &right.artist)),
                LibrarySort::Album => text_cmp(&left.album, &right.album)
                    .then_with(|| text_cmp(&left.title, &right.title)),
                LibrarySort::Duration => left
                    .duration_secs
                    .total_cmp(&right.duration_secs)
                    .then_with(|| text_cmp(&left.title, &right.title)),
                LibrarySort::Source => text_cmp(&left.path, &right.path)
                    .then_with(|| text_cmp(&left.title, &right.title)),
                LibrarySort::RecentlyPlayed => unreachable!("handled above"),
            }
        });
        result
    }

    pub(crate) fn collections(
        &self,
        store: &Store,
        tracks: &[Track],
        mut available_locally: impl FnMut(&Track) -> bool,
    ) -> Vec<LibraryCollection> {
        let query = self.query.trim().to_lowercase();
        let mut groups: Vec<LibraryCollection> = match self.category {
            LibraryCategory::Albums => {
                let mut grouped: BTreeMap<(String, String), Vec<Track>> = BTreeMap::new();
                for track in tracks {
                    let album = track.album.trim();
                    let artist = track.artist.trim();
                    if album.is_empty()
                        || artist.is_empty()
                        || artist.eq_ignore_ascii_case("unknown artist")
                    {
                        continue;
                    }
                    grouped
                        .entry((normalize_music_text(artist), normalize_music_text(album)))
                        .or_default()
                        .push(track.clone());
                }
                grouped
                    .into_iter()
                    .map(|((artist_key, album_key), mut members)| {
                        members.sort_by(|left, right| {
                            normalize_music_text(&left.title)
                                .cmp(&normalize_music_text(&right.title))
                                .then_with(|| left.path.cmp(&right.path))
                        });
                        make_library_collection(
                            store,
                            "album",
                            format!("album:{artist_key}\u{1f}{album_key}"),
                            members[0].album.trim().to_string(),
                            members[0].artist.trim().to_string(),
                            members,
                            self.sort == LibrarySort::RecentlyPlayed,
                        )
                    })
                    .collect()
            }
            LibraryCategory::Artists => {
                let mut grouped: BTreeMap<String, Vec<Track>> = BTreeMap::new();
                for track in tracks {
                    let artist = track.artist.trim();
                    let key = normalize_music_text(artist);
                    if key.is_empty() || key == "unknown artist" {
                        continue;
                    }
                    grouped.entry(key).or_default().push(track.clone());
                }
                grouped
                    .into_iter()
                    .map(|(key, members)| {
                        let title = members[0].artist.trim().to_string();
                        make_library_collection(
                            store,
                            "artist",
                            format!("artist:{key}"),
                            title,
                            String::new(),
                            members,
                            self.sort == LibrarySort::RecentlyPlayed,
                        )
                    })
                    .collect()
            }
            LibraryCategory::Playlists => store
                .playlists
                .iter()
                .map(|playlist| {
                    let members = store.playlist_tracks(&playlist.id);
                    let representative = members
                        .first()
                        .cloned()
                        .or_else(|| {
                            playlist.tracks.first().map(|key| Track {
                                path: key.clone(),
                                ..Default::default()
                            })
                        })
                        .unwrap_or_default();
                    make_library_collection(
                        store,
                        "playlist",
                        playlist.id.clone(),
                        playlist.name.clone(),
                        String::new(),
                        members,
                        self.sort == LibrarySort::RecentlyPlayed,
                    )
                    .with_representative(representative)
                    .with_track_count(playlist.tracks.len())
                })
                .collect(),
            LibraryCategory::Songs | LibraryCategory::Downloads => Vec::new(),
        };

        groups.retain(|group| {
            if !query.is_empty()
                && !group.title.to_lowercase().contains(&query)
                && !group.subtitle.to_lowercase().contains(&query)
                && !group.tracks.iter().any(|track| {
                    track.title.to_lowercase().contains(&query)
                        || track.artist.to_lowercase().contains(&query)
                        || track.album.to_lowercase().contains(&query)
                })
            {
                return false;
            }
            if self.filter == LibraryFilter::All {
                return true;
            }
            !group.tracks.is_empty()
                && group.tracks.iter().any(|track| match self.filter {
                    LibraryFilter::All => true,
                    LibraryFilter::Local => !key_is_remote(&track.path),
                    LibraryFilter::Downloaded => {
                        available_locally(track)
                            || store.downloads.contains_key(&track.path)
                            || store.downloads.contains_key(&store.identity_key(track))
                    }
                    LibraryFilter::Liked => store.is_liked(track),
                    LibraryFilter::Missing => {
                        !key_is_remote(&track.path) && !available_locally(track)
                    }
                    LibraryFilter::Excluded => store.is_library_excluded(track),
                })
        });

        groups.sort_by(|left, right| match self.sort {
            LibrarySort::RecentlyPlayed => {
                right.last_played.cmp(&left.last_played).then_with(|| {
                    normalize_music_text(&left.title).cmp(&normalize_music_text(&right.title))
                })
            }
            LibrarySort::Duration => {
                let left_duration: f64 = left.tracks.iter().map(|track| track.duration_secs).sum();
                let right_duration: f64 =
                    right.tracks.iter().map(|track| track.duration_secs).sum();
                left_duration.total_cmp(&right_duration).then_with(|| {
                    normalize_music_text(&left.title).cmp(&normalize_music_text(&right.title))
                })
            }
            LibrarySort::Source => left
                .representative
                .path
                .cmp(&right.representative.path)
                .then_with(|| {
                    normalize_music_text(&left.title).cmp(&normalize_music_text(&right.title))
                }),
            LibrarySort::Artist if self.category == LibraryCategory::Albums => {
                normalize_music_text(&left.subtitle)
                    .cmp(&normalize_music_text(&right.subtitle))
                    .then_with(|| {
                        normalize_music_text(&left.title).cmp(&normalize_music_text(&right.title))
                    })
            }
            _ => normalize_music_text(&left.title)
                .cmp(&normalize_music_text(&right.title))
                .then_with(|| {
                    normalize_music_text(&left.subtitle).cmp(&normalize_music_text(&right.subtitle))
                }),
        });
        groups
    }
}

impl LibraryCollection {
    fn with_representative(mut self, representative: Track) -> Self {
        self.representative = representative;
        self
    }

    fn with_track_count(mut self, track_count: usize) -> Self {
        self.track_count = track_count;
        self
    }
}

pub(super) fn make_library_collection(
    store: &Store,
    kind: &str,
    key: String,
    title: String,
    subtitle: String,
    tracks: Vec<Track>,
    include_last_played: bool,
) -> LibraryCollection {
    let last_played = if include_last_played {
        tracks
            .iter()
            .flat_map(|track| {
                store
                    .history
                    .iter()
                    .filter(move |entry| same_track_identity(&entry.track, track))
                    .map(|entry| entry.played_at)
            })
            .max()
            .unwrap_or_default()
    } else {
        0
    };
    LibraryCollection {
        kind: kind.into(),
        key,
        title,
        subtitle,
        representative: tracks.first().cloned().unwrap_or_default(),
        track_count: tracks.len(),
        tracks,
        last_played,
    }
}
#[derive(Debug, Default)]
pub struct Queue {
    pub tracks: Vec<Track>,
    pub index: Option<usize>,
    pub shuffle: bool,
    pub repeat: String,
    step: usize,
}
impl Queue {
    pub fn select(&mut self, tracks: Vec<Track>, index: usize) -> Option<Track> {
        if index >= tracks.len() {
            return None;
        }
        self.tracks = tracks;
        self.index = Some(index);
        self.tracks.get(index).cloned()
    }
    pub fn append(&mut self, tracks: impl IntoIterator<Item = Track>) {
        self.tracks.extend(tracks);
    }
    pub fn insert_next(&mut self, tracks: impl IntoIterator<Item = Track>) {
        let items: Vec<_> = tracks.into_iter().collect();
        if items.is_empty() {
            return;
        }
        let insertion = self.index.map_or(0, |current| {
            current.saturating_add(1).min(self.tracks.len())
        });
        self.tracks.splice(insertion..insertion, items);
    }
    pub fn remove(&mut self, index: usize) -> Option<Track> {
        if index >= self.tracks.len() || Some(index) == self.index {
            return None;
        }
        let removed = self.tracks.remove(index);
        if let Some(current) = self.index.as_mut() {
            if index < *current {
                *current -= 1;
            }
        }
        Some(removed)
    }
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        if from >= self.tracks.len() || to >= self.tracks.len() || from == to {
            return false;
        }
        let track = self.tracks.remove(from);
        self.tracks.insert(to, track);
        if let Some(current) = self.index.as_mut() {
            *current = if *current == from {
                to
            } else if from < *current && to >= *current {
                *current - 1
            } else if from > *current && to <= *current {
                *current + 1
            } else {
                *current
            };
        }
        true
    }
    pub fn clear(&mut self) {
        self.tracks.clear();
        self.index = None;
        self.step = 0;
    }
    pub fn advance(&mut self, backwards: bool, automatic: bool) -> Option<Track> {
        let n = self.tracks.len();
        let current = self.index?;
        if n == 0 {
            return None;
        }
        let next = if automatic && self.repeat == "one" {
            current
        } else if backwards {
            if current == 0 {
                n - 1
            } else {
                current - 1
            }
        } else if self.shuffle && n > 1 {
            self.step = self.step.wrapping_add(1);
            (current + 1 + (now_ms() as usize ^ self.step) % (n - 1)) % n
        } else if current + 1 < n {
            current + 1
        } else if !automatic || self.repeat == "all" {
            0
        } else {
            return None;
        };
        self.index = Some(next);
        self.tracks.get(next).cloned()
    }
}
