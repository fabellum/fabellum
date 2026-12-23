// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! `Game`: the object transpiled stories drive — commands mutate the flow,
//! queries read it (CQRS).

use crate::render::Renderer;

/// Drives a transpiled story: dispatches labels, renders text, reads choices.
pub struct Game {
    pending_label: Option<String>,
    renderer: Box<dyn Renderer>,
}

impl Game {
    /// Creates a game that renders to the terminal.
    #[must_use]
    pub fn new() -> Self {
        Self::with_renderer(Box::new(crate::render::TerminalRenderer))
    }

    /// Creates a game that renders through `renderer` (tests, embedders).
    #[must_use]
    pub fn with_renderer(renderer: Box<dyn Renderer>) -> Self {
        Self {
            pending_label: None,
            renderer,
        }
    }

    // --- Commands ---

    /// Sets `label` as the next label for the dispatcher to run.
    pub fn begin(&mut self, label: &str) {
        self.pending_label = Some(label.to_string());
    }

    /// Jumps to `label`: the dispatcher runs it after the current label.
    pub fn jump(&mut self, label: &str) {
        self.pending_label = Some(label.to_string());
    }

    /// Starts a scene; `.at(...)`/`.with(...)` refine it, and the scene
    /// commits when the builder drops (end of the generated statement).
    ///
    /// Deliberately not `#[must_use]`: the generated statement drops the
    /// builder on purpose — that drop is the commit.
    pub fn scene(&mut self, image: &str) -> SceneCall<'_> {
        SceneCall {
            game: self,
            image: image.to_string(),
            variant: None,
            transition: None,
        }
    }

    /// Shows narration text.
    pub fn narrator(&mut self, text: &str) {
        self.renderer.narrate(text);
    }

    /// Shows one character's line.
    pub fn say(&mut self, speaker: &str, text: &str) {
        self.renderer.say(speaker, text);
    }

    /// Puts `character` on stage with an optional expression.
    pub fn show(&mut self, character: &str, expression: Option<&str>) {
        self.renderer.show(character, expression);
    }

    /// Takes `character` off stage.
    pub fn hide(&mut self, character: &str) {
        self.renderer.hide(character);
    }

    /// Presents the menu and returns the player's choice index.
    pub fn menu(&mut self, prompts: &[&str]) -> usize {
        self.renderer.choose(prompts)
    }

    // --- Queries ---

    /// Takes the pending label, if any, clearing it (dispatcher step).
    #[must_use]
    pub fn take_label(&mut self) -> Option<String> {
        self.pending_label.take()
    }

    /// True when a `jump` is waiting to be taken (call-guard check).
    #[must_use]
    pub fn jump_pending(&self) -> bool {
        self.pending_label.is_some()
    }

    fn commit_scene(&mut self, image: &str, variant: Option<&str>, transition: Option<&str>) {
        self.renderer.scene(image, variant, transition);
    }
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

/// Builder returned by [`Game::scene`]; commits the scene on drop.
pub struct SceneCall<'a> {
    game: &'a mut Game,
    image: String,
    variant: Option<String>,
    transition: Option<String>,
}

impl SceneCall<'_> {
    /// Sets the scene variant (time of day, weather, ...).
    pub fn at(&mut self, variant: &str) -> &mut Self {
        self.variant = Some(variant.to_string());
        self
    }

    /// Sets the transition used to enter the scene.
    pub fn with(&mut self, transition: &str) -> &mut Self {
        self.transition = Some(transition.to_string());
        self
    }
}

impl Drop for SceneCall<'_> {
    fn drop(&mut self) {
        self.game.commit_scene(
            &self.image,
            self.variant.as_deref(),
            self.transition.as_deref(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::Game;
    use crate::render::Renderer;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Debug, PartialEq)]
    enum Event {
        Narrate(String),
        Say(String, String),
        Scene {
            image: String,
            variant: Option<String>,
            transition: Option<String>,
        },
        Show(String, Option<String>),
        Hide(String),
        Choose(Vec<String>),
    }

    #[derive(Default)]
    struct Recorder {
        events: Rc<RefCell<Vec<Event>>>,
        picks: std::collections::VecDeque<usize>,
    }

    impl Renderer for Recorder {
        fn narrate(&mut self, text: &str) {
            self.events
                .borrow_mut()
                .push(Event::Narrate(text.to_string()));
        }
        fn say(&mut self, speaker: &str, text: &str) {
            self.events
                .borrow_mut()
                .push(Event::Say(speaker.to_string(), text.to_string()));
        }
        fn scene(&mut self, image: &str, variant: Option<&str>, transition: Option<&str>) {
            self.events.borrow_mut().push(Event::Scene {
                image: image.to_string(),
                variant: variant.map(str::to_string),
                transition: transition.map(str::to_string),
            });
        }
        fn show(&mut self, character: &str, expression: Option<&str>) {
            self.events.borrow_mut().push(Event::Show(
                character.to_string(),
                expression.map(str::to_string),
            ));
        }
        fn hide(&mut self, character: &str) {
            self.events
                .borrow_mut()
                .push(Event::Hide(character.to_string()));
        }
        fn choose(&mut self, prompts: &[&str]) -> usize {
            self.events.borrow_mut().push(Event::Choose(
                prompts.iter().map(|prompt| (*prompt).to_string()).collect(),
            ));
            self.picks.pop_front().unwrap_or(0)
        }
    }

    fn record(picks: &[usize]) -> (Game, Rc<RefCell<Vec<Event>>>) {
        let events = Rc::new(RefCell::new(Vec::new()));
        let recorder = Recorder {
            events: Rc::clone(&events),
            picks: picks.to_vec().into(),
        };
        (Game::with_renderer(Box::new(recorder)), events)
    }

    #[test]
    fn begin_then_take_label_runs_each_label_once() {
        let (mut game, _events) = record(&[]);
        game.begin("start");
        assert!(game.jump_pending());
        assert_eq!(game.take_label(), Some("start".to_string()));
        assert!(!game.jump_pending());
        assert_eq!(game.take_label(), None);
    }

    #[test]
    fn jump_sets_pending_until_taken() {
        let (mut game, _events) = record(&[]);
        game.jump("end");
        assert!(game.jump_pending());
        assert_eq!(game.take_label(), Some("end".to_string()));
        assert!(!game.jump_pending());
    }

    #[test]
    fn text_commands_render_events() {
        let (mut game, events) = record(&[]);
        game.narrator("Hi.");
        game.say("mei", "Hello.");
        assert_eq!(
            *events.borrow(),
            vec![
                Event::Narrate("Hi.".to_string()),
                Event::Say("mei".to_string(), "Hello.".to_string()),
            ]
        );
    }

    #[test]
    fn scene_builder_commits_once_on_drop() {
        let (mut game, events) = record(&[]);
        game.scene("room").at("dusk").with("fade");
        game.scene("hall");
        assert_eq!(
            *events.borrow(),
            vec![
                Event::Scene {
                    image: "room".to_string(),
                    variant: Some("dusk".to_string()),
                    transition: Some("fade".to_string()),
                },
                Event::Scene {
                    image: "hall".to_string(),
                    variant: None,
                    transition: None,
                },
            ]
        );
    }

    #[test]
    fn show_and_hide_render_events() {
        let (mut game, events) = record(&[]);
        game.show("mei", Some("neutral"));
        game.show("mei", None);
        game.hide("mei");
        assert_eq!(
            *events.borrow(),
            vec![
                Event::Show("mei".to_string(), Some("neutral".to_string())),
                Event::Show("mei".to_string(), None),
                Event::Hide("mei".to_string()),
            ]
        );
    }

    #[test]
    fn menu_passes_prompts_and_returns_choice() {
        let (mut game, events) = record(&[1]);
        assert_eq!(game.menu(&["Ask her name.", "Stay silent."]), 1);
        assert_eq!(
            *events.borrow(),
            vec![Event::Choose(vec![
                "Ask her name.".to_string(),
                "Stay silent.".to_string(),
            ])]
        );
    }

    #[test]
    fn default_game_is_ready_to_begin() {
        let mut game = Game::default();
        assert!(!game.jump_pending());
        game.begin("start");
        assert_eq!(game.take_label(), Some("start".to_string()));
    }
}
