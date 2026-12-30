// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Protocol for synchronous, generated stories. Only the driver awaits I/O.

use crate::render::Style;
mod disk;

/// Screen results retain their type and distinguish null from zero.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(crate = "serde")]
pub enum ScreenResult {
    Null,
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
}
mod driver;
mod files;
mod history;
mod view;
pub use driver::play;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    Start,
    Advance,
    Skip,
    Completed,
    Choice(usize),
    ResumeWork,
    Cancel,
    Answer(bool),
}

/// A resolved audio file reference. `Static` is a fixed path baked into the
/// compiled cue table; `Dynamic` is a path computed at runtime from story
/// variables. A loop channel persists the resolved string in the snapshot so
/// a variable that drifts after playback cannot reroute the restored channel
/// (spec §4.11).
#[derive(Clone, Debug, PartialEq)]
pub enum Track {
    Static(&'static str),
    Dynamic(String),
}

impl Track {
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Track::Static(path) => path,
            Track::Dynamic(path) => path,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Scene(&'static str, Option<&'static str>, Option<&'static str>),
    Pause(Option<std::time::Duration>),
    /// A sprite cue: character, instance tag from `as` (`None` keys the
    /// instance by the character name), expression, transform, transition,
    /// and zorder (spec §4.3).
    Show(
        &'static str,
        Option<&'static str>,
        Option<&'static str>,
        Option<&'static str>,
        Option<&'static str>,
        Option<i32>,
    ),
    Hide(&'static str, Option<&'static str>),
    Window(bool),
    Music(Option<Track>, crate::render::Fades),
    Ambient(Option<Track>, crate::render::Fades),
    Sound(Track),
    StopSound(Option<f32>),
    Voice(&'static str),
    Language(&'static str),
    Style(Box<Style>),
    PreloadScene(&'static str, Option<&'static str>),
    PreloadCharacter(&'static str, Option<&'static str>),
    Say(Option<&'static str>, &'static str),
    /// A displayed menu. The prompts are the choices available at display
    /// time; conditional menus filter them before presentation (spec §4.5).
    Menu(Option<&'static str>, Vec<&'static str>),
    Overlay,
    Gallery,
    MainMenu(bool),
    /// A screen shown or hidden (spec §4.16). Shown screens are
    /// non-interactive in v0.1: their buttons render as labels and their
    /// actions do not run. Hidden elements have no placement.
    ShowScreen(
        &'static str,
        &'static [crate::render::ScreenItem],
        Vec<crate::render::Placement>,
    ),
    HideScreen(&'static str),
    Unlock(String),
    IsUnlocked(String),
    Save(&'static str),
    Load(&'static str),
    HasSave(String),
    Yield,
    Finished,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StoryError {
    StaleEvent,
    UnexpectedEvent,
    InvalidPosition,
    AchievementWrite(String, std::io::ErrorKind),
    SaveFailed(std::io::ErrorKind),
    DivisionByZero(&'static str),
    ArithmeticOverflow(&'static str),
    CallDepth(&'static str),
}

pub type Site = (usize, usize);

/// Only a compiled story can resolve a persisted reference to a display
/// action or establish that a return address belongs to the right callee.
pub trait Durable: Story + Send + 'static + serde::Serialize + serde::de::DeserializeOwned {
    const GAME: &'static str;
    const REVISION: u64;
    fn site(&self) -> Site;
    fn cue(site: Site) -> Option<(Action, usize, usize)>;
    /// Reconstruct the pending action from persisted state. Unlike [`cue`],
    /// this sees the story state, so a conditional menu can rebuild its
    /// filtered prompt list from the availability computed at display time.
    fn state_cue(&self, site: Site) -> Option<(Action, usize, usize)>;
    fn valid(&self, pc: usize, offset: usize) -> bool;
}

/// Generated transitions accept only events validated by the session.
pub trait Story: Clone {
    /// # Errors
    /// Reports an invalid position or a failed story calculation.
    fn transition(&mut self, event: Event) -> Result<Action, StoryError>;
}

#[derive(Clone)]
pub struct Snapshot<S> {
    story: S,
    pending: Option<Action>,
}

/// Identifies a particular wait within one session, even across a restore.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Ticket(u64);

pub struct Session<S> {
    state: Snapshot<S>,
    ticket: Ticket,
}

impl<S: Story> Session<S> {
    pub fn new(story: S) -> Self {
        Self {
            state: Snapshot {
                story,
                pending: None,
            },
            ticket: Ticket(0),
        }
    }

    pub fn snapshot(&self) -> Snapshot<S> {
        self.state.clone()
    }

    pub fn restore(&mut self, saved: &Snapshot<S>) {
        self.state.clone_from(saved);
        self.ticket.0 = self.ticket.0.wrapping_add(1);
    }

    pub fn pending(&self) -> Option<Action> {
        self.state.pending.clone()
    }

    pub fn ticket(&self) -> Ticket {
        self.ticket
    }

    /// Account for time actually spent waiting. Time in an overlay or
    /// outside the running session must be excluded by the adapter.
    /// # Errors
    /// Only the current timed wait accepts elapsed time.
    pub fn elapse(&mut self, ticket: Ticket, delta: std::time::Duration) -> Result<(), StoryError> {
        if self.ticket != ticket {
            return Err(StoryError::StaleEvent);
        }
        let Some(Action::Pause(Some(left))) = &mut self.state.pending else {
            return Err(StoryError::UnexpectedEvent);
        };
        *left = left.saturating_sub(delta);
        Ok(())
    }

    /// # Errors
    /// Rejects stale or inappropriate input before invoking generated code.
    /// A failed transition leaves the previous wait intact.
    pub fn step(&mut self, ticket: Ticket, event: Event) -> Result<Action, StoryError> {
        if ticket != self.ticket {
            return Err(StoryError::StaleEvent);
        }
        if event == Event::Cancel && self.pending() == Some(Action::Yield) {
            self.state.pending = Some(Action::Finished);
            self.ticket.0 = self.ticket.0.wrapping_add(1);
            return Ok(Action::Finished);
        }
        let event = match (&self.state.pending, event) {
            (Some(Action::Pause(_)), Event::Skip) => Event::Completed,
            _ => event,
        };
        let accepted = match (&self.state.pending, event) {
            (Some(Action::HasSave(_) | Action::IsUnlocked(_)), Event::Answer(_))
            | (None, Event::Start)
            | (Some(Action::Say(..)), Event::Advance)
            | (
                Some(
                    Action::Show(..)
                    | Action::Save(_)
                    | Action::Load(_)
                    | Action::Overlay
                    | Action::Gallery
                    | Action::MainMenu(_)
                    | Action::Unlock(_)
                    | Action::Scene(..)
                    | Action::Pause(_)
                    | Action::Music(..)
                    | Action::Ambient(..)
                    | Action::Sound(_)
                    | Action::StopSound(_)
                    | Action::Voice(_)
                    | Action::Hide(..)
                    | Action::Window(_)
                    | Action::Language(_)
                    | Action::Style(_)
                    | Action::PreloadScene(..)
                    | Action::PreloadCharacter(..)
                    | Action::ShowScreen(..)
                    | Action::HideScreen(_),
                ),
                Event::Completed,
            )
            | (Some(Action::Yield), Event::ResumeWork) => true,
            (Some(Action::Menu(_, options)), Event::Choice(index)) => index < options.len(),
            _ => false,
        };
        if !accepted {
            return Err(StoryError::UnexpectedEvent);
        }
        let mut next = self.state.story.clone();
        let action = next.transition(event)?;
        self.state = Snapshot {
            story: next,
            pending: Some(action.clone()),
        };
        self.ticket.0 = self.ticket.0.wrapping_add(1);
        Ok(action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Clone)]
    struct Busy;
    impl Story for Busy {
        fn transition(&mut self, _event: Event) -> Result<Action, StoryError> {
            Ok(Action::Yield)
        }
    }

    #[test]
    fn cancellation_stops_a_busy_story_and_expires_its_wait() {
        let mut game = Session::new(Busy);
        assert_eq!(game.step(game.ticket(), Event::Start), Ok(Action::Yield));
        let ticket = game.ticket();
        assert_eq!(game.step(ticket, Event::Cancel), Ok(Action::Finished));
        assert_eq!(
            game.step(ticket, Event::ResumeWork),
            Err(StoryError::StaleEvent)
        );
    }

    #[derive(Clone)]
    struct Timed;
    impl Story for Timed {
        fn transition(&mut self, event: Event) -> Result<Action, StoryError> {
            match event {
                Event::Start => Ok(Action::Pause(Some(std::time::Duration::from_secs(10)))),
                Event::Completed => Ok(Action::Say(None, "after")),
                _ => Err(StoryError::UnexpectedEvent),
            }
        }
    }

    #[test]
    fn pause_survives_restore_with_only_the_unspent_time() {
        use std::time::Duration;
        let mut game = Session::new(Timed);
        game.step(game.ticket(), Event::Start).unwrap();
        let ticket = game.ticket();
        game.elapse(ticket, Duration::from_secs(4)).unwrap();
        let saved = game.snapshot();
        assert_eq!(
            game.step(ticket, Event::Skip),
            Ok(Action::Say(None, "after"))
        );
        game.restore(&saved);
        assert_eq!(
            game.elapse(ticket, Duration::from_secs(7)),
            Err(StoryError::StaleEvent)
        );
        assert_eq!(
            game.pending(),
            Some(Action::Pause(Some(Duration::from_secs(6))))
        );
        game.elapse(game.ticket(), Duration::from_secs(7)).unwrap();
        assert_eq!(game.pending(), Some(Action::Pause(Some(Duration::ZERO))));
        assert_eq!(
            game.step(game.ticket(), Event::Completed),
            Ok(Action::Say(None, "after"))
        );
        assert_eq!(
            game.step(game.ticket(), Event::Skip),
            Err(StoryError::UnexpectedEvent)
        );
    }
}
