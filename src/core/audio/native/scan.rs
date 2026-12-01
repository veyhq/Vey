use super::*;
// ── Library helpers ────────────────────────────────────────────────────────────

/// Tags read for one file. Metadata is optional, so a playable file without
/// readable tags still belongs in the library with fallback labels.
pub(super) struct FileTags {
    pub(super) title: String,
    pub(super) artist: String,
    pub(super) album: String,
    pub(super) album_artist: String,
    pub(super) genre: String,
    pub(super) year: Option<u32>,
    pub(super) track_no: Option<u32>,
    pub(super) duration: f64,
    /// `ytmusic:<id>` stored in the comment tag.
    pub(super) video_id: Option<String>,
}

impl Default for FileTags {
    fn default() -> Self {
        Self {
            title: String::new(),
            artist: "Unknown artist".into(),
            album: "Unknown album".into(),
            album_artist: "Unknown artist".into(),
            genre: String::new(),
            year: None,
            track_no: None,
            duration: 0.0,
            video_id: None,
        }
    }
}

pub(super) fn file_tags(path: &Path) -> FileTags {
    let Some(tagged) = Probe::open(path).ok().and_then(|probe| probe.read().ok()) else {
        return FileTags::default();
    };
    let duration = tagged.properties().duration().as_secs_f64();
    let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) else {
        return FileTags {
            duration,
            ..Default::default()
        };
    };
    FileTags {
        title: tag.title().as_deref().unwrap_or("").to_string(),
        artist: tag
            .artist()
            .as_deref()
            .unwrap_or("Unknown artist")
            .to_string(),
        album: tag
            .album()
            .as_deref()
            .unwrap_or("Unknown album")
            .to_string(),
        album_artist: tag
            .get_string(&lofty::tag::ItemKey::AlbumArtist)
            .unwrap_or("Unknown artist")
            .to_string(),
        genre: tag.genre().as_deref().unwrap_or("").to_string(),
        year: tag.year(),
        track_no: tag.track(),
        duration,
        video_id: tag
            .get_string(&lofty::tag::ItemKey::Comment)
            .and_then(crate::media_library::ytmusic_id),
    }
}

pub(super) fn read_track(path: &Path) -> Option<TrackMeta> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    if !AUDIO_EXTS.contains(&ext.as_str()) {
        return None;
    }
    let tags = file_tags(path);
    let stem = path.file_stem()?.to_str().unwrap_or("Unknown title");
    let video_id = tags
        .video_id
        .or_else(|| crate::media_library::id_from_file_stem(stem));
    let title = if tags.title.trim().is_empty() {
        stem.to_string()
    } else {
        tags.title
    };
    let file_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    Some(TrackMeta {
        path: path.to_string_lossy().to_string(),
        title,
        artist: tags.artist,
        album: tags.album,
        album_artist: tags.album_artist,
        genre: tags.genre,
        year: tags.year.map(|y| y as i32),
        track_no: tags.track_no,
        duration_secs: tags.duration,
        file_size,
        format: ext,
        video_id,
    })
}

// ── Tauri commands: library ────────────────────────────────────────────────────

pub(super) fn unavailable_status(
    source: &LibrarySource,
    detail: impl Into<String>,
) -> SourceScanStatus {
    SourceScanStatus {
        source_id: source.id.clone(),
        state: SourceScanState::Unavailable,
        track_count: 0,
        detail: Some(detail.into()),
    }
}

pub(super) fn canonical_path(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub(super) fn add_track(
    path: &Path,
    seen: &mut HashSet<PathBuf>,
    tracks: &mut Vec<TrackMeta>,
) -> bool {
    let canonical = canonical_path(path);
    if seen.contains(&canonical) {
        return false;
    }
    let Some(track) = read_track(&canonical) else {
        return false;
    };
    if !seen.insert(canonical) {
        return false;
    }
    tracks.push(track);
    true
}

pub(super) fn scan_file_source(
    source: &LibrarySource,
    path: &Path,
    seen: &mut HashSet<PathBuf>,
    tracks: &mut Vec<TrackMeta>,
    cancellation: Option<&std::sync::atomic::AtomicBool>,
) -> SourceScanStatus {
    if cancellation.is_some_and(|token| token.load(std::sync::atomic::Ordering::Relaxed)) {
        return SourceScanStatus {
            source_id: source.id.clone(),
            state: SourceScanState::Empty,
            track_count: 0,
            detail: None,
        };
    }
    match std::fs::metadata(path) {
        Err(error) => return unavailable_status(source, format!("Unable to access file: {error}")),
        Ok(metadata) if !metadata.is_file() => {
            return unavailable_status(source, "This source is no longer a file");
        }
        Ok(_) => {}
    }

    let track_count = usize::from(add_track(path, seen, tracks));
    SourceScanStatus {
        source_id: source.id.clone(),
        state: if track_count == 0 {
            SourceScanState::Empty
        } else {
            SourceScanState::Ready
        },
        track_count,
        detail: if track_count == 0 {
            Some("No supported audio file found".into())
        } else {
            None
        },
    }
}

pub(super) fn scan_folder_source(
    source: &LibrarySource,
    root: &Path,
    seen: &mut HashSet<PathBuf>,
    tracks: &mut Vec<TrackMeta>,
    cancellation: Option<&std::sync::atomic::AtomicBool>,
) -> SourceScanStatus {
    match std::fs::metadata(root) {
        Err(error) => {
            return unavailable_status(source, format!("Unable to access folder: {error}"))
        }
        Ok(metadata) if !metadata.is_dir() => {
            return unavailable_status(source, "This source is no longer a folder");
        }
        Ok(_) => {}
    }

    let mut track_count = 0;
    for entry in WalkDir::new(root)
        .into_iter()
        .filter_map(|entry| entry.ok())
    {
        if cancellation.is_some_and(|token| token.load(std::sync::atomic::Ordering::Relaxed)) {
            break;
        }
        if entry.file_type().is_file() && add_track(entry.path(), seen, tracks) {
            track_count += 1;
        }
    }

    SourceScanStatus {
        source_id: source.id.clone(),
        state: if track_count == 0 {
            SourceScanState::Empty
        } else {
            SourceScanState::Ready
        },
        track_count,
        detail: if track_count == 0 {
            Some("No supported audio files found".into())
        } else {
            None
        },
    }
}

pub(super) fn scan_sources(
    sources: Vec<LibrarySource>,
    system_music_folder: Option<PathBuf>,
) -> LibraryScanResult {
    scan_sources_cancellable(sources, system_music_folder, None)
}

pub(super) fn scan_sources_cancellable(
    sources: Vec<LibrarySource>,
    system_music_folder: Option<PathBuf>,
    cancellation: Option<&std::sync::atomic::AtomicBool>,
) -> LibraryScanResult {
    let mut tracks = Vec::new();
    let mut source_statuses = Vec::new();
    let mut seen = HashSet::new();

    // System Music always establishes the primary catalog before custom locations.
    for source in sources
        .iter()
        .filter(|source| source.kind == LibrarySourceKind::System)
        .chain(
            sources
                .iter()
                .filter(|source| source.kind != LibrarySourceKind::System),
        )
    {
        if cancellation.is_some_and(|token| token.load(std::sync::atomic::Ordering::Relaxed)) {
            break;
        }
        let status = match source.kind {
            LibrarySourceKind::System => match system_music_folder.as_deref() {
                Some(path) => {
                    scan_folder_source(source, path, &mut seen, &mut tracks, cancellation)
                }
                None => unavailable_status(source, "System Music could not be resolved"),
            },
            LibrarySourceKind::Folder => scan_folder_source(
                source,
                Path::new(&source.path),
                &mut seen,
                &mut tracks,
                cancellation,
            ),
            LibrarySourceKind::File => scan_file_source(
                source,
                Path::new(&source.path),
                &mut seen,
                &mut tracks,
                cancellation,
            ),
        };
        source_statuses.push(status);
    }

    sort_tracks(&mut tracks);
    LibraryScanResult {
        tracks,
        source_statuses,
    }
}

pub(super) fn sort_tracks(tracks: &mut [TrackMeta]) {
    tracks.sort_by(|a, b| {
        a.artist
            .to_lowercase()
            .cmp(&b.artist.to_lowercase())
            .then(a.album.to_lowercase().cmp(&b.album.to_lowercase()))
            .then(a.track_no.unwrap_or(999).cmp(&b.track_no.unwrap_or(999)))
    });
}

pub(super) fn sources_with_system_music(sources: Vec<LibrarySource>) -> Vec<LibrarySource> {
    let mut normalized = Vec::with_capacity(sources.len() + 1);
    normalized.push(LibrarySource {
        id: "system-music".into(),
        kind: LibrarySourceKind::System,
        path: String::new(),
    });

    // The native scanner owns the System Music default. Caller-provided system
    // records cannot duplicate it, move it, or remove it from a scan.
    normalized.extend(
        sources
            .into_iter()
            .filter(|source| source.kind != LibrarySourceKind::System),
    );
    normalized
}

pub fn get_system_music_folder() -> Option<String> {
    if let Some(path) = std::env::var_os("PLAYERVF_MUSIC_DIR") {
        return Some(PathBuf::from(path).to_string_lossy().into_owned());
    }

    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|p| {
            PathBuf::from(p)
                .join("Music")
                .to_string_lossy()
                .into_owned()
        })
}
pub fn scan_library(sources: Vec<LibrarySource>) -> LibraryScanResult {
    scan_sources(
        sources_with_system_music(sources),
        get_system_music_folder().map(PathBuf::from),
    )
}

pub fn scan_library_cancellable(
    sources: Vec<LibrarySource>,
    cancellation: Arc<std::sync::atomic::AtomicBool>,
) -> LibraryScanResult {
    scan_sources_cancellable(
        sources_with_system_music(sources),
        get_system_music_folder().map(PathBuf::from),
        Some(&cancellation),
    )
}

#[cfg(target_os = "android")]
pub fn scan_android_library(sources: Vec<LibrarySource>) -> Result<LibraryScanResult, String> {
    scan_android_library_cancellable(sources, Arc::new(std::sync::atomic::AtomicBool::new(false)))
}

#[cfg(target_os = "android")]
pub fn scan_android_library_cancellable(
    sources: Vec<LibrarySource>,
    cancellation: Arc<std::sync::atomic::AtomicBool>,
) -> Result<LibraryScanResult, String> {
    // Query first: permission/provider errors must not erase the existing catalog.
    let paths = crate::android::audio_paths()?;
    Ok(scan_indexed_audio_cancellable(
        sources,
        paths,
        Some(&cancellation),
    ))
}

#[cfg(any(target_os = "android", test))]
pub(super) fn scan_indexed_audio(
    sources: Vec<LibrarySource>,
    paths: Vec<String>,
) -> LibraryScanResult {
    scan_indexed_audio_cancellable(sources, paths, None)
}

#[cfg(any(target_os = "android", test))]
pub(super) fn scan_indexed_audio_cancellable(
    sources: Vec<LibrarySource>,
    paths: Vec<String>,
    cancellation: Option<&std::sync::atomic::AtomicBool>,
) -> LibraryScanResult {
    let mut result = scan_sources_cancellable(
        sources
            .into_iter()
            .filter(|s| s.kind != LibrarySourceKind::System)
            .collect(),
        None,
        cancellation,
    );
    let mut seen = result
        .tracks
        .iter()
        .map(|t| canonical_path(Path::new(&t.path)))
        .collect();
    for path in paths {
        if cancellation.is_some_and(|token| token.load(std::sync::atomic::Ordering::Relaxed)) {
            break;
        }
        let path = Path::new(&path);
        // MediaStore can retain stale records, or records we cannot open.
        if File::open(path).is_ok() {
            add_track(path, &mut seen, &mut result.tracks);
        }
    }
    sort_tracks(&mut result.tracks);
    result
}

pub fn get_artwork(path: String) -> Option<String> {
    let tf = Probe::open(&path).ok()?.read().ok()?;
    let tag = tf.primary_tag().or_else(|| tf.first_tag())?;
    let pic = tag.pictures().first()?;
    let mime = pic.mime_type().map(|m| m.as_str()).unwrap_or("image/jpeg");
    Some(format!("data:{mime};base64,{}", B64.encode(pic.data())))
}
