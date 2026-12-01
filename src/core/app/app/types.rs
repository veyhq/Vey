use super::*;
pub(super) type Shared = Rc<RefCell<App>>;

#[cfg(target_os = "windows")]
pub(super) struct EmbeddedChallenge {
    pub(super) webview: wry::WebView,
    pub(super) _page: crate::challenge::EmbeddedPageServer,
    pub(super) bounds: wry::Rect,
    pub(super) deadline: Instant,
}

pub(super) struct App {
    pub(super) store: Store,
    pub(super) visible: Vec<Track>,
    pub(super) page_results: std::collections::HashMap<String, Vec<Track>>,
    pub(super) library: Vec<Track>,
    pub(super) library_view: LibraryViewState,
    pub(super) collection_jobs: CollectionJobs,
    pub(super) collection_representatives: Vec<Track>,
    pub(super) local_paths: std::collections::HashSet<String>,
    pub(super) liked_sidebar_art_keys: Vec<String>,
    pub(super) history_sidebar_art_keys: Vec<String>,
    pub(super) queue: Queue,
    pub(super) current: Option<Track>,
    pub(super) playlist: String,
    pub(super) alternatives: Vec<LyricsAlternative>,
    pub(super) enrichment_attempts: RefCell<std::collections::HashSet<String>>,
    pub(super) kugou_supplement_attempts: std::collections::HashSet<String>,
    pub(super) audio: Arc<core::CoreState>,
    #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
    pub(super) media_session: Option<crate::media_session::MediaSession>,
    #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
    pub(super) media_session_retry_at: Option<Instant>,
    pub(super) rt: Arc<Runtime>,
    pub(super) tx: mpsc::Sender<Event>,
    pub(super) loading: bool,
    pub(super) scanning: bool,
    pub(super) scan_generation: u64,
    pub(super) scan_cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub(super) source_status: String,
    #[cfg(target_os = "android")]
    pub(super) permission_wait_started: Option<Instant>,
    pub(super) search_generation: u64,
    pub(super) home_recommendation_generation: u64,
    pub(super) home_recommendation_loading: bool,
    pub(super) home_recommendation_loaded: bool,
    pub(super) home_recommendation_task: Option<tokio::task::JoinHandle<()>>,
    pub(super) home_recommendations: Vec<Track>,
    pub(super) search_index: crate::search_index::SearchIndex,
    pub(super) search_cache: crate::search_index::SearchCache,
    pub(super) search_task: Option<tokio::task::JoinHandle<()>>,
    pub(super) pending_search: Option<(Instant, String)>,
    pub(super) browse_loading: bool,
    pub(super) browse_failed: bool,
    pub(super) lyric_generation: u64,
    pub(super) lyric_task: Option<tokio::task::JoinHandle<()>>,
    pub(super) loaded_path: String,
    pub(super) ended: bool,
    pub(super) load_generation: Arc<std::sync::atomic::AtomicU64>,
    pub(super) load_task: Option<tokio::task::JoinHandle<()>>,
    pub(super) download_pending: std::collections::HashSet<String>,
    pub(super) download_serial: u64,
    pub(super) download_generations: std::collections::HashMap<String, u64>,
    pub(super) download_progress: std::collections::HashMap<String, i32>,
    pub(super) download_tasks: std::collections::HashMap<String, tokio::task::AbortHandle>,
    pub(super) load_gate: Arc<std::sync::Mutex<()>>,
    pub(super) last_playing: Option<(Track, String)>,
    pub(super) pending_tag_path: Option<String>,
    pub(super) pending_tag_video_id: Option<String>,
    pub(super) art: std::collections::HashMap<String, slint::Image>,
    // Insertion order for the decoded-cover cache, so the oldest cover can be
    // evicted instead of every unique cover living for the whole process.
    pub(super) art_order: std::collections::VecDeque<String>,
    pub(super) art_pending: std::collections::HashSet<String>,
    pub(super) art_failed: std::collections::HashMap<String, Instant>,
    pub(super) art_attempts: std::collections::HashMap<String, u8>,
    pub(super) art_queue: ArtworkQueue,
    pub(super) jwt: ls::JwtCache,
    pub(super) challenge_in_flight: bool,
    #[cfg(target_os = "windows")]
    pub(super) embedded_challenge: Option<EmbeddedChallenge>,
    pub(super) snapshot: bool,
    pub(super) store_revision: Cell<u64>,
    pub(super) save_due: Cell<Option<Instant>>,
    pub(super) saver: storage::SaveWorker,
}

/// Keep pending artwork as lightweight data rather than one task per row.
#[derive(Default)]
pub(super) struct ArtworkQueue {
    pub(super) entries: std::collections::VecDeque<Track>,
    pub(super) paths: std::collections::HashSet<String>,
}

/// At most one collection build runs, with one coalesced request behind it.
#[derive(Default)]
pub(super) struct CollectionJobs {
    pub(super) generation: u64,
    pub(super) running: bool,
    pub(super) pending: bool,
}
impl CollectionJobs {
    pub(super) fn request(&mut self) -> Option<u64> {
        self.generation = self.generation.wrapping_add(1);
        self.pending = true;
        self.start_pending()
    }
    pub(super) fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.pending = false;
    }
    pub(super) fn start_pending(&mut self) -> Option<u64> {
        if self.running || !self.pending {
            return None;
        }
        self.running = true;
        self.pending = false;
        Some(self.generation)
    }
    pub(super) fn finish(&mut self, generation: u64) -> bool {
        self.running = false;
        generation == self.generation
    }
}
impl ArtworkQueue {
    pub(super) fn push(&mut self, track: &Track, priority: bool) {
        if self.paths.contains(&track.path) {
            if priority {
                if let Some(index) = self.entries.iter().position(|item| item.path == track.path) {
                    self.entries.remove(index);
                    self.entries.push_front(track.clone());
                }
            }
            return;
        }
        self.paths.insert(track.path.clone());
        if priority {
            self.entries.push_front(track.clone());
        } else {
            self.entries.push_back(track.clone());
        }
    }
    pub(super) fn pop(&mut self) -> Option<Track> {
        let track = self.entries.pop_front()?;
        self.paths.remove(&track.path);
        Some(track)
    }
    pub(super) fn retain_paths(&mut self, paths: &std::collections::HashSet<String>) {
        self.entries.retain(|track| paths.contains(&track.path));
        self.paths.retain(|path| paths.contains(path));
    }
}
pub(super) enum Event {
    Match(String, Result<local_sync::TagSnapshot, String>),
    TagsApplied(String, local_sync::TagSnapshot, Result<(), String>),
    Scan(u64, Vec<Track>, String, Vec<(String, String)>),
    #[cfg(target_os = "android")]
    ScanFailed(u64, String),
    Search(u64, Option<String>, Result<Vec<Track>, String>),
    Collection(u64, Result<crate::discovery::ArtistPage, String>),
    LibraryCollections(u64, Result<Vec<LibraryCollection>, String>),
    HomeRecommendations(u64, Result<(Vec<Track>, bool), String>),
    Loaded(u64, String, Result<String, String>),
    Downloaded(Track, u64, Result<Option<String>, String>),
    DownloadProgress(String, u64, u64, Option<u64>),
    DownloadLocal(String, u64, String),
    MissingDownload(String, String),
    Relink(String, Result<Track, String>),
    Lyrics(
        String,
        u64,
        Result<Vec<LyricsAlternative>, String>,
        ls::JwtCache,
    ),
    LyricsPreview(String, u64, Vec<LyricsAlternative>),
    LyricsSupplement(String, u64, Result<Vec<LyricsAlternative>, String>),
    Enriched(
        String,
        Result<crate::lyrics_translation::Enrichment, String>,
    ),
    Art(String, Result<image::RgbaImage, String>),
    ArtCached(String),
    RetryArt(String),
    Message(String),
    Migration(u64, Result<(Store, usize), String>),
    Restore(u64, Result<Store, String>),
    Jwt(Result<ls::JwtCache, String>),
    #[cfg(target_os = "windows")]
    OpenEmbeddedChallenge,
    #[cfg(target_os = "windows")]
    ChallengeIpc(crate::challenge::ChallengeSignal),
    #[cfg(target_os = "windows")]
    ChallengeTimeout,
}
