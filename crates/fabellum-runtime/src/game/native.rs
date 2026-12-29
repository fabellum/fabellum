// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Restore presentation and retry a suspended wait.
use super::{Game, Renderer};
impl<R: Renderer> Game<R> {
    pub(crate) fn retry_input(&mut self) {
        self.journal
            .truncate_to(self.journal.len().saturating_sub(1));
    }

    pub(crate) fn in_main_menu(&self) -> bool {
        self.main_menu
    }
    pub(crate) fn adapter(&mut self) -> &mut R {
        &mut self.renderer
    }

    pub(crate) fn clear_stage(&mut self) {
        self.zorders.clear();
        self.renderer.clear_stage();
    }

    pub(crate) fn truncate_history(&mut self, index: usize) {
        let index = if index == 0 {
            self.journal = crate::journal::Journal::new();
            0
        } else {
            index.saturating_sub(self.journal.first())
        };
        self.journal.truncate_to(index);
        self.renderer.update_journal(self.journal.entries(), index);
    }

    pub(crate) fn restore_language(&mut self, lang: Option<&str>) {
        self.language = lang.map(str::to_owned);
    }

    pub(crate) fn restore_dialogue(
        &mut self,
        lang: Option<&str>,
        speaker: Option<&str>,
        text: &str,
    ) {
        self.restore_language(lang);
        let text = self.translate(text);
        self.renderer.restore_dialogue(speaker, &text);
    }
}
