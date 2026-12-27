// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Checkpoint state, journal updates, and replay for a running story.

use super::Game;
use crate::journal::{Journal, JournalEntry, Utterance};
use crate::render::Renderer;
use crate::save::Checkpoint;

impl<R: Renderer> Game<R> {
    /// The rollback journal: every input statement the player saw (spec §4.15).
    #[must_use]
    pub fn journal(&self) -> &Journal {
        &self.journal
    }

    /// The display snapshot a checkpoint carries: the track playing, the
    /// backdrop, and the sprites on stage (Ren'Py stores display state in the
    /// save for the same reason).
    #[must_use]
    pub fn snapshot(&self) -> Checkpoint {
        Checkpoint {
            music: self.music.clone(),
            scene: self.scene.clone(),
            sprites: self.sprites.clone(),
        }
    }

    /// Restores a checkpoint's music, backdrop, and sprites — the picture and
    /// soundtrack as of the save — so a load lands on the screen it was saved
    /// from, not whatever the menu left on stage.
    pub async fn restore(&mut self, checkpoint: Checkpoint) {
        self.restore_music(checkpoint.music).await;
        if let Some((image, variant)) = &checkpoint.scene {
            self.commit_scene(image, variant.as_deref(), None).await;
        }
        let stage: Vec<String> = self.sprites.iter().map(|(name, _)| name.clone()).collect();
        for name in stage {
            if checkpoint.sprites.iter().any(|(known, _)| *known == name) {
                continue;
            }
            self.sprites.retain(|(known, _)| *known != name);
            if !self.replaying() {
                self.renderer.hide(&name, None).await;
            }
        }
        for (character, expression) in &checkpoint.sprites {
            self.present(character, expression.as_deref(), None, None)
                .await;
        }
    }

    /// Restores the music a checkpoint captured: plays `track`, or stops when
    /// it is `None` — but only when it differs from what already plays, so a
    /// load never restarts the same track (the restart crackle included).
    pub async fn restore_music(&mut self, track: Option<String>) {
        if self.replaying() {
            return;
        }
        if track.as_ref() == self.music.as_ref() {
            return;
        }
        self.music = track;
        match self.music.as_deref() {
            Some(track) => self.renderer.play_music(track).await,
            None => self.renderer.stop_music().await,
        }
    }

    /// Rewinds the story to journal entry `target`: the journal drops
    /// everything from `target` on, and the next replay pass re-executes the
    /// story silently until `target` renders again. Story variables are the
    /// caller's responsibility — generated code resets them before calling
    /// this. The rewind prints a diagnostic line, like saves and loads do.
    pub fn rollback_to(&mut self, target: usize) {
        self.journal.truncate_to(target);
        self.journal.start_replay(target);
        self.pre_rollback_sprites = self.sprites.clone();
        self.renderer
            .update_journal(self.journal.entries(), self.journal.len());
        eprintln!("fabellum: rolled back to {target}");
    }

    /// Resets the journal for a load: drops everything the old run recorded
    /// and starts counting from `base`, so the new run's indices stay aligned
    /// with the checkpoint's saved base (spec §4.15b).
    pub fn reset_journal(&mut self, base: usize) {
        self.journal.reset(base);
        self.renderer.update_journal(self.journal.entries(), 0);
    }

    /// Takes the renderer's pending save request (the slot its overlay asked
    /// to save to), clearing it; renderers without an overlay report none.
    #[must_use]
    pub fn take_save_request(&mut self) -> Option<String> {
        self.renderer.take_save_request()
    }

    /// Takes the renderer's pending load request (the slot its overlay asked
    /// to load from), clearing it; renderers without an overlay report none.
    #[must_use]
    pub fn take_load_request(&mut self) -> Option<String> {
        self.renderer.take_load_request()
    }

    /// Takes the renderer's pending rollback request (the journal index its
    /// overlay asked to rewind to), clearing it; renderers without an overlay
    /// report none.
    #[must_use]
    pub fn take_rollback_request(&mut self) -> Option<usize> {
        self.renderer.take_rollback_request()
    }

    /// Re-waits at the current story point: the generated overlay check calls
    /// this right after writing a save, so saving never advances the story —
    /// the player keeps reading the line they saved on. Renderers without a
    /// window return immediately.
    pub async fn rewait(&mut self) {
        self.renderer.rewait().await;
    }

    /// Grabs the current frame as PNG bytes (the save thumbnail); renderers
    /// without a window report none.
    #[must_use]
    pub fn screenshot(&self) -> Option<Vec<u8>> {
        self.renderer.screenshot()
    }

    /// Announces an input statement to the journal and reports whether it
    /// renders now: a rewind replay suppresses everything before the target
    /// and re-syncs the display at the target itself (spec §4.15).
    pub(super) async fn announce(&mut self, entry: JournalEntry) -> bool {
        let utterance = self.journal.begin(entry);
        if utterance == Utterance::Suppressed {
            return false;
        }
        if utterance == Utterance::Resumed {
            self.sync_display().await;
        }
        self.renderer
            .update_journal(self.journal.entries(), self.journal.len() - 1);
        true
    }

    /// Rebuilds the picture at the rewind target once replay gets there:
    /// repaint the backdrop, hide the sprites from before the rollback, and
    /// present the target's own sprites. Music is not touched.
    async fn sync_display(&mut self) {
        // Capture the target's sprites before repainting the backdrop: the
        // scene commit empties the stage, so reading the set afterwards would
        // always come up empty and drop the target's own sprites.
        let target = self.sprites.clone();
        let scene = self.scene.clone();
        if let Some((image, variant)) = &scene {
            self.commit_scene(image, variant.as_deref(), None).await;
        }
        let stale = std::mem::take(&mut self.pre_rollback_sprites);
        for (character, _) in &stale {
            self.renderer.hide(character, None).await;
        }
        for (character, expression) in &target {
            self.present(character, expression.as_deref(), None, None)
                .await;
        }
    }

    /// True while a rewind replay is running: renderer calls stay silent so
    /// the story re-executes without flickering the screen.
    pub(super) fn replaying(&self) -> bool {
        self.journal.is_replaying()
    }
}
