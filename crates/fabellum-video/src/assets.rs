// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Asset conventions: art lives under `assets/` inside a game project,
//! relative to the game directory. Scenes are looked up in `assets/scenes/`,
//! character sprites in `assets/characters/`. Missing art falls back to
//! placeholder colors, so a story never fails because of absent assets.

use macroquad::texture::{Texture2D, load_texture};
use std::collections::HashMap;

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

/// GPU textures loaded from `assets/`, keyed by path, so repeated scenes and
/// characters never reload the same file. When `verbose` (smoke mode), every
/// successful load is announced on stderr so tests can assert it happened.
pub(crate) struct TextureBook {
    book: HashMap<String, Texture2D>,
    verbose: bool,
}

impl TextureBook {
    /// Creates an empty book; `verbose` announces loaded assets on stderr.
    #[must_use]
    pub(crate) fn new(verbose: bool) -> Self {
        Self {
            book: HashMap::new(),
            verbose,
        }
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
