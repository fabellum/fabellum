// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use std::sync::Arc;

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
    pub speaker: Option<Arc<str>>,
    /// The text shown; a menu's prompts joined with `" / "`.
    pub text: Arc<str>,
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
            text: text.into(),
            choice: None,
        }
    }

    /// A character line entry.
    #[must_use]
    pub fn say(speaker: &str, text: &str) -> Self {
        Self {
            kind: JournalKind::Say,
            speaker: Some(speaker.into()),
            text: text.into(),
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
            text: "".into(),
        }
    }

    /// A menu entry; `text` joins the prompts with `" / "`.
    #[must_use]
    pub fn menu(text: &str) -> Self {
        Self {
            kind: JournalKind::Menu,
            speaker: None,
            text: text.into(),
            choice: None,
        }
    }
}

/// Input history shown by the rollback overlay. The machine stores snapshots separately.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Journal {
    entries: Vec<JournalEntry>,
    first: usize,
    bytes: usize,
}

impl Journal {
    fn cost(entry: &JournalEntry) -> usize {
        entry.text.len() + entry.speaker.as_deref().map_or(0, str::len)
    }

    pub(crate) fn first(&self) -> usize {
        self.first
    }

    pub(crate) fn end(&self) -> usize {
        self.first + self.len()
    }

    // Drop in batches to amortize moving the retained slice and syncing the UI.
    pub(crate) fn push(&mut self, entry: JournalEntry) -> usize {
        let mut changed = self.len();
        self.bytes += Self::cost(&entry);
        self.entries.push(entry);
        while self.len() > 1 && (self.len() > 4096 || self.bytes > 4 * 1024 * 1024) {
            let removed = self.len() / 2;
            self.first += removed;
            self.bytes -= self
                .entries
                .drain(..removed)
                .map(|e| Self::cost(&e))
                .sum::<usize>();
            changed = 0;
        }
        changed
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
        if target < self.len() {
            self.bytes -= self
                .entries
                .drain(target..)
                .map(|e| Self::cost(&e))
                .sum::<usize>();
        }
    }
    /// Records the choice the player just made for the newest entry.
    pub fn set_last_choice(&mut self, choice: usize) {
        if let Some(last) = self.entries.last_mut() {
            last.choice = Some(choice);
        }
    }
}

#[test]
fn the_recent_window_bounds_both_pause_count_and_dialogue_bytes() {
    let mut journal = Journal::new();
    for _ in 0..5000 {
        journal.push(JournalEntry::pause());
    }
    assert!(journal.len() <= 4096);
    let line = "X".repeat(1024 * 1024);
    for _ in 0..6 {
        journal.push(JournalEntry::narrator(&line));
    }
    journal.push(JournalEntry::menu("Final"));
    assert!(
        journal
            .entries()
            .iter()
            .map(|e| e.text.len())
            .sum::<usize>()
            <= 4 * 1024 * 1024
    );
    assert_eq!(journal.entries().last(), Some(&JournalEntry::menu("Final")));
}

#[test]
fn one_oversized_speaker_is_kept_until_the_next_wait() {
    let mut journal = Journal::new();
    journal.push(JournalEntry::pause());
    journal.push(JournalEntry::say(&"Я".repeat(2 * 1024 * 1024), "x"));
    assert_eq!(journal.len(), 1);
    assert_eq!(journal.entries()[0].kind, JournalKind::Say);
    journal.push(JournalEntry::pause());
    assert_eq!(journal.entries(), [JournalEntry::pause()]);
}
