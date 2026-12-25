// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Asset conventions: art lives under `assets/` inside a game project,
//! relative to the game directory. Scenes are looked up in `assets/scenes/`,
//! character sprites in `assets/characters/`. Missing art falls back to
//! placeholder colors, so a story never fails because of absent assets.

use macroquad::Error;
use macroquad::texture::{Texture2D, load_texture};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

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
type LoadFuture = Pin<Box<dyn Future<Output = Result<Texture2D, Error>>>>;

/// A background texture load in progress: the candidate paths to try and how
/// far through them we got. The future is boxed because candidates are known
/// only at runtime; it is polled once per frame by [`TextureBook::poll_pending`].
struct Pending {
    candidates: Vec<String>,
    index: usize,
    future: Option<LoadFuture>,
}

/// Boxes a texture load with an owned path, so the future is `'static` and can
/// live in the pending queue between frames.
fn spawn_load(path: &str) -> LoadFuture {
    let owned = path.to_string();
    Box::pin(async move { load_texture(&owned).await })
}

/// GPU textures loaded from `assets/`, keyed by path, so repeated scenes and
/// characters never reload the same file. When `verbose` (smoke mode), every
/// successful load is announced on stderr so tests can assert it happened.
pub(crate) struct TextureBook {
    book: HashMap<String, Texture2D>,
    pending: Vec<Pending>,
    verbose: bool,
}

impl TextureBook {
    /// Creates an empty book; `verbose` announces loaded assets on stderr.
    #[must_use]
    pub(crate) fn new(verbose: bool) -> Self {
        Self {
            book: HashMap::new(),
            pending: Vec::new(),
            verbose,
        }
    }

    /// Starts a background load of the first existing candidate, without
    /// waiting for it. Skipped when the first candidate is already cached or
    /// already pending. Completed loads are cached by [`Self::poll_pending`].
    pub(crate) fn preload(&mut self, candidates: &[String]) {
        let Some(first) = candidates.first() else {
            return;
        };
        if self.book.contains_key(first)
            || self.pending.iter().any(|p| &p.candidates[p.index] == first)
        {
            return;
        }
        self.pending.push(Pending {
            candidates: candidates.to_vec(),
            index: 0,
            future: Some(spawn_load(first)),
        });
    }

    /// Polls every background load once (call from the frame loop). Finished
    /// loads are cached and announced in verbose mode; a failed candidate
    /// advances to the next one, and running out warns like [`Self::load`].
    pub(crate) fn poll_pending(&mut self) {
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        let mut index = 0;
        while index < self.pending.len() {
            let Some(mut future) = self.pending[index].future.take() else {
                index += 1;
                continue;
            };
            match future.as_mut().poll(&mut cx) {
                Poll::Ready(Ok(texture)) => {
                    let finished = self.pending.remove(index);
                    let path = finished.candidates[finished.index].clone();
                    if self.verbose {
                        eprintln!("fabellum: preloaded {path}");
                    }
                    self.book.insert(path, texture);
                }
                Poll::Ready(Err(_)) => {
                    self.pending[index].index += 1;
                    let next = self.pending[index].index;
                    if next < self.pending[index].candidates.len() {
                        let path = self.pending[index].candidates[next].clone();
                        self.pending[index].future = Some(spawn_load(&path));
                    } else {
                        let failed = self.pending.remove(index);
                        for path in &failed.candidates {
                            eprintln!("fabellum: could not load asset {path} (using placeholder)");
                        }
                    }
                }
                Poll::Pending => {
                    self.pending[index].future = Some(future);
                    index += 1;
                }
            }
        }
    }

    /// The cached texture for `path`, once its background load finished;
    /// `None` while it is still loading or the file is missing.
    #[must_use]
    pub(crate) fn cached(&self, path: &str) -> Option<Texture2D> {
        self.book.get(path).cloned()
    }

    /// Loads the first candidate that exists and caches it. Returns `None`
    /// when every candidate is missing, warning about each one on stderr.
    pub(crate) async fn load(&mut self, candidates: &[String]) -> Option<Texture2D> {
        for path in candidates {
            if let Some(texture) = self.book.get(path) {
                return Some(texture.clone());
            }
            if let Ok(texture) = load_texture(path).await {
                if self.verbose {
                    eprintln!("fabellum: loaded {path}");
                }
                self.book.insert(path.clone(), texture.clone());
                return Some(texture);
            }
        }
        for path in candidates {
            eprintln!("fabellum: could not load asset {path} (using placeholder)");
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{character_candidates, scene_candidates};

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
