// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The story's label registry: which labels the dispatcher can run, so a save
//! pointing at a label outside it is refused before it touches the story.

use super::Game;
use crate::render::Renderer;

impl<R: Renderer> Game<R> {
    /// Registers the labels the story can dispatch. Generated code calls this
    /// once at startup with the same label set the dispatcher's match is
    /// generated from, so the registry and dispatch can never drift apart.
    pub fn register_labels(&mut self, labels: &[&str]) {
        self.known_labels = Some(labels.iter().map(|label| (*label).to_string()).collect());
    }

    /// Whether `label` is a dispatch target. A game that never registered
    /// knows every label — the registry gates only what it was configured
    /// with — so a hand-built game keeps loading saves as it always did.
    #[must_use]
    pub fn knows_label(&self, label: &str) -> bool {
        self.known_labels
            .as_ref()
            .is_none_or(|known| known.iter().any(|entry| entry == label))
    }
}
