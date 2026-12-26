// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Rollback journal: every input statement the player saw, and the replay
//! state that rewinds the story to an earlier one (spec §4.15).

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

/// How an utterance behaved during the current replay pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Utterance {
    /// Before the target: record nothing, render nothing.
    Suppressed,
    /// The target itself: record it again and render it — replay ends here.
    Resumed,
    /// Live play: record it and render it.
    Live,
}

/// The story's input-statement history plus the replay state that rewinds it.
///
/// Index `k` is the k-th input statement from the story start; replay counts
/// from 0, so indices stay aligned across `load` statements (given unchanged
/// save files). The journal is never cleared otherwise.
///
/// A load that jumps elsewhere resets the history from its checkpoint
/// ([`Journal::reset`]): the new run's index 0 is its own first utterance, so
/// indices stay aligned across loads. The journal is never cleared otherwise.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Journal {
    entries: Vec<JournalEntry>,
    replay: Option<usize>,
    replay_count: usize,
    /// Entry count when the current run began; checkpoints store it.
    base: usize,
}

impl Journal {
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

    /// True while a rewind replay is running.
    #[must_use]
    pub fn is_replaying(&self) -> bool {
        self.replay.is_some()
    }

    /// The entry count when the current run began; a checkpoint stores it so a
    /// load can resume the journal at its own start (spec §4.15b).
    #[must_use]
    pub fn base(&self) -> usize {
        self.base
    }

    /// Announces an input statement and says how it behaves: `Live` in normal
    /// play, `Suppressed` before the replay target, `Resumed` at it.
    pub fn begin(&mut self, entry: JournalEntry) -> Utterance {
        match self.replay {
            None => {
                self.entries.push(entry);
                Utterance::Live
            }
            Some(target) => {
                let index = self.replay_count;
                self.replay_count += 1;
                if index < target {
                    Utterance::Suppressed
                } else {
                    self.replay = None;
                    self.entries.push(entry);
                    Utterance::Resumed
                }
            }
        }
    }

    /// Drops everything from the target entry on (the target itself included —
    /// replay pushes it again).
    pub fn truncate_to(&mut self, target: usize) {
        self.entries.truncate(target);
    }

    /// Arms a rewind to entry `target`: the next `target` input statements are
    /// suppressed, the target renders and replay ends.
    pub fn start_replay(&mut self, target: usize) {
        self.replay = Some(target);
        self.replay_count = 0;
    }

    /// Starts a new run at entry count `base`: the journal drops everything
    /// the old run recorded, and indices count from `base` so a rewind target
    /// stays valid across the load. A load uses it so the new run's indices
    /// start from zero instead of continuing the old run's count.
    pub fn reset(&mut self, base: usize) {
        self.entries.clear();
        self.replay = None;
        self.replay_count = 0;
        self.base = base;
    }

    /// The choice the player recorded for the menu entry just suppressed, so
    /// a rewind replay answers menus with their original picks and lands
    /// exactly on the target.
    #[must_use]
    pub fn recorded_choice(&self) -> Option<usize> {
        let index = self.replay_count.checked_sub(1)?;
        self.entries.get(index)?.choice
    }

    /// Records the choice the player just made for the newest entry.
    pub fn set_last_choice(&mut self, choice: usize) {
        if let Some(last) = self.entries.last_mut() {
            last.choice = Some(choice);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Journal, JournalEntry, JournalKind, Utterance};

    #[test]
    fn live_utterances_join_the_journal() {
        let mut journal = Journal::new();
        assert!(journal.is_empty());
        assert_eq!(
            journal.begin(JournalEntry::narrator("One.")),
            Utterance::Live
        );
        assert_eq!(
            journal.begin(JournalEntry::say("mei", "Two.")),
            Utterance::Live
        );
        assert_eq!(journal.len(), 2);
        assert!(!journal.is_replaying());
    }

    #[test]
    fn replay_suppresses_until_the_target_then_resumes() {
        let mut journal = Journal::new();
        journal.begin(JournalEntry::narrator("One."));
        journal.begin(JournalEntry::narrator("Two."));
        journal.begin(JournalEntry::narrator("Three."));
        journal.truncate_to(1);
        journal.start_replay(1);
        assert!(journal.is_replaying());
        assert_eq!(
            journal.begin(JournalEntry::narrator("One.")),
            Utterance::Suppressed
        );
        assert_eq!(
            journal.begin(JournalEntry::narrator("Two.")),
            Utterance::Resumed
        );
        assert!(!journal.is_replaying());
        assert_eq!(
            journal.begin(JournalEntry::narrator("Three.")),
            Utterance::Live
        );
        assert_eq!(journal.len(), 3);
    }

    #[test]
    fn truncate_to_discards_later_entries() {
        let mut journal = Journal::new();
        journal.begin(JournalEntry::narrator("One."));
        journal.begin(JournalEntry::narrator("Two."));
        journal.begin(JournalEntry::narrator("Three."));
        journal.truncate_to(1);
        assert_eq!(journal.len(), 1);
    }

    #[test]
    fn recorded_choice_reads_the_suppressed_menus_choice() {
        let mut journal = Journal::new();
        journal.begin(JournalEntry::narrator("Intro."));
        let mut menu = JournalEntry::menu("Go. / Stay.");
        menu.choice = Some(1);
        journal.begin(menu);
        journal.begin(JournalEntry::narrator("End."));
        journal.truncate_to(2);
        journal.start_replay(2);
        assert_eq!(
            journal.begin(JournalEntry::narrator("Intro.")),
            Utterance::Suppressed
        );
        assert_eq!(
            journal.begin(JournalEntry::menu("Go. / Stay.")),
            Utterance::Suppressed
        );
        assert_eq!(journal.recorded_choice(), Some(1));
    }

    #[test]
    fn recorded_choice_is_none_before_any_replay() {
        let journal = Journal::new();
        assert_eq!(journal.recorded_choice(), None);
    }

    #[test]
    fn entries_carry_kind_speaker_and_text() {
        let mut journal = Journal::new();
        journal.begin(JournalEntry::narrator("One."));
        journal.begin(JournalEntry::say("mei", "Two."));
        journal.begin(JournalEntry::pause());
        journal.begin(JournalEntry::menu("Go. / Stay."));
        let entries = journal.entries();
        assert_eq!(entries[0].kind, JournalKind::Narrator);
        assert_eq!(entries[0].text, "One.");
        assert_eq!(entries[0].speaker, None);
        assert_eq!(entries[1].kind, JournalKind::Say);
        assert_eq!(entries[1].speaker.as_deref(), Some("mei"));
        assert_eq!(entries[1].text, "Two.");
        assert_eq!(entries[2].kind, JournalKind::Pause);
        assert_eq!(entries[3].kind, JournalKind::Menu);
        assert_eq!(entries[3].text, "Go. / Stay.");
        assert_eq!(entries[3].choice, None);
    }

    #[test]
    fn reset_starts_a_fresh_run_at_the_given_base() {
        let mut journal = Journal::new();
        journal.begin(JournalEntry::narrator("Old run."));
        journal.reset(3);
        assert_eq!(journal.base(), 3);
        assert!(journal.is_empty());
        assert!(!journal.is_replaying());
        assert_eq!(
            journal.begin(JournalEntry::narrator("New run.")),
            Utterance::Live
        );
        assert_eq!(journal.len(), 1);
        assert_eq!(journal.entries()[0], JournalEntry::narrator("New run."));
    }
}
