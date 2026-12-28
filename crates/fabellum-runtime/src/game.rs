// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! `Game`: the object transpiled stories drive — commands mutate the flow,
//! queries read it (CQRS).

mod checkpoint;
mod definitions;
mod native;
mod registry;
mod stage;

use crate::journal::{Journal, JournalEntry};
use crate::render::{GalleryItem, Renderer, Style, TerminalRenderer, Transform};
use crate::save::Variables;
use std::collections::HashMap;

/// Drives a transpiled story: dispatches labels, renders text, reads choices.
///
/// Renderer-facing commands are `async` (a graphics renderer suspends between
/// frames); flow commands (`begin`, `jump`) and queries stay synchronous.
/// `R` is the renderer — terminal, graphics, or a test recorder.
pub struct Game<R> {
    pending_label: Option<String>,
    images: Vec<(String, String)>,
    transforms: Vec<Transform>,
    tables: HashMap<String, HashMap<String, String>>,
    language: Option<String>,
    music: Option<String>,
    scene: Option<(String, Option<String>)>,
    sprites: Vec<(String, Option<String>)>,
    zorders: HashMap<String, i32>,
    journal: Journal,
    pre_rollback_sprites: Vec<(String, Option<String>)>,
    /// Input statements executed since the current label began, suppressed
    /// replay passes included: the label window a save's resume point counts
    /// in, because a load re-runs the label from its top.
    label_utterances: usize,
    /// Journal entry count when the current label began; the label's own
    /// entries are `[label_base ..]`, which is where its menu picks live.
    label_base: usize,
    /// Story state captured at each label's entry, so a save written inside
    /// the label can carry the state the load's replay starts from: the
    /// save-point variables alone would double-apply the replayed prefix's
    /// side effects.
    label_entries: HashMap<String, Variables>,
    /// Saved label windows across `call` boundaries: each entry holds the
    /// caller's `(label_utterances, label_base)` while the callee runs, so the
    /// callee counts its own utterances from its top and the caller's window
    /// is restored when the call returns. A save inside the callee then
    /// records its resume point from the callee's top — where the load
    /// replays it — instead of across the call boundary.
    call_windows: Vec<(usize, usize)>,
    /// The labels the story can dispatch, registered at startup; `None` (a
    /// hand-built game that never registers) knows every label. Gates save
    /// loads: a save pointing outside the registry is refused, not stranded.
    known_labels: Option<Vec<String>>,
    main_menu: bool,
    main_menu_choice: Option<usize>,
    /// Whether the dialogue textbox is visible: `window show` sets it true,
    /// `window hide` false. The textbox starts visible (true).
    window_visible: bool,
    renderer: R,
}

impl Game<TerminalRenderer> {
    /// Creates a game that renders to the terminal.
    #[must_use]
    pub fn new() -> Self {
        Self::with_renderer(TerminalRenderer::default())
    }
}

impl Default for Game<TerminalRenderer> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Renderer> Game<R> {
    /// Creates a game that renders through `renderer` (tests, embedders).
    #[must_use]
    pub fn with_renderer(renderer: R) -> Self {
        Self {
            pending_label: None,
            images: Vec::new(),
            transforms: Vec::new(),
            tables: HashMap::new(),
            language: None,
            music: None,
            scene: None,
            sprites: Vec::new(),
            zorders: HashMap::new(),
            journal: Journal::new(),
            pre_rollback_sprites: Vec::new(),
            label_utterances: 0,
            label_base: 0,
            label_entries: HashMap::new(),
            call_windows: Vec::new(),
            known_labels: None,
            main_menu: false,
            main_menu_choice: None,
            window_visible: true,
            renderer,
        }
    }

    // --- Commands ---

    /// Sets `label` as the next label for the dispatcher to run.
    pub fn begin(&mut self, label: &str) {
        self.pending_label = Some(label.to_string());
        self.start_label_window();
    }

    /// Jumps to `label`: the dispatcher runs it after the current label.
    pub fn jump(&mut self, label: &str) {
        self.begin(label);
    }

    /// Opens a fresh label window: the dispatcher is about to run the label
    /// that `begin`/`jump` scheduled, so its utterance count starts at zero
    /// and its journal entries start at the current end.
    fn start_label_window(&mut self) {
        self.label_utterances = 0;
        self.label_base = self.journal.len();
    }

    /// Opens a fresh label window for a `call` callee: pushes the caller's
    /// window onto the stack and restarts the count, so the callee's utterances
    /// — and any save's resume point — are measured from the callee's top. A
    /// `jump`/save-load inside the callee schedules a new label through
    /// `begin` (its own window); the caller's jump-pending guard then unwinds
    /// without the matching pop, leaving the stack for the next run to reset.
    pub fn push_call_window(&mut self) {
        self.call_windows
            .push((self.label_utterances, self.label_base));
        self.start_label_window();
    }

    /// Restores the caller's label window once a `call` returns. A no-op on an
    /// empty stack, so a top-level label that is called nowhere is unaffected.
    pub fn pop_call_window(&mut self) {
        if let Some((utterances, base)) = self.call_windows.pop() {
            self.label_utterances = utterances;
            self.label_base = base;
        }
    }

    /// Starts a scene; `.at(...)`/`.with(...)` refine it and `.play().await`
    /// commits it to the renderer.
    #[must_use = "a scene is only shown when awaited with `.play()`"]
    pub fn scene(&mut self, image: &str) -> SceneCall<'_, R> {
        SceneCall {
            game: self,
            image: image.to_string(),
            variant: None,
            transition: None,
        }
    }

    /// Shows narration text, translated through the active table (spec §4.14).
    pub async fn narrator(&mut self, text: &str) {
        let translated = self.translate(text);
        if !self.announce(JournalEntry::narrator(&translated)).await {
            return;
        }
        self.renderer.narrate(&translated).await;
    }

    /// Shows one character's line, translated through the active table.
    /// Speaker names are not translated in v0.1.
    pub async fn say(&mut self, speaker: &str, text: &str) {
        let translated = self.translate(text);
        if !self.announce(JournalEntry::say(speaker, &translated)).await {
            return;
        }
        self.renderer.say(speaker, &translated).await;
    }

    /// Waits for the player to advance, showing nothing new (spec §4.4b).
    pub async fn pause(&mut self) {
        if !self.announce(JournalEntry::pause()).await {
            return;
        }
        self.renderer.pause().await;
    }

    /// Waits up to `seconds` for the player to advance; input ends the wait
    /// early in renderers that support it (spec §4.4b).
    pub async fn pause_for(&mut self, seconds: f64) {
        if std::time::Duration::try_from_secs_f64(seconds).is_err() {
            eprintln!("fabellum: invalid pause duration {seconds}");
            return;
        }
        if !self.announce(JournalEntry::pause()).await {
            return;
        }
        self.renderer.pause_for(seconds).await;
    }

    /// Opens the save/load overlay and waits until the player is done with
    /// it (spec §4.12). A rewind replay skips it: the overlay is player UI,
    /// not story text, so there is nothing to replay.
    pub async fn overlay(&mut self) {
        if self.replaying() {
            return;
        }
        self.renderer.overlay().await;
    }

    /// Opens the CG gallery and waits until the player is done with it
    /// (spec §4.12b). The entries are every `cg_`-prefixed image definition,
    /// gated on the achievement store; a rewind replay skips the wait like
    /// the overlay does.
    pub async fn gallery(&mut self) {
        if self.replaying() {
            return;
        }
        let items = self.gallery_items();
        self.renderer.gallery(&items).await;
    }

    /// The gallery entries: every `cg_` image definition in registration
    /// order, its title the name without the prefix, its lock state from the
    /// achievement store.
    fn gallery_items(&self) -> Vec<GalleryItem> {
        self.images
            .iter()
            .filter(|(name, _)| name.starts_with("cg_"))
            .map(|(name, path)| GalleryItem {
                title: gallery_title(name),
                path: path.clone(),
                unlocked: crate::achievements::is_unlocked(name),
            })
            .collect()
    }

    /// Switches between main-menu mode (Esc asks before quitting) and
    /// in-game mode (Esc opens the overlay). Unlike the overlay wait this
    /// never suspends, so a rewind replay applies it like any other state.
    pub fn set_main_menu(&mut self, on: bool) {
        self.main_menu = on;
        self.renderer.set_main_menu(on);
    }

    /// `window show` — makes the dialogue textbox visible again (spec
    /// §4.3a). Like [`Self::set_main_menu`] this never suspends, so a rewind
    /// replay applies it like any other state.
    pub fn show_window(&mut self) {
        self.window_visible = true;
        self.renderer.set_window_visible(true);
    }

    /// `window hide` — removes the dialogue textbox from the screen until the
    /// next `window show` (spec §4.3a).
    pub fn hide_window(&mut self) {
        self.window_visible = false;
        self.renderer.set_window_visible(false);
    }

    /// Puts `character` on stage with an optional expression, transform name,
    /// and transition; a matching image definition overrides the conventional
    /// asset lookup. An unknown transform name is ignored.
    pub async fn show(
        &mut self,
        character: &str,
        expression: Option<&str>,
        transform: Option<&str>,
        transition: Option<&str>,
        zorder: Option<i32>,
    ) {
        let transform = transform
            .and_then(|name| {
                self.transforms
                    .iter()
                    .rev()
                    .find(|known| known.name == name)
            })
            .cloned();
        self.present(
            character,
            expression,
            transform.as_ref(),
            transition,
            zorder,
        )
        .await;
    }

    /// Takes `character` off stage, optionally through `transition`.
    pub async fn hide(&mut self, character: &str, transition: Option<&str>) {
        self.zorders.remove(character);
        self.sprites.retain(|(known, _)| known != character);
        if self.replaying() {
            return;
        }
        self.renderer.hide(character, transition).await;
    }

    /// Presents the menu and returns the player's choice index; prompts are
    /// translated through the active table. `caption` is the optional bare
    /// string above the choices (spec §4.5): it is translated too, but it is
    /// UI text, not story text, so it is never journaled. A rewind replay
    /// answers a menu with the choice it originally recorded, so replay lands
    /// on its target.
    ///
    /// The main menu is the exception: it is not story text, so its choice is
    /// remembered but never journaled. A rewind replay passes the main menu
    /// silently, returning the original choice — a rollback can never land on
    /// (or re-ask) the title screen.
    pub async fn menu(&mut self, caption: Option<&str>, prompts: &[&str]) -> usize {
        let translated: Vec<String> = prompts
            .iter()
            .map(|prompt| self.translate(prompt))
            .collect();
        let caption = caption.map(|caption| self.translate(caption));
        if self.main_menu {
            if self.replaying() {
                return self.main_menu_choice.unwrap_or(0);
            }
            let refs: Vec<&str> = translated.iter().map(String::as_str).collect();
            let chosen = self.renderer.choose(caption.as_deref(), &refs).await;
            self.main_menu_choice = Some(chosen);
            return chosen;
        }
        let joined = translated.join(" / ");
        if !self.announce(JournalEntry::menu(&joined)).await {
            return self.journal.recorded_choice().unwrap_or(0);
        }
        let refs: Vec<&str> = translated.iter().map(String::as_str).collect();
        let chosen = self.renderer.choose(caption.as_deref(), &refs).await;
        self.journal.set_last_choice(chosen);
        self.renderer
            .update_journal(self.journal.entries(), self.journal.len() - 1);
        chosen
    }

    /// Starts looping background music at `track`. A rewind replay leaves the
    /// soundtrack alone (v0.1 does not roll back music). A `Some(seconds)`
    /// fadeout crossfades the outgoing track out over that many seconds.
    pub async fn play_music(&mut self, track: &str, fadeout: Option<f32>) {
        if self.replaying() {
            return;
        }
        self.music = Some(track.to_string());
        self.renderer.play_music(track, fadeout).await;
    }

    /// Stops the background music, optionally fading it out over `fadeout`
    /// seconds.
    pub async fn stop_music(&mut self, fadeout: Option<f32>) {
        if self.replaying() {
            return;
        }
        self.music = None;
        self.renderer.stop_music(fadeout).await;
    }

    /// Starts a looping background-ambience channel at `track`. Like music, a
    /// rewind replay leaves the channel alone; the ambience channel is not
    /// persisted in saves yet (v0.1), so no state is tracked here.
    pub async fn play_ambient(&mut self, track: &str, fadeout: Option<f32>) {
        if self.replaying() {
            return;
        }
        self.renderer.play_ambient(track, fadeout).await;
    }

    /// Stops the ambience channel, optionally fading it out over `fadeout`
    /// seconds.
    pub async fn stop_ambient(&mut self, fadeout: Option<f32>) {
        if self.replaying() {
            return;
        }
        self.renderer.stop_ambient(fadeout).await;
    }

    /// Plays a one-shot sound effect at `path`.
    pub async fn play_sound(&mut self, path: &str) {
        if self.replaying() {
            return;
        }
        self.renderer.play_sound(path).await;
    }

    /// Plays a one-shot voice line at `path`.
    pub async fn play_voice(&mut self, path: &str) {
        if self.replaying() {
            return;
        }
        self.renderer.play_voice(path).await;
    }

    /// Applies `style` to the dialogue presentation from this point on.
    pub async fn set_style(&mut self, style: &Style) {
        self.renderer.set_style(style).await;
    }

    /// Warms the asset cache for the backdrop `image` with optional `variant`,
    /// in the background.
    pub async fn preload_scene(&mut self, image: &str, variant: Option<&str>) {
        if self.replaying() {
            return;
        }
        let path = self.resolve_image(image, variant);
        self.renderer
            .preload_scene(image, variant, path.as_deref())
            .await;
    }

    /// Warms the asset cache for `character` with optional `expression`, in
    /// the background.
    pub async fn preload_character(&mut self, character: &str, expression: Option<&str>) {
        if self.replaying() {
            return;
        }
        let path = self.resolve_image(character, expression);
        self.renderer
            .preload_character(character, expression, path.as_deref())
            .await;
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

    /// The track playing right now, if any. Checkpoints store it (Ren'Py keeps
    /// music in the save) so a load can resume the soundtrack.
    #[must_use]
    pub fn music(&self) -> Option<&str> {
        self.music.as_deref()
    }
}

/// A gallery tile's caption: the image name without its `cg_` prefix,
/// underscores read as spaces (`cg_street_night` → "street night").
fn gallery_title(name: &str) -> String {
    name.strip_prefix("cg_").unwrap_or(name).replace('_', " ")
}

/// Builder returned by [`Game::scene`]; `.play().await` commits the scene.
pub struct SceneCall<'a, R> {
    game: &'a mut Game<R>,
    image: String,
    variant: Option<String>,
    transition: Option<String>,
}

impl<R: Renderer> SceneCall<'_, R> {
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

    /// Commits the scene to the renderer.
    pub async fn play(&mut self) {
        self.game
            .commit_scene(
                &self.image,
                self.variant.as_deref(),
                self.transition.as_deref(),
            )
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::Game;
    use crate::exec::block_on;
    use crate::journal::JournalEntry;
    use crate::render::{GalleryItem, Renderer, Style, Transform};
    use crate::save::Checkpoint;
    use std::cell::{Cell, RefCell};
    use std::future::Future;
    use std::rc::Rc;

    #[derive(Debug, PartialEq)]
    enum Event {
        Narrate(String),
        Say(String, String),
        Pause,
        Overlay,
        Gallery(Vec<GalleryItem>),
        Scene {
            image: String,
            variant: Option<String>,
            transition: Option<String>,
        },
        SceneDefined(String, String, Option<String>),
        Show(String, Option<String>, Option<String>, Option<String>),
        ShowDefined(
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
        ),
        Hide(String, Option<String>),
        PreloadScene(String, Option<String>, Option<String>),
        PreloadCharacter(String, Option<String>, Option<String>),
        Choose(Option<String>, Vec<String>),
        Music(Option<String>, Option<f32>),
        Ambient(Option<String>, Option<f32>),
        Sound(String),
        Voice(String),
        Style(Style),
        Window(bool),
    }

    #[derive(Default)]
    struct Recorder {
        events: Rc<RefCell<Vec<Event>>>,
        journal: Rc<RefCell<Vec<JournalEntry>>>,
        copied_entries: Rc<Cell<usize>>,
        picks: std::collections::VecDeque<usize>,
        save_requests: std::collections::VecDeque<String>,
        load_requests: std::collections::VecDeque<String>,
        rollback_requests: std::collections::VecDeque<usize>,
        screenshot: Option<Vec<u8>>,
    }

    impl Renderer for Recorder {
        async fn narrate(&mut self, text: &str) {
            self.events
                .borrow_mut()
                .push(Event::Narrate(text.to_string()));
        }
        async fn say(&mut self, speaker: &str, text: &str) {
            self.events
                .borrow_mut()
                .push(Event::Say(speaker.to_string(), text.to_string()));
        }
        async fn pause(&mut self) {
            self.events.borrow_mut().push(Event::Pause);
        }
        async fn overlay(&mut self) {
            self.events.borrow_mut().push(Event::Overlay);
        }
        async fn gallery(&mut self, items: &[GalleryItem]) {
            self.events
                .borrow_mut()
                .push(Event::Gallery(items.to_vec()));
        }
        async fn scene(&mut self, image: &str, variant: Option<&str>, transition: Option<&str>) {
            self.events.borrow_mut().push(Event::Scene {
                image: image.to_string(),
                variant: variant.map(str::to_string),
                transition: transition.map(str::to_string),
            });
        }
        async fn show(
            &mut self,
            character: &str,
            expression: Option<&str>,
            transform: Option<&Transform>,
            transition: Option<&str>,
            _zorder: Option<i32>,
        ) {
            self.events.borrow_mut().push(Event::Show(
                character.to_string(),
                expression.map(str::to_string),
                transform.map(|transform| transform.name.clone()),
                transition.map(str::to_string),
            ));
        }
        async fn scene_defined(&mut self, name: &str, path: &str, transition: Option<&str>) {
            self.events.borrow_mut().push(Event::SceneDefined(
                name.to_string(),
                path.to_string(),
                transition.map(str::to_string),
            ));
        }
        async fn show_defined(
            &mut self,
            character: &str,
            path: &str,
            expression: Option<&str>,
            transform: Option<&Transform>,
            transition: Option<&str>,
            _zorder: Option<i32>,
        ) {
            self.events.borrow_mut().push(Event::ShowDefined(
                character.to_string(),
                path.to_string(),
                expression.map(str::to_string),
                transform.map(|transform| transform.name.clone()),
                transition.map(str::to_string),
            ));
        }
        async fn hide(&mut self, character: &str, transition: Option<&str>) {
            self.events.borrow_mut().push(Event::Hide(
                character.to_string(),
                transition.map(str::to_string),
            ));
        }
        fn preload_scene(
            &mut self,
            image: &str,
            variant: Option<&str>,
            path: Option<&str>,
        ) -> impl Future<Output = ()> {
            self.events.borrow_mut().push(Event::PreloadScene(
                image.to_string(),
                variant.map(str::to_string),
                path.map(str::to_string),
            ));
            std::future::ready(())
        }
        fn preload_character(
            &mut self,
            character: &str,
            expression: Option<&str>,
            path: Option<&str>,
        ) -> impl Future<Output = ()> {
            self.events.borrow_mut().push(Event::PreloadCharacter(
                character.to_string(),
                expression.map(str::to_string),
                path.map(str::to_string),
            ));
            std::future::ready(())
        }
        fn choose(
            &mut self,
            caption: Option<&str>,
            prompts: &[&str],
        ) -> impl Future<Output = usize> {
            std::future::ready({
                self.events.borrow_mut().push(Event::Choose(
                    caption.map(str::to_string),
                    prompts.iter().map(|prompt| (*prompt).to_string()).collect(),
                ));
                self.picks.pop_front().unwrap_or(0)
            })
        }
        async fn play_music(&mut self, track: &str, fadeout: Option<f32>) {
            self.events
                .borrow_mut()
                .push(Event::Music(Some(track.to_string()), fadeout));
        }
        async fn stop_music(&mut self, fadeout: Option<f32>) {
            self.events.borrow_mut().push(Event::Music(None, fadeout));
        }
        async fn play_ambient(&mut self, track: &str, fadeout: Option<f32>) {
            self.events
                .borrow_mut()
                .push(Event::Ambient(Some(track.to_string()), fadeout));
        }
        async fn stop_ambient(&mut self, fadeout: Option<f32>) {
            self.events.borrow_mut().push(Event::Ambient(None, fadeout));
        }
        async fn play_sound(&mut self, path: &str) {
            self.events
                .borrow_mut()
                .push(Event::Sound(path.to_string()));
        }
        async fn play_voice(&mut self, path: &str) {
            self.events
                .borrow_mut()
                .push(Event::Voice(path.to_string()));
        }
        async fn set_style(&mut self, style: &Style) {
            self.events.borrow_mut().push(Event::Style(style.clone()));
        }
        fn set_window_visible(&mut self, visible: bool) {
            self.events.borrow_mut().push(Event::Window(visible));
        }
        fn take_save_request(&mut self) -> Option<String> {
            self.save_requests.pop_front()
        }
        fn take_load_request(&mut self) -> Option<String> {
            self.load_requests.pop_front()
        }
        fn take_rollback_request(&mut self) -> Option<usize> {
            self.rollback_requests.pop_front()
        }
        fn sync_journal(&mut self, entries: &[JournalEntry]) {
            self.copied_entries
                .set(self.copied_entries.get() + entries.len());
            *self.journal.borrow_mut() = entries.to_vec();
        }
        fn update_journal(&mut self, entries: &[JournalEntry], changed_from: usize) {
            let suffix = &entries[changed_from..];
            self.copied_entries
                .set(self.copied_entries.get() + suffix.len());
            let mut mirror = self.journal.borrow_mut();
            mirror.truncate(changed_from);
            mirror.extend_from_slice(suffix);
        }
        fn screenshot(&self) -> Option<Vec<u8>> {
            self.screenshot.clone()
        }
    }

    fn record(picks: &[usize]) -> (Game<Recorder>, Rc<RefCell<Vec<Event>>>) {
        let events = Rc::new(RefCell::new(Vec::new()));
        let recorder = Recorder {
            events: Rc::clone(&events),
            journal: Rc::new(RefCell::new(Vec::new())),
            copied_entries: Rc::default(),
            picks: picks.to_vec().into(),
            save_requests: std::collections::VecDeque::new(),
            load_requests: std::collections::VecDeque::new(),
            rollback_requests: std::collections::VecDeque::new(),
            screenshot: None,
        };
        (Game::with_renderer(recorder), events)
    }

    /// Like [`record`], but hands back the renderer's journal mirror: the
    /// seam the rollback overlay lists utterances through (spec §4.15).
    fn record_journal(picks: &[usize]) -> (Game<Recorder>, Rc<RefCell<Vec<JournalEntry>>>) {
        let journal = Rc::new(RefCell::new(Vec::new()));
        let recorder = Recorder {
            events: Rc::new(RefCell::new(Vec::new())),
            journal: Rc::clone(&journal),
            copied_entries: Rc::default(),
            picks: picks.to_vec().into(),
            save_requests: std::collections::VecDeque::new(),
            load_requests: std::collections::VecDeque::new(),
            rollback_requests: std::collections::VecDeque::new(),
            screenshot: None,
        };
        (Game::with_renderer(recorder), journal)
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
        block_on(async {
            game.narrator("Hi.").await;
            game.say("mei", "Hello.").await;
        });
        assert_eq!(
            *events.borrow(),
            vec![
                Event::Narrate("Hi.".to_string()),
                Event::Say("mei".to_string(), "Hello.".to_string()),
            ]
        );
    }

    #[test]
    fn pause_reaches_the_renderer() {
        let (mut game, events) = record(&[]);
        block_on(async {
            game.pause().await;
        });
        assert_eq!(*events.borrow(), vec![Event::Pause]);
    }

    #[test]
    fn invalid_timed_pauses_never_reach_the_renderer() {
        let (mut game, events) = record(&[]);
        for seconds in [f64::INFINITY, f64::NAN, 1e30, -1.0] {
            block_on(game.pause_for(seconds));
        }
        assert!(events.borrow().is_empty());
        assert!(game.journal().is_empty());
    }

    #[test]
    fn pause_for_reaches_the_renderer() {
        let (mut game, events) = record(&[]);
        block_on(async {
            game.pause_for(2.5).await;
        });
        assert_eq!(*events.borrow(), vec![Event::Pause]);
    }

    #[test]
    fn overlay_reaches_the_renderer() {
        // The `overlay` statement waits on the renderer's save/load overlay
        // (spec §4.12); the call reaches the renderer like every other wait.
        let (mut game, events) = record(&[]);
        block_on(async {
            game.overlay().await;
        });
        assert_eq!(*events.borrow(), vec![Event::Overlay]);
    }

    #[test]
    fn overlay_is_skipped_during_a_rewind_replay() {
        // The overlay is player UI, not story text: a rewind replay never
        // re-opens it, so the wait ends without touching the renderer.
        let (mut game, events) = record(&[]);
        block_on(async {
            game.rollback_to(0);
            game.overlay().await;
        });
        assert_eq!(*events.borrow(), Vec::new());
    }

    #[test]
    fn gallery_lists_every_cg_image_with_its_unlock_state() {
        // The gallery shows one entry per `cg_`-prefixed image definition
        // (spec §4.12b): the title drops the prefix and reads underscores as
        // spaces, plain scene images never appear, and the store is empty in
        // this directory, so every entry stays locked.
        let (mut game, events) = record(&[]);
        game.define_image("cg_street", "assets/scenes/street.png");
        game.define_image("cg_street_night", "assets/scenes/street_night.png");
        game.define_image("title", "assets/scenes/title.png");
        block_on(async {
            game.gallery().await;
        });
        assert_eq!(
            *events.borrow(),
            vec![Event::Gallery(vec![
                GalleryItem {
                    title: "street".to_string(),
                    path: "assets/scenes/street.png".to_string(),
                    unlocked: false,
                },
                GalleryItem {
                    title: "street night".to_string(),
                    path: "assets/scenes/street_night.png".to_string(),
                    unlocked: false,
                },
            ])]
        );
    }

    #[test]
    fn gallery_without_cg_images_lists_nothing() {
        // A story with no `cg_` definitions opens an empty gallery rather
        // than failing (spec §4.12b).
        let (mut game, events) = record(&[]);
        block_on(async {
            game.gallery().await;
        });
        assert_eq!(*events.borrow(), vec![Event::Gallery(vec![])]);
    }

    #[test]
    fn gallery_is_skipped_during_a_rewind_replay() {
        // The gallery is player UI like the overlay: a rewind replay never
        // re-opens it.
        let (mut game, events) = record(&[]);
        game.define_image("cg_street", "art/street.png");
        block_on(async {
            game.rollback_to(0);
            game.gallery().await;
        });
        assert_eq!(*events.borrow(), Vec::new());
    }

    #[test]
    fn scene_commits_when_played() {
        let (mut game, events) = record(&[]);
        block_on(async {
            game.scene("room").at("dusk").with("fade").play().await;
            game.scene("hall").play().await;
        });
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
    fn scene_without_play_commits_nothing() {
        let (mut game, events) = record(&[]);
        {
            let _call = game.scene("room");
        }
        assert!(events.borrow().is_empty());
    }

    #[test]
    fn show_and_hide_carry_their_transition() {
        let (mut game, events) = record(&[]);
        block_on(async {
            game.show("mei", None, None, Some("charachange"), None)
                .await;
            game.hide("mei", Some("charaexit")).await;
        });
        assert_eq!(
            *events.borrow(),
            vec![
                Event::Show(
                    "mei".to_string(),
                    None,
                    None,
                    Some("charachange".to_string()),
                ),
                Event::Hide("mei".to_string(), Some("charaexit".to_string())),
            ]
        );
    }

    #[test]
    fn show_and_hide_render_events() {
        let (mut game, events) = record(&[]);
        block_on(async {
            game.show("mei", Some("neutral"), None, None, None).await;
            game.show("mei", None, None, None, None).await;
            game.hide("mei", None).await;
        });
        assert_eq!(
            *events.borrow(),
            vec![
                Event::Show("mei".to_string(), Some("neutral".to_string()), None, None,),
                Event::Show("mei".to_string(), None, None, None),
                Event::Hide("mei".to_string(), None),
            ]
        );
    }

    #[test]
    fn defined_images_override_the_conventional_lookup() {
        let (mut game, events) = record(&[]);
        game.define_image("eileen happy", "art/happy.png");
        game.define_image("street", "art/street.png");
        block_on(async {
            game.show("eileen", Some("happy"), None, None, None).await;
            game.show("eileen", None, None, None, None).await;
            game.scene("street").play().await;
            game.scene("hall").play().await;
        });
        assert_eq!(
            *events.borrow(),
            vec![
                Event::ShowDefined(
                    "eileen".to_string(),
                    "art/happy.png".to_string(),
                    Some("happy".to_string()),
                    None,
                    None,
                ),
                Event::Show("eileen".to_string(), None, None, None),
                Event::SceneDefined("street".to_string(), "art/street.png".to_string(), None,),
                Event::Scene {
                    image: "hall".to_string(),
                    variant: None,
                    transition: None,
                },
            ]
        );
    }

    #[test]
    fn scene_definitions_prefer_the_specific_key() {
        let (mut game, events) = record(&[]);
        game.define_image("street night", "art/street_night.png");
        block_on(async {
            game.scene("street").at("night").with("fade").play().await;
        });
        assert_eq!(
            *events.borrow(),
            vec![Event::SceneDefined(
                "street".to_string(),
                "art/street_night.png".to_string(),
                Some("fade".to_string()),
            )]
        );
    }

    #[test]
    fn scene_definition_falls_back_to_the_base_name() {
        let (mut game, events) = record(&[]);
        game.define_image("street", "art/street.png");
        block_on(async {
            game.scene("street").at("night").play().await;
        });
        assert_eq!(
            *events.borrow(),
            vec![Event::SceneDefined(
                "street".to_string(),
                "art/street.png".to_string(),
                None,
            )]
        );
    }

    #[test]
    fn redefining_an_image_replaces_its_path() {
        let (mut game, events) = record(&[]);
        game.define_image("street", "art/street_v1.png");
        game.define_image("street", "art/street_v2.png");
        block_on(async {
            game.scene("street").play().await;
        });
        assert_eq!(
            *events.borrow(),
            vec![Event::SceneDefined(
                "street".to_string(),
                "art/street_v2.png".to_string(),
                None,
            )]
        );
    }

    #[test]
    fn menu_passes_prompts_and_returns_choice() {
        let (mut game, events) = record(&[1]);
        let picked = block_on(game.menu(None, &["Ask her name.", "Stay silent."]));
        assert_eq!(picked, 1);
        assert_eq!(
            *events.borrow(),
            vec![Event::Choose(
                None,
                vec!["Ask her name.".to_string(), "Stay silent.".to_string()],
            )]
        );
    }

    #[test]
    fn a_menu_caption_reaches_the_renderer() {
        // The caption is UI text above the choices, not a journal entry: it
        // reaches the renderer but never the journal (spec §4.5).
        let (mut game, events) = record(&[0]);
        let picked = block_on(game.menu(Some("What now?"), &["Ask."]));
        assert_eq!(picked, 0);
        assert_eq!(
            *events.borrow(),
            vec![Event::Choose(
                Some("What now?".to_string()),
                vec!["Ask.".to_string()]
            )]
        );
    }

    #[test]
    fn audio_commands_render_events() {
        let (mut game, events) = record(&[]);
        block_on(async {
            game.play_music("theme.ogg", None).await;
            game.play_sound("click.ogg").await;
            game.play_voice("hello.ogg").await;
            game.stop_music(None).await;
        });
        assert_eq!(
            *events.borrow(),
            vec![
                Event::Music(Some("theme.ogg".to_string()), None),
                Event::Sound("click.ogg".to_string()),
                Event::Voice("hello.ogg".to_string()),
                Event::Music(None, None),
            ]
        );
    }

    #[test]
    fn music_state_tracks_what_plays() {
        let (mut game, _events) = record(&[]);
        assert_eq!(game.music(), None);
        block_on(game.play_music("theme.ogg", None));
        assert_eq!(game.music(), Some("theme.ogg"));
        block_on(game.stop_music(None));
        assert_eq!(game.music(), None);
    }

    #[test]
    fn music_fadeout_reaches_the_renderer() {
        let (mut game, events) = record(&[]);
        block_on(async {
            game.play_music("theme.ogg", Some(1.5)).await;
            game.stop_music(Some(2.0)).await;
        });
        assert!(
            events
                .borrow()
                .contains(&Event::Music(Some("theme.ogg".to_string()), Some(1.5))),
            "the play fadeout duration reaches the renderer"
        );
        assert!(
            events.borrow().contains(&Event::Music(None, Some(2.0))),
            "the stop fadeout duration reaches the renderer"
        );
    }

    #[test]
    fn ambient_fadeout_reaches_the_renderer() {
        let (mut game, events) = record(&[]);
        block_on(async {
            game.play_ambient("crowd.ogg", Some(1.5)).await;
            game.stop_ambient(Some(2.0)).await;
        });
        assert!(
            events
                .borrow()
                .contains(&Event::Ambient(Some("crowd.ogg".to_string()), Some(1.5))),
            "the play fadeout duration reaches the renderer"
        );
        assert!(
            events.borrow().contains(&Event::Ambient(None, Some(2.0))),
            "the stop fadeout duration reaches the renderer"
        );
    }

    #[test]
    fn restore_music_resumes_the_saved_track() {
        let (mut game, events) = record(&[]);
        block_on(game.restore_music(Some("theme.ogg".to_string())));
        assert_eq!(game.music(), Some("theme.ogg"));
        assert!(
            events
                .borrow()
                .contains(&Event::Music(Some("theme.ogg".to_string()), None)),
            "the restored track reaches the renderer"
        );
    }

    #[test]
    fn restore_music_skips_a_track_that_already_plays() {
        let (mut game, events) = record(&[]);
        block_on(game.play_music("theme.ogg", None));
        let before = events.borrow().len();
        block_on(game.restore_music(Some("theme.ogg".to_string())));
        assert_eq!(events.borrow().len(), before, "no restart, no crackle");
    }

    #[test]
    fn restore_music_stops_when_the_save_was_silent() {
        let (mut game, events) = record(&[]);
        block_on(game.play_music("theme.ogg", None));
        block_on(game.restore_music(None));
        assert_eq!(game.music(), None);
        assert!(
            events.borrow().contains(&Event::Music(None, None)),
            "silence reaches the renderer"
        );
    }

    #[test]
    fn restoring_a_legacy_stage_rebuilds_saved_slots_and_default_depth() {
        let (mut game, _) = record(&[]);
        let legacy: Checkpoint =
            serde_json::from_str(r#"{"sprites":[["mei",null],["ken",null]]}"#).unwrap();
        block_on(async {
            game.show("ken", None, None, None, Some(40)).await;
            game.show("mei", None, None, None, Some(20)).await;
            game.restore(legacy.clone()).await;
        });
        assert_eq!(game.snapshot(), legacy);
    }

    #[test]
    fn rollback_restores_sprite_depth_at_the_replayed_line() {
        let (mut game, _) = record(&[]);
        block_on(async {
            game.scene("street").play().await;
            game.show("mei", None, None, None, Some(-2)).await;
            game.narrator("first").await;
            game.show("mei", None, None, None, Some(5)).await;
            game.narrator("second").await;
            game.rollback_to(0);
            game.scene("street").play().await;
            game.show("mei", None, None, None, Some(-2)).await;
            game.narrator("first").await;
            assert_eq!(game.snapshot().zorders.get("mei"), Some(&-2));
        });
    }

    #[test]
    fn zorder_survives_expression_changes_and_restore_until_hidden() {
        let (mut game, _) = record(&[]);
        block_on(async {
            game.show("mei", None, None, None, Some(-2)).await;
            game.show("mei", Some("happy"), None, None, None).await;
            let saved = game.snapshot();
            assert_eq!(saved.zorders.get("mei"), Some(&-2));
            game.show("mei", None, None, None, Some(8)).await;
            game.restore(saved).await;
            assert_eq!(game.snapshot().zorders.get("mei"), Some(&-2));
            game.hide("mei", None).await;
            game.show("mei", None, None, None, None).await;
            assert_eq!(game.snapshot().zorders.get("mei"), None);
        });
    }

    #[test]
    fn snapshot_captures_the_picture_and_soundtrack() {
        let (mut game, _events) = record(&[]);
        block_on(async {
            game.scene("street").at("night").play().await;
            game.show("mei", Some("happy"), None, None, None).await;
            game.play_music("theme.ogg", None).await;
        });
        let snapshot = game.snapshot();
        assert_eq!(snapshot.music.as_deref(), Some("theme.ogg"));
        assert_eq!(
            snapshot.scene,
            Some(("street".to_string(), Some("night".to_string())))
        );
        assert_eq!(
            snapshot.sprites,
            vec![("mei".to_string(), Some("happy".to_string()))]
        );
    }

    #[test]
    fn restore_rebuilds_the_saved_picture() {
        let (mut game, events) = record(&[]);
        block_on(async {
            game.scene("menu").play().await;
            game.show("rin", None, None, None, None).await;
        });
        let checkpoint = Checkpoint {
            music: Some("theme.ogg".to_string()),
            scene: Some(("office".to_string(), None)),
            sprites: vec![("mei".to_string(), Some("happy".to_string()))],
            ..Checkpoint::default()
        };
        block_on(game.restore(checkpoint));
        assert!(
            events.borrow().contains(&Event::Scene {
                image: "office".to_string(),
                variant: None,
                transition: None,
            }),
            "the backdrop is rebuilt"
        );
        assert!(
            events.borrow().contains(&Event::Show(
                "mei".to_string(),
                Some("happy".to_string()),
                None,
                None,
            )),
            "the saved sprite comes back"
        );
        // rin was on stage but not in the save: the rebuilt scene empties the
        // stage, so the only sprite left is the one the save carried.
        assert_eq!(
            game.snapshot().sprites,
            vec![("mei".to_string(), Some("happy".to_string()))],
            "the stage ends up exactly as the save left it"
        );
        assert_eq!(game.music(), Some("theme.ogg"));
    }

    #[test]
    fn restore_clears_sprites_when_the_save_had_none() {
        let (mut game, events) = record(&[]);
        block_on(game.show("rin", None, None, None, None));
        block_on(game.restore(Checkpoint::default()));
        assert!(
            events
                .borrow()
                .contains(&Event::Hide("rin".to_string(), None)),
            "the stage empties to match the save"
        );
    }

    #[test]
    fn transforms_reach_the_renderer() {
        let (mut game, events) = record(&[]);
        game.define_transform(Transform {
            name: "center".to_string(),
            xalign: Some(0.5),
            ..Transform::default()
        });
        game.define_transform(Transform {
            name: "big".to_string(),
            zoom: Some(2.0),
            ..Transform::default()
        });
        block_on(async {
            game.show("mei", None, Some("center"), None, None).await;
            game.show("mei", Some("happy"), Some("big"), None, None)
                .await;
            game.show("mei", None, Some("nowhere"), None, None).await;
            game.show("mei", None, None, None, None).await;
        });
        assert_eq!(
            *events.borrow(),
            vec![
                Event::Show("mei".to_string(), None, Some("center".to_string()), None),
                Event::Show(
                    "mei".to_string(),
                    Some("happy".to_string()),
                    Some("big".to_string()),
                    None,
                ),
                Event::Show("mei".to_string(), None, None, None),
                Event::Show("mei".to_string(), None, None, None),
            ]
        );
    }

    #[test]
    fn language_translates_narrator_and_say() {
        let (mut game, events) = record(&[]);
        game.define_table("ru", &[("Hi.", "Привет.")]);
        game.set_language("ru");
        block_on(async {
            game.narrator("Hi.").await;
            game.say("mei", "Hi.").await;
        });
        assert_eq!(
            *events.borrow(),
            vec![
                Event::Narrate("Привет.".to_string()),
                Event::Say("mei".to_string(), "Привет.".to_string()),
            ]
        );
    }

    #[test]
    fn text_without_language_passes_through() {
        let (mut game, events) = record(&[]);
        game.define_table("ru", &[("Hi.", "Привет.")]);
        block_on(async {
            game.narrator("Hi.").await;
        });
        assert_eq!(*events.borrow(), vec![Event::Narrate("Hi.".to_string())]);
    }

    #[test]
    fn unknown_key_passes_through() {
        let (mut game, events) = record(&[]);
        game.define_table("ru", &[("Hi.", "Привет.")]);
        game.set_language("ru");
        block_on(async {
            game.narrator("Bye.").await;
        });
        assert_eq!(*events.borrow(), vec![Event::Narrate("Bye.".to_string())]);
    }

    #[test]
    fn redefining_a_table_replaces_it() {
        let (mut game, events) = record(&[]);
        game.define_table("ru", &[("Hi.", "Привет1.")]);
        game.define_table("ru", &[("Hi.", "Привет2.")]);
        game.set_language("ru");
        block_on(async {
            game.narrator("Hi.").await;
        });
        assert_eq!(
            *events.borrow(),
            vec![Event::Narrate("Привет2.".to_string())]
        );
    }

    #[test]
    fn menu_translates_prompts() {
        let (mut game, events) = record(&[0]);
        game.define_table("ru", &[("Go.", "Идти.")]);
        game.set_language("ru");
        let picked = block_on(game.menu(None, &["Go."]));
        assert_eq!(picked, 0);
        assert_eq!(
            *events.borrow(),
            vec![Event::Choose(None, vec!["Идти.".to_string()])]
        );
    }

    #[test]
    fn set_style_reaches_the_renderer() {
        let (mut game, events) = record(&[]);
        block_on(async {
            game.set_style(&Style {
                name: "dark".to_string(),
                size: Some(28.0),
                ..Style::default()
            })
            .await;
        });
        assert_eq!(
            *events.borrow(),
            vec![Event::Style(Style {
                name: "dark".to_string(),
                size: Some(28.0),
                ..Style::default()
            })]
        );
    }

    #[test]
    fn default_game_is_ready_to_begin() {
        let mut game = Game::default();
        assert!(!game.jump_pending());
        game.begin("start");
        assert_eq!(game.take_label(), Some("start".to_string()));
    }

    #[test]
    fn save_and_load_requests_delegate_to_the_renderer() {
        let mut game = Game::with_renderer(Recorder {
            events: Rc::new(RefCell::new(Vec::new())),
            journal: Rc::new(RefCell::new(Vec::new())),
            copied_entries: Rc::default(),
            picks: std::collections::VecDeque::new(),
            save_requests: vec!["1".to_string()].into(),
            load_requests: vec!["2".to_string()].into(),
            rollback_requests: std::collections::VecDeque::new(),
            screenshot: Some(vec![1, 2, 3]),
        });
        assert_eq!(game.take_save_request(), Some("1".to_string()));
        assert_eq!(game.take_save_request(), None);
        assert_eq!(game.take_load_request(), Some("2".to_string()));
        assert_eq!(game.take_load_request(), None);
        assert_eq!(game.screenshot(), Some(vec![1, 2, 3]));
    }

    #[test]
    fn the_terminal_renderer_reports_no_requests() {
        let mut game = Game::new();
        assert_eq!(game.take_save_request(), None);
        assert_eq!(game.take_load_request(), None);
        assert_eq!(game.take_rollback_request(), None);
        assert_eq!(game.screenshot(), None);
    }

    #[test]
    fn preload_scene_reaches_the_renderer() {
        let (mut game, events) = record(&[]);
        block_on(game.preload_scene("street", Some("night")));
        assert!(events.borrow().contains(&Event::PreloadScene(
            "street".to_string(),
            Some("night".to_string()),
            None
        )));
    }

    #[test]
    fn preload_scene_resolves_image_definitions() {
        let (mut game, events) = record(&[]);
        game.define_image("street night", "art/street.png");
        block_on(game.preload_scene("street", Some("night")));
        assert!(events.borrow().contains(&Event::PreloadScene(
            "street".to_string(),
            Some("night".to_string()),
            Some("art/street.png".to_string())
        )));
    }

    #[test]
    fn preload_character_reaches_the_renderer() {
        let (mut game, events) = record(&[]);
        block_on(game.preload_character("mei", Some("happy")));
        assert!(events.borrow().contains(&Event::PreloadCharacter(
            "mei".to_string(),
            Some("happy".to_string()),
            None
        )));
    }

    #[test]
    fn rollback_requests_delegate_to_the_renderer() {
        let mut game = Game::with_renderer(Recorder {
            events: Rc::new(RefCell::new(Vec::new())),
            journal: Rc::new(RefCell::new(Vec::new())),
            copied_entries: Rc::default(),
            picks: std::collections::VecDeque::new(),
            save_requests: std::collections::VecDeque::new(),
            load_requests: std::collections::VecDeque::new(),
            rollback_requests: vec![3usize].into(),
            screenshot: None,
        });
        assert_eq!(game.take_rollback_request(), Some(3));
        assert_eq!(game.take_rollback_request(), None);
    }

    #[test]
    fn rollback_stops_playing_the_current_dialogue_run() {
        let events = Rc::new(RefCell::new(Vec::new()));
        let mut game = Game::with_renderer(Recorder {
            events: Rc::clone(&events),
            rollback_requests: [0].into(),
            ..Recorder::default()
        });

        let rewound = block_on(crate::dialogue::play(
            &mut game,
            "scene",
            &mut (),
            &[(None, "First."), (Some("mei"), "Second.")],
        ));

        assert!(rewound);
        assert_eq!(*events.borrow(), [Event::Narrate("First.".to_string())]);
        assert_eq!(game.take_label().as_deref(), Some("start"));
    }

    #[test]
    fn script_runs_narration_say_and_pauses_in_order() {
        let (mut game, events) = record(&[]);
        let done = block_on(crate::script::run(
            &mut game,
            "start",
            &mut (),
            &[
                crate::script::Step::Narrator("One."),
                crate::script::Step::Say("mei", "Two."),
                crate::script::Step::Pause(None),
                crate::script::Step::Pause(Some(2.5)),
            ],
        ));
        assert!(!done);
        assert_eq!(
            *events.borrow(),
            [
                Event::Narrate("One.".to_string()),
                Event::Say("mei".to_string(), "Two.".to_string()),
                Event::Pause,
                Event::Pause,
            ]
        );
        assert_eq!(game.journal().len(), 4);
    }

    #[test]
    fn script_stops_playing_when_a_rollback_arrives() {
        let events = Rc::new(RefCell::new(Vec::new()));
        let mut game = Game::with_renderer(Recorder {
            events: Rc::clone(&events),
            rollback_requests: [0].into(),
            ..Recorder::default()
        });

        let rewound = block_on(crate::script::run(
            &mut game,
            "scene",
            &mut (),
            &[
                crate::script::Step::Narrator("First."),
                crate::script::Step::Narrator("Second."),
            ],
        ));

        assert!(rewound);
        assert_eq!(*events.borrow(), [Event::Narrate("First.".to_string())]);
    }

    #[test]
    fn long_history_sends_only_changed_entries_to_the_renderer() {
        let journal = Rc::new(RefCell::new(Vec::new()));
        let copied_entries = Rc::new(Cell::new(0));
        let mut game = Game::with_renderer(Recorder {
            journal: Rc::clone(&journal),
            copied_entries: Rc::clone(&copied_entries),
            picks: [1].into(),
            ..Recorder::default()
        });

        block_on(async {
            for _ in 0..1024 {
                game.narrator("One.").await;
            }
            assert_eq!(game.menu(None, &["Go.", "Stay."]).await, 1);
        });
        assert_eq!(*journal.borrow(), game.journal().entries());
        assert_eq!(journal.borrow().last().expect("menu").choice, Some(1));
        assert_eq!(copied_entries.get(), 1026);

        game.rollback_to(2);
        assert_eq!(journal.borrow().len(), 2);
        let rewound = block_on(crate::dialogue::play(
            &mut game,
            "start",
            &mut (),
            &[(None, "One."), (None, "One."), (None, "Replayed.")],
        ));
        assert!(!rewound);
        assert_eq!(*journal.borrow(), game.journal().entries());
        assert_eq!(copied_entries.get(), 1027);

        game.reset_journal(42, None);
        assert!(journal.borrow().is_empty());
        assert_eq!(copied_entries.get(), 1027);
    }

    #[test]
    fn every_input_statement_joins_the_journal() {
        let (mut game, _events) = record(&[1]);
        block_on(game.narrator("One."));
        block_on(game.say("mei", "Two."));
        block_on(game.pause());
        let picked = block_on(game.menu(None, &["Go.", "Stay."]));
        assert_eq!(picked, 1);
        let journal = game.journal();
        assert_eq!(journal.len(), 4);
        assert_eq!(journal.entries()[0], JournalEntry::narrator("One."));
        assert_eq!(journal.entries()[1], JournalEntry::say("mei", "Two."));
        assert_eq!(journal.entries()[2], JournalEntry::pause());
        let mut menu_entry = JournalEntry::menu("Go. / Stay.");
        menu_entry.choice = Some(1);
        assert_eq!(journal.entries()[3], menu_entry);
    }

    #[test]
    fn a_timed_pause_joins_the_journal_like_a_click_pause() {
        let (mut game, _events) = record(&[]);
        block_on(game.pause_for(2.5));
        assert_eq!(game.journal().len(), 1);
        assert_eq!(game.journal().entries()[0], JournalEntry::pause());
    }

    #[test]
    fn rollback_replays_silently_and_syncs_at_the_target() {
        let (mut game, events) = record(&[]);
        block_on(game.scene("room").play());
        block_on(game.show("mei", Some("happy"), None, None, None));
        block_on(game.narrator("One."));
        block_on(game.say("mei", "Two."));
        block_on(game.narrator("Three."));
        assert_eq!(events.borrow().len(), 5);
        game.rollback_to(1);
        events.borrow_mut().clear();
        block_on(game.scene("room").play());
        block_on(game.show("mei", Some("happy"), None, None, None));
        block_on(game.narrator("One."));
        block_on(game.say("mei", "Two."));
        block_on(game.narrator("Three."));
        assert_eq!(
            *events.borrow(),
            vec![
                Event::Scene {
                    image: "room".to_string(),
                    variant: None,
                    transition: None,
                },
                Event::Hide("mei".to_string(), None),
                Event::Show("mei".to_string(), Some("happy".to_string()), None, None,),
                Event::Say("mei".to_string(), "Two.".to_string()),
                Event::Narrate("Three.".to_string()),
            ]
        );
        assert_eq!(game.journal().len(), 3);
    }

    #[test]
    fn a_rolled_back_menu_asks_again_and_records_the_new_choice() {
        let (mut game, events) = record(&[0, 1]);
        block_on(game.narrator("Intro."));
        let first = block_on(game.menu(None, &["Go.", "Stay."]));
        assert_eq!(first, 0);
        block_on(game.narrator("End."));
        game.rollback_to(1);
        events.borrow_mut().clear();
        block_on(game.narrator("Intro."));
        let picked = block_on(game.menu(None, &["Go.", "Stay."]));
        assert_eq!(picked, 1);
        assert_eq!(
            *events.borrow(),
            vec![Event::Choose(
                None,
                vec!["Go.".to_string(), "Stay.".to_string()],
            )]
        );
        assert_eq!(game.journal().len(), 2);
        assert_eq!(game.journal().entries()[1].choice, Some(1));
    }

    #[test]
    fn replay_leaves_the_soundtrack_alone() {
        let (mut game, events) = record(&[]);
        block_on(game.play_music("theme.ogg", None));
        block_on(game.narrator("One."));
        game.rollback_to(0);
        events.borrow_mut().clear();
        block_on(game.play_music("theme.ogg", None));
        block_on(game.narrator("One."));
        assert_eq!(*events.borrow(), vec![Event::Narrate("One.".to_string())]);
        assert_eq!(game.music(), Some("theme.ogg"));
    }

    #[test]
    fn replay_keeps_a_scene_and_sprites_off_screen() {
        let (mut game, events) = record(&[]);
        block_on(game.narrator("One."));
        game.rollback_to(0);
        events.borrow_mut().clear();
        block_on(game.scene("room").play());
        block_on(game.show("mei", None, None, None, None));
        block_on(game.hide("rin", None));
        block_on(game.narrator("Two."));
        assert_eq!(
            *events.borrow(),
            vec![
                Event::Scene {
                    image: "room".to_string(),
                    variant: None,
                    transition: None,
                },
                Event::Show("mei".to_string(), None, None, None),
                Event::Narrate("Two.".to_string()),
            ]
        );
    }

    #[test]
    fn the_journal_mirrors_to_the_renderer() {
        let (mut game, mirror) = record_journal(&[]);
        block_on(game.narrator("One."));
        assert_eq!(*mirror.borrow(), vec![JournalEntry::narrator("One.")]);
        block_on(game.say("mei", "Two."));
        assert_eq!(
            *mirror.borrow(),
            vec![
                JournalEntry::narrator("One."),
                JournalEntry::say("mei", "Two."),
            ]
        );
    }

    #[test]
    fn a_rollback_truncates_the_renderer_mirror() {
        let (mut game, mirror) = record_journal(&[]);
        block_on(game.narrator("One."));
        block_on(game.say("mei", "Two."));
        game.rollback_to(1);
        assert_eq!(*mirror.borrow(), vec![JournalEntry::narrator("One.")]);
    }

    #[test]
    fn a_menu_records_its_choice_in_the_renderer_mirror() {
        let (mut game, mirror) = record_journal(&[1]);
        let picked = block_on(game.menu(None, &["Go.", "Stay."]));
        assert_eq!(picked, 1);
        let entries = mirror.borrow();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].choice, Some(1));
    }

    #[test]
    fn a_scene_clears_the_sprites_on_stage() {
        // Ren'Py semantics: `scene` empties the stage. A sprite shown before
        // a new scene is gone afterwards — the tracked picture (and the save
        // it feeds) must not keep a character the new scene removed.
        let (mut game, events) = record(&[]);
        block_on(async {
            game.show("mei", None, None, None, None).await;
            game.scene("office").play().await;
        });
        assert_eq!(
            game.snapshot().sprites,
            Vec::new(),
            "the scene clears the stage"
        );
        assert!(
            events.borrow().contains(&Event::Scene {
                image: "office".to_string(),
                variant: None,
                transition: None,
            }),
            "the new scene reaches the renderer"
        );
    }

    #[test]
    fn rolling_back_before_a_sprite_appears_leaves_the_stage_empty() {
        // Bug: rolling back to a point before a character was shown left the
        // sprite on stage. At the rollback target the stage holds only the
        // sprites the story had shown by then — none, when the sprite comes
        // later.
        let (mut game, _events) = record(&[]);
        block_on(async {
            game.scene("street").play().await;
            game.narrator("intro").await; // entry 0
            game.show("mei", None, None, None, None).await;
            game.narrator("with mei").await; // entry 1
        });
        game.rollback_to(0);
        // The story replays from the start, stopping at the target.
        block_on(game.scene("street").play());
        block_on(game.narrator("intro"));
        assert_eq!(
            game.snapshot().sprites,
            Vec::new(),
            "at the rollback target the sprite is not on stage yet"
        );
        // Past the target the story shows mei again, live.
        block_on(async {
            game.show("mei", None, None, None, None).await;
            game.narrator("with mei").await;
        });
        assert_eq!(
            game.snapshot().sprites,
            vec![("mei".to_string(), None)],
            "the sprite returns once the story reaches it again"
        );
    }

    #[test]
    fn the_main_menu_stays_out_of_the_rollback_journal() {
        // Bug: the main menu's menu statement was journaled as entry 0, so a
        // rollback to entry 0 rewound into the title screen. The main menu is
        // not story text: its choice is remembered, but it never enters the
        // journal — there is nothing to roll back to.
        let (mut game, _events) = record(&[0]);
        block_on(async {
            game.set_main_menu(true);
            game.menu(None, &["New Game", "Gallery", "Load Game"]).await;
            game.set_main_menu(false);
            game.narrator("The story begins.").await;
        });
        assert_eq!(
            game.journal().len(),
            1,
            "only the story's own input statements are journaled"
        );
        assert_eq!(game.journal().entries()[0].text, "The story begins.");
    }

    #[test]
    fn window_hide_and_show_toggle_the_textbox() {
        // `window hide` removes the dialogue textbox, `window show` restores
        // it; neither is story text, so neither enters the journal.
        let (mut game, events) = record(&[]);
        block_on(async {
            game.hide_window();
            game.narrator("A line shown without a textbox.").await;
            game.show_window();
        });
        assert_eq!(
            *events.borrow(),
            vec![
                Event::Window(false),
                Event::Narrate("A line shown without a textbox.".to_string()),
                Event::Window(true),
            ],
            "hide then show reach the renderer in order"
        );
        assert_eq!(
            game.journal().len(),
            1,
            "the narrator line is journaled; the window toggles are not"
        );
    }

    #[test]
    fn a_rewind_replay_passes_the_main_menu_silently() {
        // During a replay the story runs past the main menu again: it must
        // answer with the choice the player originally made — without asking
        // again and without touching the journal.
        let (mut game, events) = record(&[0]);
        block_on(async {
            game.set_main_menu(true);
            game.menu(None, &["New Game", "Gallery", "Load Game"]).await;
            game.set_main_menu(false);
            game.narrator("The story begins.").await;
        });
        game.rollback_to(0);
        events.borrow_mut().clear();
        block_on(async {
            game.set_main_menu(true);
            let choice = game.menu(None, &["New Game", "Gallery", "Load Game"]).await;
            assert_eq!(choice, 0, "the replay answers with the original choice");
            game.set_main_menu(false);
            game.narrator("The story begins.").await;
        });
        assert!(
            !events
                .borrow()
                .iter()
                .any(|event| matches!(event, Event::Choose(_, _))),
            "the replay does not re-ask the main menu"
        );
        assert_eq!(
            game.journal().len(),
            1,
            "the main menu stays out of the journal through the replay"
        );
    }

    /// The registry gates loads only once configured: a game that never
    /// registered knows every label, a registered game only its own.
    #[test]
    fn the_label_registry_gates_only_what_it_was_configured_with() {
        let game = Game::new();
        assert!(game.knows_label("anything"));
        let mut game = Game::new();
        game.register_labels(&["start", "end"]);
        assert!(game.knows_label("start"));
        assert!(game.knows_label("end"));
        assert!(!game.knows_label("ghost"));
    }
}
