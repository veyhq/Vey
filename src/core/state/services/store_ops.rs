use super::*;
impl Store {
    pub(super) fn lyrics_choice_key(&self, track: &Track) -> String {
        if let Some(id) = &track.video_id {
            return format!("yt://{id}");
        }
        self.downloads
            .iter()
            .find(|(_, p)| normalize_path(p) == normalize_path(&track.path))
            .map(|(key, _)| key.clone())
            .unwrap_or_else(|| track.path.clone())
    }
    pub fn remember_lyrics_choice(
        &mut self,
        track: &Track,
        alt: &crate::lyrics::LyricsAlternative,
    ) {
        let key = self.lyrics_choice_key(track);
        self.lyrics_choices.insert(
            key,
            LyricsChoice {
                provider: alt.provider.clone(),
                format: alt.format.clone(),
                sync_type: alt.sync_type,
                fingerprint: lyrics_fingerprint(alt),
            },
        );
    }
    pub fn preferred_lyrics_index(
        &self,
        track: &Track,
        alts: &[crate::lyrics::LyricsAlternative],
    ) -> usize {
        let Some(choice) = self.lyrics_choices.get(&self.lyrics_choice_key(track)) else {
            return 0;
        };
        alts.iter()
            .position(|alt| lyrics_fingerprint(alt) == choice.fingerprint)
            .or_else(|| {
                alts.iter().position(|alt| {
                    alt.provider.eq_ignore_ascii_case(&choice.provider)
                        && alt.format.eq_ignore_ascii_case(&choice.format)
                        && alt.sync_type == choice.sync_type
                })
            })
            .or_else(|| {
                alts.iter()
                    .position(|alt| alt.provider.eq_ignore_ascii_case(&choice.provider))
            })
            .unwrap_or(0)
    }
    pub fn lyrics_request_provider(&self, track: &Track) -> String {
        // A saved song choice takes precedence over the default provider filter.
        if self
            .lyrics_choices
            .contains_key(&self.lyrics_choice_key(track))
        {
            "auto".into()
        } else {
            self.settings.lyrics_provider.clone()
        }
    }
    pub fn remember(&mut self, track: Track) {
        self.remember_all(std::iter::once(track));
    }
    /// Merge scan/search batches by path or stable track identity, keeping the
    /// first-seen order and preferring a playable local path over a stream URL.
    pub fn remember_all(&mut self, tracks: impl IntoIterator<Item = Track>) {
        self.tracks =
            deduplicate_tracks(std::mem::take(&mut self.tracks).into_iter().chain(tracks));
    }
    /// Public identity shared by a local file and its streamed counterpart.
    /// Likes, playlists and account sync use it so the same song keeps one key
    /// across devices, while an unidentifiable local file keeps its own path.
    pub fn identity_key(&self, track: &Track) -> String {
        if let Some(id) = track_video_id(track) {
            return format!("yt://{id}");
        }
        if key_is_remote(&track.path) {
            return track.path.clone();
        }
        let local = normalize_path(&track.path);
        self.downloads
            .iter()
            .find(|(key, path)| key_is_remote(key) && normalize_path(path) == local)
            .map(|(key, _)| key.clone())
            .unwrap_or_else(|| track.path.clone())
    }
    pub fn is_library_excluded(&self, track: &Track) -> bool {
        self.library_excluded.contains(&track.path)
            || self.library_excluded.contains(&self.identity_key(track))
    }
    pub fn set_library_excluded(&mut self, track: &Track, excluded: bool) {
        let key = self.identity_key(track);
        if excluded {
            self.library_excluded.insert(key);
        } else {
            self.library_excluded.remove(&key);
            self.library_excluded.remove(&track.path);
        }
    }
    /// Relink a local file path while retaining every saved collection and
    /// playback reference that points at the old path.
    pub fn relink_local_path(&mut self, old_path: &str, replacement: Track) -> bool {
        let old_normalized = normalize_path(old_path);
        let Some(index) = self.tracks.iter().position(|track| {
            track.path == old_path || normalize_path(&track.path) == old_normalized
        }) else {
            return false;
        };
        if key_is_remote(&replacement.path) || replacement.path.trim().is_empty() {
            return false;
        }
        let old = self.tracks[index].clone();
        let old_key = self.identity_key(&old);
        let new_key = track_video_id(&replacement)
            .map(|id| format!("yt://{id}"))
            .or_else(|| key_is_remote(&old_key).then(|| old_key.clone()))
            .unwrap_or_else(|| replacement.path.clone());
        self.tracks[index] = replacement.clone();
        let replace_key = |key: &str| {
            if key == old_key
                || key == old_path
                || (!key_is_remote(key) && normalize_path(key) == old_normalized)
            {
                new_key.clone()
            } else {
                key.to_owned()
            }
        };
        self.likes = self.likes.iter().map(|key| replace_key(key)).collect();
        for playlist in &mut self.playlists {
            for key in &mut playlist.tracks {
                *key = replace_key(key);
            }
        }
        for entry in &mut self.history {
            if entry.track.path == old_path || normalize_path(&entry.track.path) == old_normalized {
                entry.track = replacement.clone();
            }
        }
        for path in self.downloads.values_mut() {
            if path == old_path || normalize_path(path) == old_normalized {
                *path = replacement.path.clone();
            }
        }
        if key_is_remote(&old_key) {
            self.downloads
                .insert(old_key.clone(), replacement.path.clone());
        }
        self.offsets = std::mem::take(&mut self.offsets)
            .into_iter()
            .map(|(key, value)| (replace_key(&key), value))
            .collect();
        self.lyrics_choices = std::mem::take(&mut self.lyrics_choices)
            .into_iter()
            .map(|(key, value)| (replace_key(&key), value))
            .collect();
        self.lyrics_cache = std::mem::take(&mut self.lyrics_cache)
            .into_iter()
            .map(|(key, value)| (replace_key(&key), value))
            .collect();
        self.lyrics_enrichment = std::mem::take(&mut self.lyrics_enrichment)
            .into_iter()
            .map(|(key, value)| (replace_key(&key), value))
            .collect();
        self.library_excluded = self
            .library_excluded
            .iter()
            .map(|key| replace_key(key))
            .collect();
        self.refresh_recommendation_signals();
        true
    }
    pub fn is_liked(&self, track: &Track) -> bool {
        if self.likes.contains(&track.path) {
            return true;
        }
        let key = self.identity_key(track);
        if self.likes.contains(&key) {
            return true;
        }
        self.downloads
            .get(&key)
            .is_some_and(|local| self.likes.contains(local))
    }
    pub fn toggle_like_track(&mut self, track: &Track) {
        let key = self.identity_key(track);
        self.toggle_like(&key);
        self.recommendations.disliked_tracks.remove(&key);
        self.refresh_recommendation_signals();
    }
    /// Rewrite local paths in saved identities to their YouTube Music key once
    /// the file tags or download map reveal it. Run after every scan/restore.
    pub fn migrate_identities(&mut self) {
        let mut ids: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        for track in &self.tracks {
            if let Some(id) = track_video_id(track) {
                ids.entry(normalize_path(&track.path))
                    .or_insert_with(|| format!("yt://{id}"));
            }
        }
        for (key, path) in &self.downloads {
            if key_is_remote(key) {
                ids.entry(normalize_path(path))
                    .or_insert_with(|| key.clone());
            }
        }
        let resolve = |key: &str| {
            (!key_is_remote(key))
                .then(|| ids.get(&normalize_path(key)).cloned())
                .flatten()
        };
        self.likes = self
            .likes
            .iter()
            .map(|key| resolve(key).unwrap_or_else(|| key.clone()))
            .collect();
        for playlist in &mut self.playlists {
            playlist.tracks = playlist
                .tracks
                .iter()
                .map(|key| resolve(key).unwrap_or_else(|| key.clone()))
                .collect();
        }
        let offsets = std::mem::take(&mut self.offsets);
        self.offsets = offsets
            .into_iter()
            .map(|(key, value)| (resolve(&key).unwrap_or(key), value))
            .collect();
        let choices = std::mem::take(&mut self.lyrics_choices);
        self.lyrics_choices = choices
            .into_iter()
            .map(|(key, value)| (resolve(&key).unwrap_or(key), value))
            .collect();
        self.recommendations.disliked_tracks = self
            .recommendations
            .disliked_tracks
            .iter()
            .map(|key| resolve(key).unwrap_or_else(|| key.clone()))
            .collect();
        self.library_excluded = self
            .library_excluded
            .iter()
            .map(|key| resolve(key).unwrap_or_else(|| key.clone()))
            .collect();
        for entry in &mut self.history {
            if let Some(id_key) = resolve(&entry.track.path) {
                if let Some(vid) = id_key.strip_prefix("yt://") {
                    if track_video_id(&entry.track).is_none() {
                        entry.track.video_id = Some(vid.to_owned());
                    }
                }
            }
        }
        self.deduplicate_history_entries(false);
        self.refresh_recommendation_signals();
    }
    pub fn deduplicate_history(&mut self) {
        self.deduplicate_history_entries(false);
    }
    pub fn deduplicate_history_entries(&mut self, max_counts: bool) {
        let entries = std::mem::take(&mut self.history);
        let mut merged = Vec::<History>::new();
        for entry in entries {
            let key = self.identity_key(&entry.track);
            let matched = merged.iter().position(|existing| {
                self.identity_key(&existing.track) == key
                    || same_track_identity(&existing.track, &entry.track)
            });
            if let Some(index) = matched {
                let target = &mut merged[index];
                target.played_at = target.played_at.max(entry.played_at);
                if max_counts {
                    target.play_count = target.play_count.max(entry.play_count);
                    target.completion_count = target.completion_count.max(entry.completion_count);
                    target.skip_count = target.skip_count.max(entry.skip_count);
                } else {
                    target.play_count = target.play_count.saturating_add(entry.play_count);
                    target.completion_count = target
                        .completion_count
                        .saturating_add(entry.completion_count);
                    target.skip_count = target.skip_count.saturating_add(entry.skip_count);
                }
                merge_track_metadata(&mut target.track, entry.track);
            } else {
                merged.push(entry);
            }
        }
        merged.sort_by(|a, b| b.played_at.cmp(&a.played_at));
        merged.truncate(100);
        self.history = merged;
    }
    /// The library list: scanned local files plus saved remote songs. Search
    /// results, stream-cache entries and remote duplicates of local files stay
    /// out, so a synced account cannot inflate the library count.
    pub fn library_tracks(&self) -> Vec<Track> {
        let saved: HashSet<&str> = self
            .playlists
            .iter()
            .flat_map(|p| p.tracks.iter().map(String::as_str))
            .chain(self.likes.iter().map(String::as_str))
            .collect();
        // Scanning maintains local track membership and prunes missing
        // downloads on a worker. Never hit the filesystem while projecting
        // a library page: a disconnected drive can block the UI for seconds.
        let local_paths: HashSet<String> = self
            .tracks
            .iter()
            .filter(|track| !key_is_remote(&track.path))
            .map(|track| normalize_path(&track.path))
            .collect();
        let mut downloaded: HashSet<&str> = self
            .downloads
            .iter()
            .filter(|(_, path)| local_paths.contains(&normalize_path(path)))
            .filter_map(|(key, _)| key.strip_prefix("yt://"))
            .collect();
        downloaded.extend(
            self.tracks
                .iter()
                .filter(|track| !key_is_remote(&track.path))
                .filter_map(track_video_id),
        );
        let local = self
            .tracks
            .iter()
            .filter(|track| !key_is_remote(&track.path) && !self.is_library_excluded(track))
            .cloned();
        let remote = self
            .tracks
            .iter()
            .filter(|track| {
                track.path.strip_prefix("yt://").is_some_and(|id| {
                    saved.contains(track.path.as_str())
                        && !downloaded.contains(id)
                        && !self.is_library_excluded(track)
                })
            })
            .cloned();
        deduplicate_tracks(local.chain(remote))
    }
    pub fn excluded_library_tracks(&self) -> Vec<Track> {
        deduplicate_tracks(
            self.tracks
                .iter()
                .filter(|track| self.is_library_excluded(track))
                .cloned(),
        )
    }
    /// Resolve in playlist order, including repeats; ignore missing references.
    pub fn playlist_tracks(&self, id: &str) -> Vec<Track> {
        let Some(playlist) = self.playlists.iter().find(|p| p.id == id) else {
            return vec![];
        };
        let mut tracks = std::collections::HashMap::with_capacity(self.tracks.len() * 2);
        for track in &self.tracks {
            tracks.entry(track.path.clone()).or_insert(track);
            tracks.entry(self.identity_key(track)).or_insert(track);
        }
        playlist
            .tracks
            .iter()
            .filter_map(|path| tracks.get(path.as_str()))
            .map(|track| (*track).clone())
            .collect()
    }
    pub fn record(&mut self, track: &Track) {
        self.remember(track.clone());
        let key = self.identity_key(track);
        let mut matched_indices = Vec::new();
        for (index, entry) in self.history.iter().enumerate() {
            if self.identity_key(&entry.track) == key || same_track_identity(&entry.track, track) {
                matched_indices.push(index);
            }
        }
        let mut merged_track = track.clone();
        let mut play_count = 1u32;
        let mut completion_count = 0u32;
        let mut skip_count = 0u32;
        for index in matched_indices.into_iter().rev() {
            let entry = self.history.remove(index);
            play_count = play_count.saturating_add(entry.play_count);
            completion_count = completion_count.saturating_add(entry.completion_count);
            skip_count = skip_count.saturating_add(entry.skip_count);
            let mut existing = entry.track;
            merge_track_metadata(&mut existing, merged_track);
            merged_track = existing;
        }
        self.history.insert(
            0,
            History {
                track: merged_track,
                played_at: now_ms(),
                play_count,
                completion_count,
                skip_count,
            },
        );
        self.history.truncate(100);
        self.refresh_recommendation_signals();
    }
    pub(super) fn history_index(&self, track: &Track) -> Option<usize> {
        let key = self.identity_key(track);
        if let Some(index) = self
            .history
            .iter()
            .position(|entry| self.identity_key(&entry.track) == key)
        {
            return Some(index);
        }
        if let Some(id) = track_video_id(track) {
            if let Some(index) = self
                .history
                .iter()
                .position(|entry| track_video_id(&entry.track) == Some(id))
            {
                return Some(index);
            }
        }
        let candidates: Vec<_> = self
            .history
            .iter()
            .enumerate()
            .filter(|(_, entry)| same_track_metadata(&entry.track, track))
            .map(|(index, _)| index)
            .collect();
        (candidates.len() == 1).then(|| candidates[0])
    }
    pub fn record_completion(&mut self, track: &Track) {
        if let Some(index) = self.history_index(track) {
            self.history[index].completion_count =
                self.history[index].completion_count.saturating_add(1);
            self.history[index].played_at = now_ms();
        }
        self.refresh_recommendation_signals();
    }
    pub fn record_skip(&mut self, track: &Track) {
        if let Some(index) = self.history_index(track) {
            self.history[index].skip_count = self.history[index].skip_count.saturating_add(1);
        }
        self.refresh_recommendation_signals();
    }
    pub fn record_skip_if_early(&mut self, track: &Track, position_secs: f64, duration_secs: f64) {
        if duration_secs.is_finite()
            && duration_secs >= 15.0
            && position_secs.is_finite()
            && position_secs >= 0.0
            && position_secs / duration_secs < 0.6
        {
            self.record_skip(track);
        }
    }
    pub fn is_disliked(&self, track: &Track) -> bool {
        self.recommendations
            .disliked_tracks
            .contains(&self.identity_key(track))
    }
    pub fn toggle_dislike_track(&mut self, track: &Track) {
        let key = self.identity_key(track);
        if !self.recommendations.disliked_tracks.remove(&key) {
            self.likes.remove(&key);
            self.recommendations.disliked_tracks.insert(key);
        }
        self.refresh_recommendation_signals();
    }
    /// Rebuild bounded private ranking signals from listening and library
    /// activity. Account serialization strips non-portable local path keys.
    pub fn refresh_recommendation_signals(&mut self) {
        let now = now_ms();
        let w = self.recommendations.weights.sanitized();
        let mut track_weights = std::collections::HashMap::<String, i16>::new();
        let mut artist_weights = std::collections::HashMap::<String, i16>::new();
        for entry in &self.history {
            let age_days = now.saturating_sub(entry.played_at) / 86_400_000;
            let recent = 5.0_f32.min((5u64.saturating_sub(age_days.min(5))) as f32);
            let frequency = entry.play_count.min(12) as f32;
            let completion = entry.completion_count.min(8) as f32;
            let skips = entry.skip_count.min(8) as f32;
            let raw = frequency * w.play + completion * w.completion + recent * w.recency
                - skips * w.skip
                + w.bias * 2.0;
            let score = (raw.round() as i16).clamp(-24, 24);
            *track_weights
                .entry(self.identity_key(&entry.track))
                .or_default() += score;
            let artist = normalized_track_text(&entry.track.artist);
            if !artist.is_empty() {
                *artist_weights.entry(artist).or_default() += score;
            }
        }
        let like_boost = (w.like.round() as i16).clamp(0, 24);
        let like_artist = ((w.like * 0.5).round() as i16).clamp(0, 12);
        for key in &self.likes {
            *track_weights.entry(key.clone()).or_default() += like_boost;
            if let Some(track) = self
                .tracks
                .iter()
                .find(|track| self.identity_key(track) == *key)
            {
                let artist = normalized_track_text(&track.artist);
                if !artist.is_empty() {
                    *artist_weights.entry(artist).or_default() += like_artist;
                }
            }
        }
        for playlist in &self.playlists {
            for key in &playlist.tracks {
                *track_weights.entry(key.clone()).or_default() += 2;
            }
        }
        let dislike_penalty = (w.dislike.round() as i16).clamp(0, 30);
        for key in &self.recommendations.disliked_tracks {
            *track_weights.entry(key.clone()).or_default() -= dislike_penalty;
        }
        for (key, boost) in &self.recommendations.server_track_boosts {
            *track_weights.entry(key.clone()).or_default() += *boost;
        }
        for (artist, boost) in &self.recommendations.server_artist_boosts {
            *artist_weights.entry(artist.clone()).or_default() += *boost;
        }
        let bounded = |values: std::collections::HashMap<String, i16>, limit: usize| {
            let mut values: Vec<_> = values.into_iter().collect();
            values.sort_by(|a, b| {
                b.1.unsigned_abs()
                    .cmp(&a.1.unsigned_abs())
                    .then_with(|| a.0.cmp(&b.0))
            });
            values.truncate(limit);
            values
                .into_iter()
                .map(|(key, value)| (key, value.clamp(-100, 100)))
                .collect()
        };
        self.recommendations.track_weights = bounded(track_weights, 1000);
        self.recommendations.artist_weights = bounded(artist_weights, 500);
        self.recommendations.profile_updated_at = now;
    }
    pub fn cached_lyrics(&self, path: &str) -> Option<Vec<crate::lyrics::LyricsAlternative>> {
        let c = self.lyrics_cache.get(path)?;
        ((c.parser_version == 5 || c.alternatives.iter().all(|a| a.provider == "Власні слова"))
            && now_ms().saturating_sub(c.saved_at) < 30 * 24 * 3600 * 1000)
            .then(|| c.alternatives.clone())
    }
    pub fn cache_lyrics(
        &mut self,
        path: String,
        alternatives: Vec<crate::lyrics::LyricsAlternative>,
    ) {
        self.lyrics_cache.insert(
            path,
            std::sync::Arc::new(CachedLyrics {
                parser_version: 5,
                saved_at: now_ms(),
                alternatives,
            }),
        );
    }
    pub fn offset_for(&self, track: &Track) -> i64 {
        let key = self.identity_key(track);
        let video = track.video_id.as_ref().map(|id| format!("vid:{id}"));
        let tag = format!(
            "tag:{}|{}",
            track.artist.trim().to_lowercase(),
            track.title.trim().to_lowercase()
        );
        self.offsets
            .get(&track.path)
            .or_else(|| self.offsets.get(&key))
            .or_else(|| video.as_ref().and_then(|v| self.offsets.get(v)))
            .or_else(|| self.offsets.get(&tag))
            .copied()
            .unwrap_or(0)
    }
    pub fn toggle_like(&mut self, path: &str) {
        if !self.likes.remove(path) {
            self.likes.insert(path.into());
        }
    }
    pub fn create_playlist(&mut self, name: &str) -> Option<String> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let id = format!("local-{}-{}", now_ms(), self.playlists.len());
        self.playlists.push(Playlist {
            id: id.clone(),
            name: name.into(),
            tracks: vec![],
            updated_at: now_ms(),
            is_public: true,
            ..Default::default()
        });
        Some(id)
    }
    pub fn playlist_add(&mut self, id: &str, path: &str) {
        let mut changed = false;
        if let Some(p) = self.playlists.iter_mut().find(|p| p.id == id) {
            p.tracks.push(path.into());
            p.updated_at = now_ms();
            changed = true;
        }
        if changed {
            self.refresh_recommendation_signals();
        }
    }
    /// Add by public identity so a local file and its streamed counterpart do
    /// not become two rows, and the entry can sync to another device.
    pub fn playlist_add_track(&mut self, id: &str, track: &Track) {
        let key = self.identity_key(track);
        let mut changed = false;
        if let Some(p) = self.playlists.iter_mut().find(|p| p.id == id) {
            p.tracks.push(key);
            p.updated_at = now_ms();
            changed = true;
        }
        if changed {
            self.refresh_recommendation_signals();
        }
    }
    pub fn rename_playlist(&mut self, id: &str, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let Some(playlist) = self.playlists.iter_mut().find(|playlist| playlist.id == id) else {
            return false;
        };
        playlist.name = name.to_owned();
        playlist.updated_at = now_ms();
        true
    }
    pub fn move_playlist_track(&mut self, id: &str, from: usize, to: usize) -> bool {
        let Some(playlist) = self.playlists.iter_mut().find(|playlist| playlist.id == id) else {
            return false;
        };
        if from >= playlist.tracks.len() || to >= playlist.tracks.len() || from == to {
            return false;
        }
        let track = playlist.tracks.remove(from);
        playlist.tracks.insert(to, track);
        playlist.updated_at = now_ms();
        true
    }
    /// Import an explicitly exported localStorage object, once. Values may be JSON strings.
    /// An allowlist prevents credentials, Google sessions, JWTs and challenge tokens entering the store.
    pub fn migrate(&mut self, raw: &str) -> Result<usize, String> {
        if self.migrated {
            return Err("Дані вже перенесено".into());
        }
        let object: BTreeMap<String, Value> =
            serde_json::from_str(raw).map_err(|e| e.to_string())?;
        let mut count = 0;
        for (key, value) in object {
            let allowed = [
                "pvf:liked",
                "pvf:playlists",
                "pvf:library-sources",
                "pvf:folders",
                "pvf:listen-history:v1",
                "pvf:lyrics-provider",
                "pvf:ui-font",
                "pvf:ui-theme",
                "pvf:auto-download-ytm",
                "pvf:auto-stream-ytm",
                "vey.artMode",
                "pvf:lyrics:custom-themes",
                "pvf:lyrics-theme",
                "pvf:lyrics:theme",
            ];
            if !(allowed.contains(&key.as_str())
                || key.starts_with("pvf:lyrics:offset:")
                || key.starts_with("pvf:lyrics:cache:")
                || key.starts_with("pvf:lyrics:video:")
                || key.starts_with("pvf:lyrics:v1:"))
            {
                continue;
            }
            let decoded = value
                .as_str()
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .unwrap_or(value);
            match key.as_str() {
                "pvf:liked" => {
                    if let Ok(v) = serde_json::from_value(decoded.clone()) {
                        self.likes = v;
                    }
                }
                "pvf:library-sources" => {
                    if let Ok(v) = serde_json::from_value(decoded.clone()) {
                        self.sources = normalize_sources(v);
                    }
                }
                "pvf:folders" if self.sources.is_empty() => {
                    if let Some(v) = decoded.as_array() {
                        self.sources = normalize_sources(
                            v.iter()
                                .filter_map(Value::as_str)
                                .enumerate()
                                .map(|(i, p)| Source {
                                    id: format!("migrated-{i}"),
                                    kind: "folder".into(),
                                    path: p.into(),
                                })
                                .collect(),
                        );
                    }
                }
                "pvf:listen-history:v1" => {
                    if let Ok(v) = serde_json::from_value::<Vec<History>>(decoded.clone()) {
                        self.history = v.into_iter().take(100).collect();
                    }
                }
                "pvf:playlists" => {
                    if let Some(items) = decoded.as_array() {
                        self.playlists = items
                            .iter()
                            .filter_map(|p| {
                                let name = p.get("name").and_then(Value::as_str)?;
                                let tracks = p
                                    .get("tracks")
                                    .and_then(Value::as_array)
                                    .map(|ts| {
                                        ts.iter()
                                            .filter_map(|t| {
                                                t.as_str().or_else(|| {
                                                    t.get("path").and_then(Value::as_str)
                                                })
                                            })
                                            .map(str::to_string)
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                Some(Playlist {
                                    id: p.get("id").and_then(Value::as_str).unwrap_or(name).into(),
                                    name: name.into(),
                                    tracks,
                                    ..Default::default()
                                })
                            })
                            .collect();
                    }
                }
                "vey.artMode" => {
                    self.settings.art_mode = decoded.as_str().unwrap_or("cover").into()
                }
                "vey.videoQuality" => {
                    self.settings.video_quality = decoded.as_str().unwrap_or("auto").into()
                }
                "pvf:lyrics-provider" => {
                    self.settings.lyrics_provider = decoded.as_str().unwrap_or("auto").into()
                }
                _ => {
                    if let Some(track) = key.strip_prefix("pvf:lyrics:offset:") {
                        if let Some(ms) = decoded
                            .as_i64()
                            .or_else(|| decoded.as_str().and_then(|s| s.parse().ok()))
                        {
                            self.offsets.insert(track.into(), ms.clamp(-60000, 60000));
                        }
                    }
                }
            }
            self.legacy.insert(key, decoded);
            count += 1;
        }
        let history = self
            .history
            .iter()
            .map(|h| h.track.clone())
            .collect::<Vec<_>>();
        self.remember_all(history);
        self.migrated = true;
        Ok(count)
    }
}
