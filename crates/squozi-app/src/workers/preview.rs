//! Dedicated Live Preview Lane (`std::thread` + `crossbeam-channel`).
//!
//! - Single cancel-and-replace worker with latest-wins queue draining.
//! - Bounded `<= 3`-entry `Arc<DecodedImage>` LRU RAM cache so slider tweaks never re-decode
//!   from disk and `ClearCache` never disrupts in-flight work.
//! - Compresses full original resolution via `ExecutionMode::LivePreview` (skipping `oxipng`)
//!   for 100% accurate compressed byte counts, then downscales display textures to `<= 2560px`
//!   BGRA `RenderImage`s.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use crossbeam_channel::{Receiver, Sender, unbounded};
use gpui::RenderImage;
use squozi_core::{
    CompressionSettings, CoreError, DecodedImage, ExecutionMode, decode_image, encode_image,
};

use crate::images::decoded_to_preview_render_image;

/// Maximum number of full-resolution decoded source images cached in RAM.
pub const MAX_DECODED_CACHE_ENTRIES: usize = 3;
/// Automatic memory-pressure RAM budget (`128 MB`) for decoded Live Preview cache entries.
/// Non-active cached entries are automatically evicted when total RAM exceeds this threshold.
pub const MAX_PREVIEW_CACHE_BYTES: u64 = 128 * 1024 * 1024;

/// Live snapshot of the Live Preview RAM cache footprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PreviewCacheStats {
    pub total_bytes: u64,
    pub entry_count: usize,
}

/// Cached full-resolution decoded source image plus its cached `<= 2560px` Original texture.
#[derive(Clone)]
pub struct CachedSource<T = Arc<RenderImage>> {
    pub path: PathBuf,
    pub decoded: Arc<DecodedImage>,
    pub original_bytes: u64,
    pub orig_display_width: u32,
    pub orig_display_height: u32,
    pub orig_texture: T,
}

impl<T> CachedSource<T> {
    /// Exact RAM byte footprint of this cached entry (full-res decoded pixel buffer + preview
    /// display BGRA texture).
    #[must_use]
    pub fn memory_bytes(&self) -> u64 {
        let decoded_bytes = self.decoded.pixels.as_bytes().len() as u64;
        let texture_bytes =
            u64::from(self.orig_display_width) * u64::from(self.orig_display_height) * 4;
        decoded_bytes.saturating_add(texture_bytes)
    }
}

/// Bounded LRU cache (`<= MAX_DECODED_CACHE_ENTRIES` and `<= MAX_PREVIEW_CACHE_BYTES`) for
/// decoded source images with automatic memory-pressure eviction.
#[derive(Default)]
pub struct DecodedCache<T = Arc<RenderImage>> {
    entries: VecDeque<CachedSource<T>>,
    capacity: usize,
    max_bytes: u64,
}

impl<T: Clone> DecodedCache<T> {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self::with_byte_budget(capacity, MAX_PREVIEW_CACHE_BYTES)
    }

    #[must_use]
    pub fn with_byte_budget(capacity: usize, max_bytes: u64) -> Self {
        Self {
            entries: VecDeque::with_capacity(capacity.max(1)),
            capacity: capacity.max(1),
            max_bytes: max_bytes.max(1),
        }
    }

    #[cfg(test)]
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns the exact total RAM bytes and image count currently held in the cache.
    #[must_use]
    pub fn stats(&self) -> PreviewCacheStats {
        let total_bytes = self
            .entries
            .iter()
            .fold(0_u64, |acc, e| acc.saturating_add(e.memory_bytes()));
        PreviewCacheStats {
            total_bytes,
            entry_count: self.entries.len(),
        }
    }

    /// Looks up `path`, promoting it to the most-recently-used position if found.
    pub fn get(&mut self, path: &Path) -> Option<CachedSource<T>> {
        let pos = self.entries.iter().position(|e| e.path == path)?;
        let entry = self.entries.remove(pos)?;
        let cloned = entry.clone();
        self.entries.push_back(entry);
        Some(cloned)
    }

    /// Inserts or updates an entry, evicting the least-recently-used non-active entries whenever
    /// either the entry count cap OR the RAM byte budget is exceeded.
    pub fn insert(&mut self, entry: CachedSource<T>) {
        if let Some(pos) = self.entries.iter().position(|e| e.path == entry.path) {
            self.entries.remove(pos);
        }
        self.entries.push_back(entry);
        // Always keep at least the newly inserted active entry (`entries.len() > 1`),
        // shedding oldest non-active entries under entry-count or memory pressure.
        while self.entries.len() > 1
            && (self.entries.len() > self.capacity || self.stats().total_bytes > self.max_bytes)
        {
            self.entries.pop_front();
        }
    }

    /// Clears all cached entries safely (any cloned `Arc<DecodedImage>` in flight stays valid).
    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Guard checking whether a completed preview result is still current for the active UI state.
#[must_use]
pub fn is_preview_result_current(
    latest_request_id: u64,
    result_request_id: u64,
    selected_item_id: Option<u64>,
    result_item_id: u64,
) -> bool {
    latest_request_id == result_request_id && selected_item_id == Some(result_item_id)
}

/// Parameters for a single Live Preview job.
pub struct PreviewRequest {
    pub request_id: u64,
    pub item_id: u64,
    pub path: PathBuf,
    pub settings: CompressionSettings,
    pub cancel: Arc<AtomicBool>,
}

/// Commands sent from the UI thread to the Live Preview worker.
pub enum PreviewCommand {
    Render(PreviewRequest),
    ClearCache,
    Shutdown,
}

/// Stage 1 Live Preview result: original decoded & resized texture ready for immediate display.
pub struct OriginalPreview {
    pub request_id: u64,
    pub item_id: u64,
    pub original_image: Arc<RenderImage>,
    pub display_width: u32,
    pub display_height: u32,
    pub has_alpha: bool,
    pub original_bytes: u64,
}

/// Stage 2 Live Preview result: full-res compressed texture + exact output byte count.
pub struct CompressedPreview {
    pub request_id: u64,
    pub item_id: u64,
    pub compressed_image: Arc<RenderImage>,
    pub has_alpha: bool,
    pub original_bytes: u64,
    pub compressed_bytes: u64,
    pub format_changed: bool,
}

/// Progressive two-stage events emitted by the Live Preview worker.
pub enum PreviewEvent {
    OriginalReady(Box<OriginalPreview>),
    CompressedReady(Box<CompressedPreview>),
    CacheStatsUpdated(PreviewCacheStats),
    Error {
        request_id: u64,
        item_id: u64,
        error: String,
    },
}

/// Handle to the dedicated Live Preview background thread.
pub struct PreviewWorker {
    cmd_tx: Sender<PreviewCommand>,
}

impl PreviewWorker {
    /// Spawns the dedicated `squozi-preview` worker thread and returns `(worker, event_rx)`.
    #[must_use]
    pub fn spawn() -> (Self, Receiver<PreviewEvent>) {
        let (cmd_tx, cmd_rx) = unbounded::<PreviewCommand>();
        let (evt_tx, evt_rx) = unbounded::<PreviewEvent>();

        let _ = thread::Builder::new()
            .name("squozi-preview".to_string())
            .spawn(move || {
                preview_thread_loop(cmd_rx, evt_tx);
            });

        (Self { cmd_tx }, evt_rx)
    }

    pub fn request(&self, req: PreviewRequest) {
        let _ = self.cmd_tx.send(PreviewCommand::Render(req));
    }

    pub fn clear_cache(&self) {
        let _ = self.cmd_tx.send(PreviewCommand::ClearCache);
    }

    pub fn shutdown(&self) {
        let _ = self.cmd_tx.send(PreviewCommand::Shutdown);
    }
}

fn preview_thread_loop(cmd_rx: Receiver<PreviewCommand>, evt_tx: Sender<PreviewEvent>) {
    let mut cache: DecodedCache<Arc<RenderImage>> = DecodedCache::new(MAX_DECODED_CACHE_ENTRIES);

    while let Ok(first_cmd) = cmd_rx.recv() {
        let mut latest_req: Option<PreviewRequest> = None;
        let mut should_shutdown = false;

        let handle_cmd = |cmd: PreviewCommand,
                          cache: &mut DecodedCache<Arc<RenderImage>>,
                          latest: &mut Option<PreviewRequest>,
                          shutdown: &mut bool| match cmd {
            PreviewCommand::Shutdown => *shutdown = true,
            PreviewCommand::ClearCache => {
                cache.clear();
                *latest = None;
                let _ = evt_tx.send(PreviewEvent::CacheStatsUpdated(cache.stats()));
            }
            PreviewCommand::Render(req) => {
                if !req.cancel.load(Ordering::Relaxed) {
                    *latest = Some(req);
                }
            }
        };

        handle_cmd(first_cmd, &mut cache, &mut latest_req, &mut should_shutdown);
        // Latest-wins drain: skip superseded preview jobs immediately.
        while let Ok(next_cmd) = cmd_rx.try_recv() {
            handle_cmd(next_cmd, &mut cache, &mut latest_req, &mut should_shutdown);
        }

        if should_shutdown {
            break;
        }

        let Some(req) = latest_req else {
            continue;
        };
        if req.cancel.load(Ordering::Relaxed) {
            continue;
        }

        match execute_preview(&req, &mut cache, &evt_tx) {
            Ok(()) => {}
            Err(CoreError::Cancelled) => {
                // Superseded job; discard silently.
            }
            Err(err) => {
                if !req.cancel.load(Ordering::Relaxed) {
                    let _ = evt_tx.send(PreviewEvent::Error {
                        request_id: req.request_id,
                        item_id: req.item_id,
                        error: err.to_string(),
                    });
                }
            }
        }
    }
}

fn execute_preview(
    req: &PreviewRequest,
    cache: &mut DecodedCache<Arc<RenderImage>>,
    evt_tx: &Sender<PreviewEvent>,
) -> Result<(), CoreError> {
    let source = if let Some(cached) = cache.get(&req.path) {
        cached
    } else {
        let bytes = fs::read(&req.path).map_err(|err| CoreError::Decode(err.to_string()))?;
        let original_bytes = bytes.len() as u64;
        let decoded = Arc::new(decode_image(&bytes, Some(&req.cancel))?);
        if req.cancel.load(Ordering::Relaxed) {
            return Err(CoreError::Cancelled);
        }
        let (orig_display_width, orig_display_height, orig_texture) =
            decoded_to_preview_render_image(&decoded)?;
        let entry = CachedSource {
            path: req.path.clone(),
            decoded,
            original_bytes,
            orig_display_width,
            orig_display_height,
            orig_texture,
        };
        cache.insert(entry.clone());
        let _ = evt_tx.send(PreviewEvent::CacheStatsUpdated(cache.stats()));
        entry
    };

    if req.cancel.load(Ordering::Relaxed) {
        return Err(CoreError::Cancelled);
    }

    // Stage 1: Emit Original texture immediately so the user sees the image right away.
    let _ = evt_tx.send(PreviewEvent::OriginalReady(Box::new(OriginalPreview {
        request_id: req.request_id,
        item_id: req.item_id,
        original_image: source.orig_texture.clone(),
        display_width: source.orig_display_width,
        display_height: source.orig_display_height,
        has_alpha: source.decoded.has_alpha,
        original_bytes: source.original_bytes,
    })));

    // Stage 2: Compress at full original resolution (`ExecutionMode::LivePreview` skips `oxipng`).
    let encoded = encode_image(
        &source.decoded,
        &req.settings,
        ExecutionMode::LivePreview,
        Some(&req.cancel),
    )?;
    let compressed_bytes = encoded.bytes.len() as u64;

    if req.cancel.load(Ordering::Relaxed) {
        return Err(CoreError::Cancelled);
    }

    // Decode compressed bytes back to pixels and downscale to <= 2560px BGRA RenderImage.
    let decoded_compressed = decode_image(&encoded.bytes, Some(&req.cancel))?;
    if req.cancel.load(Ordering::Relaxed) {
        return Err(CoreError::Cancelled);
    }
    let (_cw, _ch, compressed_image) = decoded_to_preview_render_image(&decoded_compressed)?;

    if req.cancel.load(Ordering::Relaxed) {
        return Err(CoreError::Cancelled);
    }

    let _ = evt_tx.send(PreviewEvent::CompressedReady(Box::new(CompressedPreview {
        request_id: req.request_id,
        item_id: req.item_id,
        compressed_image,
        has_alpha: source.decoded.has_alpha || decoded_compressed.has_alpha,
        original_bytes: source.original_bytes,
        compressed_bytes,
        format_changed: encoded.format_changed,
    })));

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use squozi_core::{InputFormat, PixelBuffer, RawMetadata};

    fn dummy_entry(name: &str) -> CachedSource<()> {
        CachedSource {
            path: PathBuf::from(name),
            decoded: Arc::new(DecodedImage {
                width: 4,
                height: 4,
                pixels: PixelBuffer::Rgb8(vec![0; 48]),
                format: InputFormat::Jpeg,
                has_alpha: false,
                metadata: RawMetadata::default(),
            }),
            original_bytes: 128,
            orig_display_width: 4,
            orig_display_height: 4,
            orig_texture: (),
        }
    }

    #[test]
    fn decoded_cache_evicts_lru_above_three_entries() {
        let mut cache = DecodedCache::new(MAX_DECODED_CACHE_ENTRIES);
        cache.insert(dummy_entry("a.jpg"));
        cache.insert(dummy_entry("b.jpg"));
        cache.insert(dummy_entry("c.jpg"));
        assert_eq!(cache.len(), 3);

        // Touch a.jpg so b.jpg becomes least recently used.
        assert!(cache.get(Path::new("a.jpg")).is_some());

        // Inserting d.jpg must evict b.jpg while keeping a.jpg, c.jpg, d.jpg.
        cache.insert(dummy_entry("d.jpg"));
        assert_eq!(cache.len(), 3);
        assert!(cache.get(Path::new("b.jpg")).is_none());
        assert!(cache.get(Path::new("a.jpg")).is_some());
        assert!(cache.get(Path::new("c.jpg")).is_some());
        assert!(cache.get(Path::new("d.jpg")).is_some());

        // Clearing cache drops stored entries cleanly while existing Arc clones remain valid.
        let held = cache.get(Path::new("a.jpg")).expect("a.jpg present");
        cache.clear();
        assert_eq!(cache.len(), 0);
        assert_eq!(held.decoded.width, 4);
    }

    fn dummy_entry_with_size(name: &str, w: u32, h: u32) -> CachedSource<()> {
        let pixel_bytes = (w as usize) * (h as usize) * 4;
        CachedSource {
            path: PathBuf::from(name),
            decoded: Arc::new(DecodedImage {
                width: w,
                height: h,
                pixels: PixelBuffer::Rgba8(vec![0; pixel_bytes]),
                format: InputFormat::Png,
                has_alpha: true,
                metadata: RawMetadata::default(),
            }),
            original_bytes: 128,
            orig_display_width: w,
            orig_display_height: h,
            orig_texture: (),
        }
    }

    #[test]
    fn decoded_cache_byte_accounting_and_memory_pressure_eviction() {
        // Each 100x100 RGBA entry = 40_000 (decoded) + 40_000 (texture) = 80_000 bytes.
        let entry_size = dummy_entry_with_size("probe.png", 100, 100).memory_bytes();
        assert_eq!(entry_size, 80_000);

        // Budget of 180_000 bytes allows 2 entries (160_000) but must evict oldest on 3rd.
        let mut cache = DecodedCache::with_byte_budget(MAX_DECODED_CACHE_ENTRIES, 180_000);
        cache.insert(dummy_entry_with_size("a.png", 100, 100));
        cache.insert(dummy_entry_with_size("b.png", 100, 100));
        assert_eq!(
            cache.stats(),
            PreviewCacheStats {
                total_bytes: 160_000,
                entry_count: 2,
            }
        );

        // Inserting c.png pushes to 240_000 > 180_000 -> evicts oldest non-active (a.png).
        cache.insert(dummy_entry_with_size("c.png", 100, 100));
        assert_eq!(
            cache.stats(),
            PreviewCacheStats {
                total_bytes: 160_000,
                entry_count: 2,
            }
        );
        assert!(cache.get(Path::new("a.png")).is_none());
        assert!(cache.get(Path::new("b.png")).is_some());
        assert!(cache.get(Path::new("c.png")).is_some());

        // Clear resets byte accounting cleanly to 0 B / 0 entries.
        cache.clear();
        assert_eq!(
            cache.stats(),
            PreviewCacheStats {
                total_bytes: 0,
                entry_count: 0,
            }
        );
    }

    #[test]
    fn preview_staleness_guard_rejects_outdated_requests_or_wrong_selection() {
        assert!(is_preview_result_current(10, 10, Some(42), 42));
        assert!(!is_preview_result_current(11, 10, Some(42), 42));
        assert!(!is_preview_result_current(10, 10, Some(43), 42));
        assert!(!is_preview_result_current(10, 10, None, 42));
    }
}
