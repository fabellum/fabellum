// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Rollback journal: every input statement the player saw, and the replay
//! state that rewinds the story to an earlier one (spec §4.15).

use std::collections::VecDeque;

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

/// A replay in flight: which utterance renders again, and the picks a load
/// replay answers its suppressed menus with.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Replay {
    after_save: Option<String>,
    /// The utterance index that renders again; the replay ends there.
    target: usize,
    /// Picks for the menus the replay suppresses, in order. A load replay
    /// fills this from the save — the journal history was cleared with the
    /// old run, so a suppressed menu can't read its pick from it. A rewind
    /// replay leaves it empty and reads its picks from the history it kept.
    menu_choices: VecDeque<usize>,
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
    replay: Option<Replay>,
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
        let target = self.replay.as_ref().map(|replay| replay.target);
        match target {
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
    /// suppressed, the target renders and replay ends. A rewind keeps the
    /// journal history, so suppressed menus read their picks from it — the
    /// choice queue stays empty.
    pub fn start_replay(&mut self, target: usize) {
        self.replay = Some(Replay {
            after_save: None,
            target,
            menu_choices: VecDeque::new(),
        });
        self.replay_count = 0;
    }

    /// Starts a new run at entry count `base`: the journal drops everything
    /// the old run recorded, and indices count from `base` so a rewind target
    /// stays valid across the load. A load uses it so the new run's indices
    /// start from zero instead of continuing the old run's count.
    ///
    /// When `resume` is `Some(point)`, the run is a load replay: the story
    /// re-executes from the resumed label's top, the first `point` input
    /// statements are suppressed, and the one at `point` renders — the story
    /// picks up exactly where the save was written. The suppressed menus are
    /// answered with `menu_choices`, the picks the save recorded (the history
    /// they were made in is gone). `None` is a plain new run (a legacy save
    /// with no recorded position, or a fresh start).
    pub fn reset(&mut self, base: usize, resume: Option<usize>, menu_choices: Vec<usize>) {
        self.entries.clear();
        self.replay_count = 0;
        self.base = base;
        self.replay = resume.map(|target| Replay {
            after_save: None,
            target,
            menu_choices: VecDeque::from(menu_choices),
        });
    }

    pub(crate) fn resume_after_save(&mut self, slot: String) {
        if let Some(replay) = &mut self.replay {
            replay.after_save = Some(slot);
        }
    }

    /// Suppress writes during replay, including the save that ends a branch replay.
    pub(crate) fn suppress_save(&mut self, slot: &str) -> bool {
        let Some(replay) = &self.replay else {
            return false;
        };
        if replay.target == self.replay_count && replay.after_save.as_deref() == Some(slot) {
            self.replay = None;
        }
        true
    }

    /// The choice the player recorded for the menu entry just suppressed, so
    /// replays answer menus with their original picks. A rewind replay reads
    /// the pick from the journal history it kept; a load replay pops the pick
    /// the save recorded, since its history was cleared with the old run.
    pub fn recorded_choice(&mut self) -> Option<usize> {
        let index = self.replay_count.checked_sub(1)?;
        match self.entries.get(index) {
            Some(entry) => entry.choice,
            None => self.replay.as_mut()?.menu_choices.pop_front(),
        }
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
        let mut journal = Journal::new();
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
        journal.reset(3, None, Vec::new());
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

    #[test]
    fn a_load_replay_suppresses_until_the_saved_position_then_resumes() {
        // The save recorded the run at 2 utterances; the load replays the
        // label from its top, suppressing the first two and resuming at the
        // third — the line the player saved on.
        let mut journal = Journal::new();
        journal.reset(0, Some(2), Vec::new());
        assert!(journal.is_replaying());
        assert_eq!(
            journal.begin(JournalEntry::narrator("First.")),
            Utterance::Suppressed
        );
        assert_eq!(
            journal.begin(JournalEntry::narrator("Second.")),
            Utterance::Suppressed
        );
        assert_eq!(
            journal.begin(JournalEntry::narrator("Third.")),
            Utterance::Resumed
        );
        assert!(!journal.is_replaying());
        assert_eq!(
            journal.begin(JournalEntry::narrator("Fourth.")),
            Utterance::Live
        );
        // The suppressed lines never entered the journal; the resumed line and
        // the live one did.
        assert_eq!(journal.len(), 2);
        assert_eq!(journal.entries()[0], JournalEntry::narrator("Third."));
        assert_eq!(journal.entries()[1], JournalEntry::narrator("Fourth."));
    }

    #[test]
    fn a_load_replay_at_the_first_position_resumes_immediately() {
        let mut journal = Journal::new();
        journal.reset(0, Some(0), Vec::new());
        assert!(journal.is_replaying());
        assert_eq!(
            journal.begin(JournalEntry::narrator("First.")),
            Utterance::Resumed
        );
        assert!(!journal.is_replaying());
    }

    #[test]
    fn a_load_replay_answers_suppressed_menus_with_the_saved_picks() {
        // A load clears the journal history, so a suppressed menu can't read
        // its pick from it: the save carries the picks, and the replay pops
        // them in order — the first menu took the second option, the second
        // the first one.
        let mut journal = Journal::new();
        journal.reset(0, Some(3), vec![1, 0]);
        assert_eq!(
            journal.begin(JournalEntry::narrator("First.")),
            Utterance::Suppressed
        );
        assert_eq!(
            journal.begin(JournalEntry::menu("Go. / Stay.")),
            Utterance::Suppressed
        );
        assert_eq!(journal.recorded_choice(), Some(1));
        assert_eq!(
            journal.begin(JournalEntry::menu("Left. / Right.")),
            Utterance::Suppressed
        );
        assert_eq!(journal.recorded_choice(), Some(0));
        assert_eq!(
            journal.begin(JournalEntry::narrator("Third.")),
            Utterance::Resumed
        );
    }
}
