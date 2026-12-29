// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Stage mutations shared by live playback and snapshot restore.

use super::{Game, Renderer, Transform};
use crate::render::{ImageDef, ShowCue};

impl<R: Renderer> Game<R> {
    pub(super) async fn commit_scene(
        &mut self,
        image: &str,
        variant: Option<&str>,
        transition: Option<&str>,
    ) {
        self.zorders.clear();
        // The definition is cloned before the renderer call: holding the
        // lookup's `&self` borrow across the await would conflict with the
        // renderer's `&mut self`.
        match self.resolve_image_def(image, variant).cloned() {
            Some(ImageDef::Path(path)) => {
                self.renderer.scene_defined(image, &path, transition).await;
            }
            Some(ImageDef::Composite(composite)) => {
                self.renderer
                    .scene_composite(image, &composite, transition)
                    .await;
            }
            None => {
                self.renderer.scene(image, variant, transition).await;
            }
        }
    }

    /// Puts `character` on stage through the renderer, retaining depth across costume changes.
    /// The instance key is the `as` tag when present, else the character name.
    pub(super) async fn present(
        &mut self,
        character: &str,
        tag: Option<&str>,
        expression: Option<&str>,
        transform: Option<&Transform>,
        transition: Option<&str>,
        zorder: Option<i32>,
    ) {
        let key = tag.unwrap_or(character);
        if let Some(depth) = zorder {
            self.zorders.insert(key.to_owned(), depth);
        }
        let cue = ShowCue {
            character,
            tag,
            expression,
            transform,
            transition,
            zorder: self.zorders.get(key).copied(),
        };
        match self.resolve_image_def(character, expression).cloned() {
            Some(ImageDef::Path(path)) => {
                self.renderer.show_defined(cue, &path).await;
            }
            Some(ImageDef::Composite(composite)) => {
                self.renderer.show_composite(cue, &composite).await;
            }
            None => {
                self.renderer.show(cue).await;
            }
        }
    }
}
