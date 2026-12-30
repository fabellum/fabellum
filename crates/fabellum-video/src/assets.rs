// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Asset conventions: art lives under `assets/` inside a game project,
//! relative to the game directory. Scenes are looked up in `assets/scenes/`,
//! character sprites in `assets/characters/`. Missing art falls back to
//! placeholder colors, so a story never fails because of absent assets.

mod cache;
use cache::Cache;
use macroquad::Error;
use macroquad::texture::{Image, Texture2D, load_image};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::{Instant, SystemTime};

/// Candidate file paths for a scene backdrop, most specific first: the
/// variant file when the scene has one, then the plain scene file.
#[must_use]
pub(crate) fn scene_candidates(name: &str, variant: Option<&str>) -> Vec<String> {
    let mut candidates = Vec::new();
    if let Some(variant) = variant {
        candidates.push(format!("assets/scenes/{name}_{variant}.png"));
    }
    candidates.push(format!("assets/scenes/{name}.png"));
    candidates
}

/// Candidate file paths for a character sprite, most specific first: the
/// expression file when the character has one, then the neutral sprite.
#[must_use]
pub(crate) fn character_candidates(name: &str, expression: Option<&str>) -> Vec<String> {
    let mut candidates = Vec::new();
    if let Some(expression) = expression {
        candidates.push(format!("assets/characters/{name}_{expression}.png"));
    }
    candidates.push(format!("assets/characters/{name}.png"));
    candidates
}

/// A boxed texture load future kept between frames.
type LoadFuture = Pin<Box<dyn Future<Output = Result<Image, Error>>>>;

/// A background texture load in progress: the candidate paths to try and how
/// far through them we got. The future is boxed because candidates are known
/// only at runtime; it is polled in batches by [`TextureBook::poll_pending`].
struct Pending {
    candidates: Vec<String>,
    future: LoadFuture,
}

/// Boxes a texture load with an owned path, so the future is `'static` and can
/// live in the pending queue between frames.
fn spawn_load(path: &str) -> LoadFuture {
    let owned = path.to_string();
    Box::pin(async move { load_image(&owned).await })
}

/// Files may be replaced in place. Native saves use a fresh PNG path per generation.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp(SystemTime);

impl Stamp {
    /// Stamps `path` with its current modification time; `None` when the
    /// file cannot be stat'ed.
    fn of(path: &str) -> Option<Stamp> {
        std::fs::metadata(path)
            .ok()
            .and_then(|meta| meta.modified().ok())
            .map(Stamp)
    }

    /// Keep a loaded texture if its file temporarily becomes inaccessible.
    fn changed_since(previous: Option<Self>, current: Option<Self>) -> bool {
        current.is_some() && current != previous
    }
}

// Macroquad narrows decoded dimensions to u16 but retains the full RGBA buffer.
pub(crate) fn valid_rgba(image: &Image) -> bool {
    let pixels = usize::from(image.width) * usize::from(image.height);
    pixels != 0 && pixels.checked_mul(4) == Some(image.bytes.len())
}

pub(crate) const BUDGET: usize = 256 * 1024 * 1024;

pub(crate) struct TextureBook {
    book: Cache<Texture2D>,
    pending: VecDeque<Pending>,
    visible: Vec<Rc<Texture2D>>,
    verbose: bool,
}

impl TextureBook {
    pub(crate) fn new(verbose: bool) -> Self {
        let budget = if verbose {
            std::env::var("FBL_SMOKE_TEXTURE_BYTES")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(BUDGET)
        } else {
            BUDGET
        };
        Self {
            book: Cache::new(budget),
            pending: VecDeque::new(),
            visible: Vec::new(),
            verbose,
        }
    }

    fn upload(&mut self, path: &str, image: &Image, preloaded: bool) -> Rc<Texture2D> {
        if self.verbose {
            let action = if preloaded { "preloaded" } else { "loaded" };
            eprintln!("fabellum: {action} {path}");
        }
        self.book.insert(
            path.to_owned(),
            Texture2D::from_image(image),
            image.bytes.len(),
        )
    }

    pub(crate) fn preload(&mut self, candidates: &[String]) {
        self.queue(candidates);
    }

    fn queue(&mut self, candidates: &[String]) -> Option<Rc<Texture2D>> {
        let now = Instant::now();
        for (index, path) in candidates.iter().enumerate() {
            if let Some(texture) = self.book.lookup(path, now, Stamp::of) {
                return Some(texture);
            }
            if self.book.blocked(path, now) {
                continue;
            }
            if !self.pending.iter().any(|p| &p.candidates[0] == path) {
                self.pending.push_back(Pending {
                    candidates: candidates[index..].to_vec(),
                    future: spawn_load(path),
                });
            }
            break;
        }
        None
    }

    /// Pin only the current page. Stage and transition owners hold their own handles.
    pub(crate) fn frame<'a>(&mut self, thumbnails: impl Iterator<Item = &'a String>) {
        self.poll_pending();
        self.visible.clear();
        for path in thumbnails {
            if let Some(texture) = self.queue(std::slice::from_ref(path)) {
                self.visible.push(texture);
            }
        }
        self.book.trim();
    }

    /// Limit decode and upload bursts before the frame trims idle textures.
    /// Rotate unfinished requests so a slow load cannot stall the queue.
    fn poll_pending(&mut self) {
        const POLLS_PER_FRAME: usize = 4;
        let mut cx = Context::from_waker(Waker::noop());
        for _ in 0..self.pending.len().min(POLLS_PER_FRAME) {
            let Some(mut request) = self.pending.pop_front() else {
                break;
            };
            let path = &request.candidates[0];
            match request.future.as_mut().poll(&mut cx) {
                Poll::Ready(Ok(image)) if valid_rgba(&image) => {
                    self.upload(path, &image, true);
                }
                Poll::Ready(_) => {
                    self.book.failed(path, Instant::now());
                    if request.candidates.len() > 1 {
                        self.queue(&request.candidates[1..]);
                    } else {
                        eprintln!("fabellum: could not load asset {path} (using placeholder)");
                    }
                }
                Poll::Pending => self.pending.push_back(request),
            }
        }
    }

    pub(crate) fn cached(&self, path: &str) -> Option<&Texture2D> {
        self.book.get(path)
    }

    /// Decode before uploading so invalid images return errors instead of panicking.
    pub(crate) async fn load(&mut self, candidates: &[String]) -> Option<Rc<Texture2D>> {
        let mut attempted = false;
        for path in candidates {
            let now = Instant::now();
            if let Some(texture) = self.book.lookup(path, now, Stamp::of) {
                return Some(texture);
            }
            if self.book.blocked(path, now) {
                continue;
            }
            attempted = true;
            // A scene or sprite may be needed before the next frame.
            // Resume its exact request, leaving unrelated preloads queued.
            let queued = self
                .pending
                .iter()
                .position(|p| &p.candidates[0] == path)
                .and_then(|index| self.pending.remove(index));
            let preloaded = queued.is_some();
            let result = match queued {
                Some(request) => request.future.await,
                None => load_image(path).await,
            };
            if let Some(image) = result.ok().filter(valid_rgba) {
                let texture = self.upload(path, &image, preloaded);
                self.book.trim();
                return Some(texture);
            }
            self.book.failed(path, Instant::now());
        }
        if attempted {
            for path in candidates {
                eprintln!("fabellum: could not load asset {path} (using placeholder)");
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{Stamp, character_candidates, scene_candidates};

    /// A unique temp file per test, removed up front so a leftover from a
    /// failed run cannot mask the behaviour under test.
    fn temp_file(name: &str) -> String {
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_file(&path);
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn a_stamp_reads_an_untouched_file_as_unchanged() {
        let path = temp_file("fbl-stamp-untouched.png");
        fs::write(&path, b"first").expect("write temp file");
        let stamp = Stamp::of(&path).expect("file exists");
        assert!(!Stamp::changed_since(Some(stamp), Stamp::of(&path)));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn a_stamp_reads_a_different_modification_time_as_changed() {
        // The stamp predates every real file mtime, so any existing file
        // reads as changed — the comparison the cache relies on when an
        // overwritten save thumbnail must be reloaded.
        let path = temp_file("fbl-stamp-changed.png");
        fs::write(&path, b"first").expect("write temp file");
        let stamp = Stamp(std::time::SystemTime::UNIX_EPOCH);
        assert!(Stamp::changed_since(Some(stamp), Stamp::of(&path)));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn a_frozen_stamp_reads_a_removed_file_as_unchanged() {
        // A file that vanished keeps serving its last texture instead of
        // re-queueing a load of a missing file every frame.
        let path = temp_file("fbl-stamp-removed.png");
        fs::write(&path, b"first").expect("write temp file");
        let stamp = Stamp::of(&path).expect("file exists");
        fs::remove_file(&path).expect("remove temp file");
        assert!(!Stamp::changed_since(Some(stamp), Stamp::of(&path)));
    }

    #[test]
    fn a_scene_with_a_variant_prefers_the_variant_file() {
        assert_eq!(
            scene_candidates("street", Some("night")),
            ["assets/scenes/street_night.png", "assets/scenes/street.png"]
        );
    }

    #[test]
    fn a_scene_without_a_variant_has_one_candidate() {
        assert_eq!(
            scene_candidates("street", None),
            ["assets/scenes/street.png"]
        );
    }

    #[test]
    fn a_character_with_an_expression_prefers_the_expression_file() {
        assert_eq!(
            character_candidates("mei", Some("happy")),
            [
                "assets/characters/mei_happy.png",
                "assets/characters/mei.png"
            ]
        );
    }

    #[test]
    fn a_character_without_an_expression_has_one_candidate() {
        assert_eq!(
            character_candidates("mei", None),
            ["assets/characters/mei.png"]
        );
    }
}

#[test]
fn failed_thumbnails_are_not_requeued_each_frame() {
    let path = String::from("nonexistent-preview.png");
    let paths = std::slice::from_ref(&path);
    let mut book = TextureBook::new(false);
    book.preload(paths);
    book.pending[0].future = Box::pin(async { Err(Error::UnknownError("bad png")) });
    book.poll_pending();
    for _ in 0..120 {
        book.preload(paths);
    }
    assert!(
        book.pending.is_empty(),
        "a failed preview was immediately retried"
    );
}

#[test]
fn background_work_is_spread_over_frames() {
    let count = Rc::new(std::cell::Cell::new(0));
    let mut book = TextureBook::new(false);
    for i in 0..12 {
        book.preload(&[format!("missing-{i}.png")]);
        let observed = Rc::clone(&count);
        book.pending[i].future = Box::pin(async move {
            observed.set(observed.get() + 1);
            Err(Error::UnknownError("bad png"))
        });
    }
    for expected in [4, 8, 12] {
        book.frame(std::iter::empty());
        assert_eq!(count.get(), expected);
    }
}

#[test]
fn immediate_scene_reuses_the_queued_request_before_or_after_its_first_poll() {
    for started in [false, true] {
        let mut book = TextureBook::new(false);
        let scene = scene_candidates("street", None);
        let sprite = character_candidates("mei", Some("happy"));
        let polls = Rc::new(std::cell::Cell::new(0));
        let observed = polls.clone();
        book.preload(&scene);
        book.pending[0].future = Box::pin(std::future::poll_fn(move |cx| {
            observed.set(observed.get() + 1);
            if observed.get() == 1 {
                cx.waker().wake_by_ref();
                Poll::Pending
            } else {
                Poll::Ready(Err(Error::UnknownError("missing scene")))
            }
        }));
        if started {
            book.poll_pending();
        }
        book.preload(&sprite);
        // The fake scene fails without requiring a graphics context. A fresh
        // macroquad request would need a window and skip the queued future.
        assert!(fabellum_runtime::block_on(book.load(&scene)).is_none());
        assert_eq!(polls.get(), 2);
        assert_eq!(book.pending.len(), 1);
        assert_eq!(book.pending[0].candidates, sprite);
    }
}

#[test]
fn rejects_png_dimensions_truncated_by_the_decoder_before_gpu_upload() {
    for (width, height) in [(65_536, 1), (1, 65_536), (65_537, 1)] {
        let mut bytes = Vec::new();
        {
            let encoder = png::Encoder::new(&mut bytes, width, height);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&vec![0; usize::try_from(width * height).unwrap()])
                .unwrap();
        }
        for background in [true, false] {
            let mut book = TextureBook::new(false);
            let paths = [String::from("preview.png")];
            book.preload(&paths);
            let decoded = Image::from_file_with_format(&bytes, None);
            book.pending[0].future = Box::pin(std::future::ready(decoded));
            if background {
                book.poll_pending();
            } else {
                assert!(fabellum_runtime::block_on(book.load(&paths)).is_none());
            }
            assert!(book.cached(&paths[0]).is_none());
        }
    }
}
