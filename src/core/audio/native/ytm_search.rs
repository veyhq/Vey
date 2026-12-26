use super::*;
/// Normalize a title for fuzzy song↔video matching.
///
/// YouTube's two shelves spell the same track differently — the Songs row is
/// usually the bare title while the video adds "(Official Video)", "HD",
/// "Lyrics", "Remix" or a channel suffix. Fold case, strip accents where they
/// are decomposed, drop punctuation and collapse whitespace so both sides land
/// on the same key. Cyrillic passes through unchanged apart from case and
/// punctuation, which is what we need for the localized catalogue.
pub(super) fn ytm_match_key(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    for ch in title.chars() {
        if ch.is_alphanumeric() {
            for lowered in ch.to_lowercase() {
                out.push(lowered);
            }
        } else if ch.is_whitespace() {
            out.push(' ');
        }
        // Everything else (punctuation, decoration) is a separator we drop.
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Strip the trailing decorations YouTube bolts onto video titles so a fuzzy
/// match isn't defeated by a single "official video" suffix.
pub(super) fn ytm_base_title(title: &str) -> String {
    const NOISE: &[&str] = &[
        "official video",
        "official music video",
        "official audio",
        "official lyric video",
        "official visualizer",
        "music video",
        "lyric video",
        "lyrics video",
        "visualizer",
        "official",
        "video",
        "audio",
        "lyrics",
        "lyric",
        "hd",
        "hq",
        "4k",
        "mv",
        "m/v",
        "remastered",
        "remaster",
        "explicit",
        "full album",
        "full song",
        "with lyrics",
    ];
    let mut key = ytm_match_key(title);
    // Longest phrases first so "official music video" wins over "official".
    let mut sorted: Vec<&str> = NOISE.to_vec();
    sorted.sort_by_key(|phrase| std::cmp::Reverse(phrase.len()));
    for phrase in sorted {
        loop {
            let Some(found) = key.find(phrase) else { break };
            // Strip only whole-word occurrences. Without this, "videography"
            // loses its prefix to the noise word "video" and can no longer match
            // a song actually titled "Videography".
            let end = found + phrase.len();
            let bytes = key.as_bytes();
            let starts_word = found == 0 || bytes[found - 1] == b' ';
            let ends_word = end == key.len() || bytes[end] == b' ';
            if !(starts_word && ends_word) {
                break;
            }
            let mut next = String::with_capacity(key.len());
            next.push_str(&key[..found]);
            next.push(' ');
            next.push_str(key[end..].trim_start());
            key = next.split_whitespace().collect::<Vec<_>>().join(" ");
        }
    }
    key
}

/// Attach a music video to every song that has one, the way the web client's
/// results imply.
///
/// A song row and its music video are different uploads: the Songs shelf
/// usually hands back an audio-only id (`MUSIC_VIDEO_TYPE_ATV`) while the
/// Videos shelf, which the same search already returns, holds the official
/// video. Matching them by title means the clip view can play a real video for
/// essentially every track instead of showing a static frame.
///
/// Only pairs a song whose own id is audio-only, and only when nothing better
/// was matched. A song that is already a video keeps its own id, and a song
/// with no counterpart is left without a clip so the UI can hide the control.
pub(super) fn pair_song_clips(songs: &mut [YtmSong]) -> usize {
    // Index the playable videos by bare title, then by full normalized title.
    let mut by_base: std::collections::HashMap<String, Vec<usize>> =
        std::collections::HashMap::new();
    let mut by_full: std::collections::HashMap<String, Vec<usize>> =
        std::collections::HashMap::new();
    for (index, song) in songs.iter().enumerate() {
        // Only rows from the Videos shelf can lend a clip, and never a row that
        // has already been paired.
        if song.kind != "video"
            || !song.has_video
            || song.video_id.is_empty()
            || !song.clip_video_id.is_empty()
        {
            continue;
        }
        let full = ytm_match_key(&song.title);
        let base = ytm_base_title(&song.title);
        if base.is_empty() {
            continue;
        }
        // Keep relevance order, but allow a later same-title result from the
        // right artist when the first hit is an unrelated performer.
        by_base.entry(base).or_default().push(index);
        by_full.entry(full).or_default().push(index);
    }

    let mut paired = 0usize;
    let mut used_videos = std::collections::HashSet::new();
    for index in 0..songs.len() {
        if songs[index].kind != "song" || songs[index].has_video {
            continue; // only audio song rows can receive an attached clip
        }
        if songs[index].video_id.is_empty() {
            continue;
        }
        let base = ytm_base_title(&songs[index].title);
        let full = ytm_match_key(&songs[index].title);
        // Exact bare-title match first, then a looser full-title match.
        let candidate = by_base
            .get(&base)
            .into_iter()
            .chain(by_full.get(&full))
            .flat_map(|indices| indices.iter().copied())
            .find(|candidate| {
                *candidate != index
                    && !songs[*candidate].video_id.is_empty()
                    && songs[*candidate].video_id != songs[index].video_id
                    && !used_videos.contains(&songs[*candidate].video_id)
                    && ytm_artists_compatible(&songs[index].artist, &songs[*candidate].artist)
            });
        let Some(candidate) = candidate else { continue };
        let clip_id = songs[candidate].video_id.clone();
        if clip_id.is_empty() || clip_id == songs[index].video_id {
            continue;
        }
        // Re-point the still at the paired video, which is a real frame rather
        // than the song's static cover.
        let still = format!("https://i.ytimg.com/vi/{clip_id}/maxresdefault.jpg");
        used_videos.insert(clip_id.clone());
        songs[index].clip_video_id = clip_id;
        songs[index].has_video = true;
        songs[index].clip_url = still;
        paired += 1;
    }
    paired
}

/// Don't attach a same-title clip from a different performer. Some YouTube
/// shelves return covers and unrelated songs under common titles.
pub(super) fn ytm_artists_compatible(song_artist: &str, video_artist: &str) -> bool {
    let song_artist = ytm_match_key(song_artist);
    let video_artist = ytm_match_key(video_artist);
    song_artist.is_empty()
        || video_artist.is_empty()
        || song_artist == video_artist
        || song_artist.contains(&video_artist)
        || video_artist.contains(&song_artist)
}

/// Whether a video found by a targeted follow-up search is an acceptable clip
/// for a song.
///
/// The follow-up query already targets the track (`artist title official
/// video`), so this is a guard rather than a ranking: reject non-videos,
/// the song's own id, and titles that share nothing with the song once both
/// sides are reduced to their bare form. Short bare titles (under three
/// characters) never match — "я", "up" and friends would pair everything.
pub(super) fn ytm_clip_fallback_accept(song: &YtmSong, video: &YtmSong) -> bool {
    if video.kind != "video" || !video.has_video || video.video_id.is_empty() {
        return false;
    }
    if video.video_id == song.video_id {
        return false;
    }
    if !ytm_artists_compatible(&song.artist, &video.artist) {
        return false;
    }
    let song_base = ytm_base_title(&song.title);
    let video_base = ytm_base_title(&video.title);
    if song_base.len() < 3 || video_base.is_empty() {
        return false;
    }
    video_base.contains(&song_base) || song_base.contains(&video_base)
}

/// Find a clip with a direct YouTube search when the mixed search paired
/// nothing.
///
/// The normal search pairs from the Videos shelf of the *same* query, but for
/// an obscure track that shelf can hold remixes while the official video sits
/// one query away. This issues one extra videos-filtered request —
/// `artist title official video` — and takes the first acceptable hit, so a
/// song that would otherwise show no clip gets a real one without flooding the
/// API.
pub(super) async fn ytm_search_clip_fallback(
    client: &reqwest::Client,
    auth: &YtApiAuth,
    version: &str,
    song: &YtmSong,
) -> Option<(String, String)> {
    let title = song.title.trim();
    if title.is_empty() {
        return None;
    }
    let mut query = String::with_capacity(title.len() + song.artist.len() + 24);
    if !song.artist.trim().is_empty() {
        query.push_str(song.artist.trim());
        query.push(' ');
    }
    query.push_str(title);
    query.push_str(" official video");
    let body = serde_json::json!({
        "context": innertube_context("WEB_REMIX", version, auth.visitor.as_deref()),
        "query": query,
        "params": SEARCH_PARAMS_VIDEOS,
    });
    let json = ytm_innertube_post(client, "search", &body, auth, version, None).await?;
    for candidate in parse_ytm_songs(&json, 8) {
        if ytm_clip_fallback_accept(song, &candidate) {
            let clip_id = candidate.video_id.clone();
            let still = format!("https://i.ytimg.com/vi/{clip_id}/maxresdefault.jpg");
            return Some((clip_id, still));
        }
    }
    None
}

pub async fn ytm_search_songs(query: String, limit: Option<usize>) -> Result<Vec<YtmSong>, String> {
    let limit = limit.unwrap_or(8).clamp(1, 100);
    let query = query.trim().to_string();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    // Gather from *every* page before applying the limit. The Videos shelf is
    // what the clip pairing draws on, and it is the third request — stopping at
    // the limit would have filled the list with Songs and never read it.
    let pages = ytm_search_pages_json(&client, &query).await;
    if pages.is_empty() {
        return Err("YouTube Music search is unavailable. Please retry.".into());
    }
    for page in pages {
        for song in parse_ytm_songs(&page, limit) {
            if seen.insert(song.video_id.clone()) {
                out.push(song);
            }
        }
    }
    let paired = pair_song_clips(&mut out);
    // The video is now an additional link on its audio song. Keeping its
    // Videos-shelf row as well makes Vey offer/save the same clip as a second
    // recording, so remove only videos that were actually attached.
    let attached_clip_ids = out
        .iter()
        .filter(|song| song.kind == "song" && !song.clip_video_id.is_empty())
        .map(|song| song.clip_video_id.clone())
        .collect::<std::collections::HashSet<_>>();
    out.retain(|song| !(song.kind == "video" && attached_clip_ids.contains(&song.video_id)));
    out.truncate(limit);
    // Songs still without a clip get one targeted YouTube search each. Capped
    // so one user query can cost at most three extra videos-filtered requests,
    // and skipped for non-songs (albums, artists, playlists have no clip).
    // Reuses the client and auth from above — no extra connections.
    let mut fallback_clips = 0usize;
    let auth = youtube_auth(&client).await;
    let version = YT_REMIX_VERSION;
    for song in out
        .iter_mut()
        .take(limit)
        .filter(|song| song.kind == "song" && !song.has_video && song.clip_video_id.is_empty())
        .take(3)
    {
        if let Some((clip_id, still)) =
            ytm_search_clip_fallback(&client, &auth, &version, song).await
        {
            song.clip_video_id = clip_id;
            song.has_video = true;
            song.clip_url = still;
            fallback_clips += 1;
        }
    }
    eprintln!(
        "[ytm-search] q=\"{query}\" songs={} paired_clips={} fallback_clips={} with_video={}",
        out.len(),
        paired,
        fallback_clips,
        out.iter().filter(|song| song.has_video).count()
    );
    Ok(out)
}

/// Small song-only lookup for playlist conversion. It skips the Videos and
/// Albums shelves and clip pairing used by interactive search, keeping bulk
/// metadata matching to a bounded number of YTM requests per source track.
pub async fn ytm_match_candidates(
    query: String,
    limit: Option<usize>,
) -> Result<Vec<YtmSong>, String> {
    let limit = limit.unwrap_or(24).clamp(1, 100);
    let query = query.trim().to_string();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|_| "Не вдалося створити пошук YouTube Music")?;
    let auth = youtube_auth(&client).await;
    let version = YT_REMIX_VERSION;
    let mut continuation: Option<String> = None;
    let mut seen_tokens = std::collections::HashSet::new();
    let mut seen_songs = std::collections::HashSet::new();
    let mut songs = Vec::new();
    for page_index in 0..3 {
        let mut body = serde_json::json!({
            "context": innertube_context("WEB_REMIX", &version, auth.visitor.as_deref()),
        });
        if let Some(token) = &continuation {
            body["continuation"] = token.clone().into();
        } else {
            body["query"] = query.clone().into();
            body["params"] = SEARCH_PARAMS_SONGS.into();
        }
        let page = ytm_innertube_post(
            &client,
            "search",
            &body,
            &auth,
            &version,
            continuation.as_deref(),
        )
        .await;
        let Some(page) = page else {
            if page_index == 0 {
                return Err("Пошук YouTube Music тимчасово недоступний. Спробуйте ще раз.".into());
            }
            break;
        };
        for song in parse_ytm_songs(&page, limit) {
            if song.kind == "song" && seen_songs.insert(song.video_id.clone()) {
                songs.push(song);
                if songs.len() >= limit {
                    break;
                }
            }
        }
        if songs.len() >= limit {
            break;
        }
        let Some(next) = ytm_next_continuation(&page) else {
            break;
        };
        if !seen_tokens.insert(next.clone()) {
            return Err("YouTube Music повторив сторінку пошуку; зіставлення зупинено.".into());
        }
        continuation = Some(next);
    }
    Ok(songs)
}

/// Find a conservative YouTube Music cover match for a local audio file.
/// The title and credited artist must match after punctuation/case cleanup;
/// when both durations are known, reject different versions over 20 seconds
/// apart and prefer the closest duration.
pub(crate) async fn ytm_cover_candidate(
    title: &str,
    artist: &str,
    duration_secs: f64,
) -> Result<Option<YtmSong>, String> {
    let title = title.trim();
    let artist = artist.trim();
    let wanted_title = ytm_base_title(title);
    let wanted_artist = ytm_match_key(artist);
    if wanted_title.is_empty() || wanted_artist.is_empty() {
        return Ok(None);
    }

    let candidates = ytm_match_candidates(format!("{artist} {title}"), Some(12)).await?;
    let mut matches = candidates
        .into_iter()
        .filter_map(|song| {
            if ytm_base_title(&song.title) != wanted_title
                || ytm_match_key(&song.artist) != wanted_artist
                || (song.thumbnail_url.trim().is_empty()
                    && !crate::services::video_id(&song.video_id))
            {
                return None;
            }
            let duration_delta =
                if duration_secs.is_finite() && duration_secs > 0.0 && song.duration_secs > 0 {
                    let delta = (duration_secs - song.duration_secs as f64).abs();
                    if delta > 20.0 {
                        return None;
                    }
                    delta.round() as u64
                } else {
                    u64::MAX
                };
            Some((duration_delta, song))
        })
        .collect::<Vec<_>>();
    matches.sort_by_key(|(duration_delta, _)| *duration_delta);
    Ok(matches.into_iter().next().map(|(_, song)| song))
}

/// A clip found for one specific track.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YtmClip {
    pub video_id: String,
    pub still_url: String,
}

/// Find a music-video clip for a single track that has none yet.
///
/// The now-playing song often never went through search pairing (local files,
/// history, playlists, recommendations), so it carries no `clipVideoId`. This
/// runs the same targeted videos-filtered query the search-time fallback uses —
/// `artist title official video` — and returns the first acceptable hit. One
/// request, no continuations, so it stays cheap enough to call per track.

pub async fn ytm_find_clip(title: String, artist: String) -> Result<Option<YtmClip>, String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Ok(None);
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let auth = youtube_auth(&client).await;
    let version = YT_REMIX_VERSION;
    // A probe, not a playable row: empty id so the accept guard can never
    // match the song with itself.
    let probe = YtmSong {
        video_id: String::new(),
        title,
        artist: artist.trim().to_string(),
        album: String::new(),
        thumbnail_url: String::new(),
        clip_url: String::new(),
        kind: "song".to_string(),
        video_type: String::new(),
        has_video: false,
        clip_video_id: String::new(),
        duration_secs: 0,
    };
    let found = ytm_search_clip_fallback(&client, &auth, &version, &probe).await;
    match found {
        Some((video_id, still)) => {
            eprintln!("[ytm-find-clip] \"{}\" -> {video_id}", probe.title);
            Ok(Some(YtmClip {
                video_id,
                still_url: still,
            }))
        }
        None => {
            eprintln!("[ytm-find-clip] \"{}\" -> none", probe.title);
            Ok(None)
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YtmSuggestion {
    /// The full query to run when the suggestion is picked.
    pub text: String,
    /// Segments of the suggestion, so the UI can bold the part the user typed
    /// exactly as the web typeahead does. Empty `bold` = remainder.
    pub runs: Vec<YtmSuggestionRun>,
    /// True when the entry came from the signed-in user's search history.
    pub from_history: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YtmSuggestionRun {
    pub text: String,
    pub bold: bool,
}

/// Typeahead suggestions, exactly as the web client's search box calls them.
///
/// This is the `music/get_search_suggestions` endpoint: it takes `input` (not
/// `query`) and returns *no* tracks — just refined query strings plus, for
/// history entries, a feedback token. Picking one re-runs the normal search.

pub async fn ytm_search_suggestions(query: String) -> Result<Vec<YtmSuggestion>, String> {
    let input = query.trim().to_string();
    if input.is_empty() {
        return Ok(Vec::new());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let auth = youtube_auth(&client).await;
    let version = YT_REMIX_VERSION;
    let body = serde_json::json!({
        "context": innertube_context("WEB_REMIX", &version, auth.visitor.as_deref()),
        "input": input,
    });
    let Some(json) = ytm_innertube_post(
        &client,
        "music/get_search_suggestions",
        &body,
        &auth,
        &version,
        None,
    )
    .await
    else {
        return Ok(Vec::new());
    };
    Ok(parse_ytm_suggestions(&json, 10))
}
