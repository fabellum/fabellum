// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Stage mutations shared by live playback and snapshot restore.

use super::{Game, Renderer, Transform};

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
    pub(super) async fn present(
        &mut self,
        character: &str,
        expression: Option<&str>,
        transform: Option<&Transform>,
        transition: Option<&str>,
        zorder: Option<i32>,
    ) {
        if let Some(depth) = zorder {
            self.zorders.insert(character.to_owned(), depth);
        }
        let zorder = self.zorders.get(character).copied();
        if let Some(path) = self.resolve_image(character, expression) {
            self.renderer
                .show_defined(character, &path, expression, transform, transition, zorder)
                .await;
        } else {
            self.renderer
                .show(character, expression, transform, transition, zorder)
                .await;
        }
    }
}
