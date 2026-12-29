// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Stage mutations shared by live playback and snapshot restore.

use super::{Game, Renderer, Transform};
use crate::render::ShowCue;

impl<R: Renderer> Game<R> {
    pub(super) async fn commit_scene(
        &mut self,
        image: &str,
        variant: Option<&str>,
        transition: Option<&str>,
    ) {
        self.zorders.clear();
        if let Some(path) = self.resolve_image(image, variant) {
            self.renderer.scene_defined(image, &path, transition).await;
        } else {
            self.renderer.scene(image, variant, transition).await;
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
        if let Some(path) = self.resolve_image(character, expression) {
            self.renderer.show_defined(cue, &path).await;
        } else {
            self.renderer.show(cue).await;
        }
    }
}
