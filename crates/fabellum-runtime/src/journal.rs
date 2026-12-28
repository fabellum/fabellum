// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

/// What kind of input statement an entry records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalKind {
    /// Narration text.
    Narrator,
    /// A character's line.
    Say,
    /// A click or timed pause.
    Pause,
    /// A menu.
    Menu,
}

/// One input statement the player saw, as the rollback overlay lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalEntry {
    /// Which statement this was.
    pub kind: JournalKind,
    /// The speaker's name for [`JournalKind::Say`].
    pub speaker: Option<String>,
    /// The text shown; a menu's prompts joined with `" / "`.
    pub text: String,
    /// The index the player picked, once known.
    pub choice: Option<usize>,
}

impl JournalEntry {
    /// A narration entry.
    #[must_use]
    pub fn narrator(text: &str) -> Self {
        Self {
            kind: JournalKind::Narrator,
            speaker: None,
            text: text.to_string(),
            choice: None,
        }
    }

    /// A character line entry.
    #[must_use]
    pub fn say(speaker: &str, text: &str) -> Self {
        Self {
            kind: JournalKind::Say,
            speaker: Some(speaker.to_string()),
            text: text.to_string(),
            choice: None,
        }
    }

    /// A pause entry.
    #[must_use]
    pub fn pause() -> Self {
        Self {
            kind: JournalKind::Pause,
            speaker: None,
            choice: None,
            text: String::new(),
        }
    }

    /// A menu entry; `text` joins the prompts with `" / "`.
    #[must_use]
    pub fn menu(text: &str) -> Self {
        Self {
            kind: JournalKind::Menu,
            speaker: None,
            text: text.to_string(),
            choice: None,
        }
    }
}

/// Input history shown by the rollback overlay. The machine stores snapshots separately.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Journal {
    entries: Vec<JournalEntry>,
}

impl Journal {
    pub(crate) fn push(&mut self, entry: JournalEntry) {
        self.entries.push(entry);
    }

    /// An empty journal.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The entries so far, oldest first.
    #[must_use]
    pub fn entries(&self) -> &[JournalEntry] {
        &self.entries
    }

    /// How many entries the journal holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when no input statement has been recorded yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Discard entries at and after the restore point.
    pub fn truncate_to(&mut self, target: usize) {
        self.entries.truncate(target);
    }
    /// Records the choice the player just made for the newest entry.
    pub fn set_last_choice(&mut self, choice: usize) {
        if let Some(last) = self.entries.last_mut() {
            last.choice = Some(choice);
        }
    }
}
