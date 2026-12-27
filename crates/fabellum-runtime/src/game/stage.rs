// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Stage mutations shared by live playback, checkpoint restore, and replay.

use super::{Game, Renderer, Transform};

impl<R: Renderer> Game<R> {
    pub(super) async fn commit_scene(
        &mut self,
        image: &str,
        variant: Option<&str>,
        transition: Option<&str>,
    ) {
        self.scene = Some((image.to_string(), variant.map(str::to_string)));
        // A scene empties the stage (Ren'Py semantics): the sprites from the
        // previous scene are gone. Clear the tracked set here so it stays in
        // step with the renderer, the save snapshots, and the rollback replay
        // — which re-runs this during a silent pass.
        self.sprites.clear();
        self.zorders.clear();
        if self.replaying() {
            return;
        }
        if let Some(path) = self.resolve_image(image, variant) {
            self.renderer.scene_defined(image, &path, transition).await;
        } else {
            self.renderer.scene(image, variant, transition).await;
        }
    }

    /// Puts `character` on stage through the renderer and tracks them for
    /// checkpoints; a sprite replaces any earlier one of the same character.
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
        if !self.replaying() {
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
        let expression = expression.map(str::to_owned);
        if let Some((_, current)) = self.sprites.iter_mut().find(|(name, _)| name == character) {
            *current = expression;
        } else {
            self.sprites.push((character.to_owned(), expression));
        }
    }
}
