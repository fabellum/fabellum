// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Journal updates, renderer requests and soundtrack restoration.

use super::Game;
use crate::journal::{Journal, JournalEntry};
use crate::render::Renderer;

impl<R: Renderer> Game<R> {
    /// The rollback journal: every input statement the player saw (spec §4.15).
    #[must_use]
    pub fn journal(&self) -> &Journal {
        &self.journal
    }

    /// Restores the music a checkpoint captured: plays `track`, or stops when
    /// it is `None` — but only when it differs from what already plays, so a
    /// load never restarts the same track (the restart crackle included).
    pub async fn restore_music(&mut self, track: Option<String>) {
        if track.as_ref() == self.music.as_ref() {
            return;
        }
        self.music = track;
        match self.music.as_deref() {
            Some(track) => {
                self.renderer
                    .play_music(track, crate::render::Fades::default())
                    .await;
            }
            None => self.renderer.stop_music(None).await,
        }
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
        self.renderer
            .take_rollback_request()?
            .checked_add(self.journal.first())
    }

    /// Grabs the current frame as PNG bytes (the save thumbnail); renderers
    /// without a window report none.
    #[must_use]
    pub fn screenshot(&self) -> Option<Vec<u8>> {
        self.renderer.screenshot()
    }

    pub(super) fn announce(&mut self, entry: JournalEntry) {
        let index = self.journal.push(entry);
        self.renderer.update_journal(self.journal.entries(), index);
    }
}
