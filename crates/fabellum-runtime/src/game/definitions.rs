// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Story-defined assets, transforms, and translations.

use super::Game;
use crate::render::{Renderer, Transform};

impl<R: Renderer> Game<R> {
    /// Registers the image `name` (a `show`/`scene` key such as `eileen happy`
    /// or `street night`) at asset `path`, overriding the conventional lookup.
    /// Registering a name again replaces its path.
    pub fn define_image(&mut self, name: &str, path: &str) {
        self.image_order += 1;
        self.images
            .insert(name.into(), (self.image_order, path.into()));
    }

    /// The last registration determines both the path and the gallery position.
    pub fn define_images(&mut self, images: &[(&str, &str)]) {
        self.images.reserve(images.len());
        for &(name, path) in images {
            self.define_image(name, path);
        }
    }

    /// Registers the transform `transform` under its own name for `show ... at
    /// NAME`; registering a name again replaces the definition.
    pub fn define_transform(&mut self, transform: Transform) {
        self.transforms.insert(transform.name.clone(), transform);
    }

    /// Registers the translation table `name` (spec §4.14); registering a name
    /// again replaces its entries.
    pub fn define_table(&mut self, name: &str, pairs: &[(&str, &str)]) {
        self.tables.insert(
            name.to_string(),
            pairs
                .iter()
                .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
                .collect(),
        );
    }

    /// Activates the translation table `name` from this point on; text is
    /// rendered in that language until another table is activated.
    pub fn set_language(&mut self, lang: &str) {
        self.language = Some(lang.to_string());
    }

    /// Resolves `base` (plus the optional `detail` — a variant or expression)
    /// through the image definitions: the specific key is tried first, then
    /// the bare name. Later definitions win.
    pub(super) fn resolve_image(&self, base: &str, detail: Option<&str>) -> Option<String> {
        if let Some(detail) = detail
            && let Some(path) = self.defined_path(&format!("{base} {detail}"))
        {
            return Some(path);
        }
        self.defined_path(base)
    }

    /// Looks `text` up in the active translation table; text without an entry
    /// passes through unchanged. Returns an owned `String`: a borrowed return
    /// would tie the `&self` borrow past the renderer call that follows.
    pub(super) fn translate(&self, text: &str) -> String {
        self.language
            .as_deref()
            .and_then(|lang| self.tables.get(lang))
            .and_then(|pairs| pairs.get(text))
            .cloned()
            .unwrap_or_else(|| text.to_string())
    }

    /// The path registered for `name`, when a definition exists.
    pub(super) fn defined_path(&self, name: &str) -> Option<String> {
        self.images.get(name).map(|(_, path)| path.clone())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn single_replacement_moves_the_image_after_bulk_entries() {
        let mut game = super::Game::new();
        game.define_images(&[("cg_a", "a"), ("cg_b", "b"), ("actor", "default")]);
        game.define_image("cg_a", "updated");
        game.define_image("actor happy", "smile");
        assert_eq!(
            game.resolve_image("actor", Some("happy")).as_deref(),
            Some("smile")
        );
        assert_eq!(
            game.resolve_image("actor", Some("sad")).as_deref(),
            Some("default")
        );
        let paths: Vec<_> = game
            .gallery_items()
            .into_iter()
            .map(|item| item.path)
            .collect();
        assert_eq!(paths, ["b", "updated"]);
    }

    #[test]
    fn bulk_images_preserve_last_definition_and_gallery_order() {
        let mut game = super::Game::new();
        game.define_image("cg_a", "old.png");
        game.define_image("cg_b", "b.png");
        game.define_images(&[
            ("cg_c", "c.png"),
            ("cg_a", "new.png"),
            ("cg_c", "final.png"),
        ]);
        assert_eq!(
            game.resolve_image("cg_c", None).as_deref(),
            Some("final.png")
        );
        let titles: Vec<_> = game
            .gallery_items()
            .into_iter()
            .map(|item| item.title)
            .collect();
        assert_eq!(titles, ["b", "a", "c"]);
    }
}
