// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Protocol for synchronous, generated stories. Only the driver awaits I/O.

use crate::game::Game;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    Start,
    Advance,
    Completed,
    Choice(usize),
    ResumeWork,
    Cancel,
    Answer(bool),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Scene(&'static str, Option<&'static str>, Option<&'static str>),
    Pause(Option<std::time::Duration>),
    Show(&'static str, Option<&'static str>),
    Say(Option<&'static str>, &'static str),
    Menu(Option<&'static str>, &'static [&'static str]),
    HasSave(&'static str),
    Yield,
    Finished,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StoryError {
    StaleEvent,
    UnexpectedEvent,
    InvalidPosition,
    DivisionByZero(&'static str),
    ArithmeticOverflow(&'static str),
    CallDepth(&'static str),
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
        self.state.pending
    }

    pub fn ticket(&self) -> Ticket {
        self.ticket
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
        let accepted = match (self.pending(), event) {
            (Some(Action::HasSave(_)), Event::Answer(_))
            | (None, Event::Start)
            | (Some(Action::Say(..)), Event::Advance)
            | (Some(Action::Show(..) | Action::Scene(..) | Action::Pause(_)), Event::Completed)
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
            pending: Some(action),
        };
        self.ticket.0 = self.ticket.0.wrapping_add(1);
        Ok(action)
    }
}

/// Drives a terminal story without storing its position on the async stack.
///
/// # Errors
/// Returns any rejected event or failed generated transition.
pub async fn play(story: impl Story) -> Result<(), StoryError> {
    let mut game = Game::new();
    let mut session = Session::new(story);
    let mut event = Event::Start;
    loop {
        event = match session.step(session.ticket(), event)? {
            Action::HasSave(slot) => Event::Answer(crate::save::has(slot)),
            Action::Finished => return Ok(()),
            Action::Yield => {
                tokio::task::yield_now().await;
                Event::ResumeWork
            }
            Action::Pause(duration) => {
                if let Some(duration) = duration {
                    game.pause_for(duration.as_secs_f64()).await;
                } else {
                    game.pause().await;
                }
                Event::Completed
            }
            Action::Scene(image, at, transition) => {
                let mut scene = game.scene(image);
                if let Some(variant) = at {
                    scene.at(variant);
                }
                if let Some(effect) = transition {
                    scene.with(effect);
                }
                scene.play().await;
                Event::Completed
            }
            Action::Show(character, expression) => {
                game.show(character, expression, None, None, None).await;
                Event::Completed
            }
            Action::Say(speaker, text) => {
                if let Some(name) = speaker {
                    game.say(name, text).await;
                } else {
                    game.narrator(text).await;
                }
                Event::Advance
            }
            Action::Menu(caption, prompts) => Event::Choice(game.menu(caption, prompts).await),
        };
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
}
