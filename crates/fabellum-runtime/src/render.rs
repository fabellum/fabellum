// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Rendering seam: how story text reaches the player.

use crate::journal::JournalEntry;
use std::future::Future;

/// A reusable sprite placement defined by `transform NAME:` (spec §4.3b).
///
/// Every property is optional; a missing property keeps the renderer's
/// default. Values are static in v0.1 — animated tweens come later.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Transform {
    /// The definition name used by `show ... at NAME`.
    pub name: String,
    /// Horizontal anchor of the sprite, from 0.0 (left) to 1.0 (right).
    pub xalign: Option<f32>,
    /// Vertical anchor of the sprite, from 0.0 (top) to 1.0 (bottom).
    pub yalign: Option<f32>,
    /// Scale factor: 1.0 is the sprite's natural size.
    pub zoom: Option<f32>,
    /// Rotation in degrees, clockwise.
    pub rotate: Option<f32>,
    /// Opacity: 1.0 is fully opaque, 0.0 is invisible.
    pub alpha: Option<f32>,
}

/// A named textbox style defined by `style NAME:` (spec §4.3c).
///
/// Every property is optional; a missing property keeps the renderer's
/// default. Styles apply from the statement onward, like `music`: restating
/// a style replaces it for everything that follows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Style {
    /// The definition name used by `style NAME:`.
    pub name: String,
    /// Dialogue text size in pixels.
    pub size: Option<f32>,
    /// Dialogue text color as RGB fractions in `0.0..=1.0`.
    pub color: Option<[f32; 3]>,
    /// Speaker name color as RGB fractions in `0.0..=1.0`.
    pub speaker: Option<[f32; 3]>,
    /// Textbox background color as RGB fractions in `0.0..=1.0`.
    pub background: Option<[f32; 3]>,
    /// Textbox background opacity: 1.0 is fully opaque, 0.0 is invisible.
    pub alpha: Option<f32>,
    /// Vertical anchor of the textbox, from 0.0 (top) to 1.0 (bottom).
    pub yalign: Option<f32>,
}

/// One entry of the CG gallery (spec §4.12b): a `cg_`-prefixed image
/// definition, its title (the name without the prefix), and whether the
/// achievement store has unlocked it yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GalleryItem {
    /// The tile's caption: the image name without its `cg_` prefix.
    pub title: String,
    /// The image's asset path, viewed full-screen once unlocked.
    pub path: String,
    /// Whether the achievement store holds the image's name.
    pub unlocked: bool,
}

/// Receives everything the story shows; implemented by the terminal renderer,
/// the graphics renderer (`fabellum-video`), and test or embedding recorders.
///
/// Methods are async: a graphics renderer suspends between frames (waiting
/// for a click or a menu pick), while the terminal renderer completes every
/// call without suspending.
pub trait Renderer {
    /// Shows narration text.
    fn narrate(&mut self, text: &str) -> impl Future<Output = ()>;
    /// Shows one character's line.
    fn say(&mut self, speaker: &str, text: &str) -> impl Future<Output = ()>;
    /// Waits for the player to advance, showing nothing new (spec §4.4b).
    fn pause(&mut self) -> impl Future<Output = ()>;
    /// Waits up to `seconds` for the player to advance, showing nothing new
    /// (spec §4.4b). Renderers that cannot time the wait fall back to the
    /// click wait; the graphics backend also lets input cut it short.
    fn pause_for(&mut self, _seconds: f64) -> impl Future<Output = ()> {
        self.pause()
    }
    /// Shows a scene with optional variant and transition.
    fn scene(
        &mut self,
        image: &str,
        variant: Option<&str>,
        transition: Option<&str>,
    ) -> impl Future<Output = ()>;
    /// Puts `character` on stage with an optional expression, transform, and
    /// transition.
    fn show(
        &mut self,
        character: &str,
        expression: Option<&str>,
        transform: Option<&Transform>,
        transition: Option<&str>,
    ) -> impl Future<Output = ()>;
    /// Shows the scene registered under `name` by `image NAME = "path"`;
    /// `path` overrides the conventional asset lookup. The default ignores
    /// the path and renders the scene conventionally.
    fn scene_defined(
        &mut self,
        name: &str,
        _path: &str,
        transition: Option<&str>,
    ) -> impl Future<Output = ()> {
        self.scene(name, None, transition)
    }
    /// Shows the sprite registered under `name` by `image NAME = "path"` for
    /// `character`; `path` overrides the conventional asset lookup. The
    /// default ignores the path and shows the character conventionally.
    fn show_defined(
        &mut self,
        character: &str,
        _path: &str,
        expression: Option<&str>,
        transform: Option<&Transform>,
        transition: Option<&str>,
    ) -> impl Future<Output = ()> {
        self.show(character, expression, transform, transition)
    }
    /// Takes `character` off stage, optionally through `transition`.
    fn hide(&mut self, character: &str, transition: Option<&str>) -> impl Future<Output = ()>;
    /// Presents the menu and returns the chosen index.
    fn choose(&mut self, prompts: &[&str]) -> impl Future<Output = usize>;
    /// Opens the save/load overlay and waits until the player closes it or
    /// requests a load or rollback (spec §4.12); renderers without an overlay
    /// complete immediately (default).
    fn overlay(&mut self) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Opens the CG gallery for `items` and waits until the player is done
    /// with it (spec §4.12b); renderers without a gallery complete immediately
    /// (default).
    fn gallery(&mut self, _items: &[GalleryItem]) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Switches renderer mode: `true` is main-menu mode (Esc asks before
    /// quitting), `false` is in-game mode (Esc opens the overlay). Renderers
    /// without an overlay ignore it (default).
    fn set_main_menu(&mut self, _on: bool) {}
    /// Takes the overlay's pending save request (the slot to save to),
    /// clearing it; renderers without an overlay report none (default).
    #[must_use]
    fn take_save_request(&mut self) -> Option<String> {
        None
    }
    /// Takes the overlay's pending load request (the slot to load from),
    /// clearing it; the default reports none.
    #[must_use]
    fn take_load_request(&mut self) -> Option<String> {
        None
    }
    /// Takes the overlay's pending rollback request (the journal index to
    /// rewind to), clearing it; renderers without an overlay report none
    /// (default).
    #[must_use]
    fn take_rollback_request(&mut self) -> Option<usize> {
        None
    }
    /// Re-enters the wait at the current story point: the overlay check calls
    /// this right after writing a save, so saving never advances the story —
    /// the player is still reading the line. Renderers without a window
    /// complete immediately (default).
    fn rewait(&mut self) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Mirrors the rollback journal to the renderer so its overlay can list
    /// utterances (spec §4.15); renderers without an overlay ignore it
    /// (default no-op).
    fn sync_journal(&mut self, _entries: &[JournalEntry]) {}
    /// Grabs the current frame as PNG bytes for a save thumbnail; renderers
    /// without a window report none (default).
    #[must_use]
    fn screenshot(&self) -> Option<Vec<u8>> {
        None
    }
    /// Starts looping background music at `track`; renderers without audio
    /// ignore it (default no-op).
    fn play_music(&mut self, _track: &str) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Stops the background music (default no-op).
    fn stop_music(&mut self) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Plays a one-shot sound effect at `path`; renderers without audio
    /// ignore it (default no-op).
    fn play_sound(&mut self, _path: &str) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Plays a one-shot voice line at `path`; renderers without audio
    /// ignore it (default no-op). Voice lives on its own method so backends
    /// can treat it differently from sound effects (separate channel, ducking).
    fn play_voice(&mut self, _path: &str) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Applies `style` to the dialogue presentation from this point on;
    /// renderers that cannot restyle ignore it (default no-op).
    fn set_style(&mut self, _style: &Style) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Warms the asset cache for the backdrop `image` with optional `variant`,
    /// in the background. `path` overrides asset resolution when the image is
    /// defined explicitly; renderers without a texture cache ignore it
    /// (default no-op).
    fn preload_scene(
        &mut self,
        _image: &str,
        _variant: Option<&str>,
        _path: Option<&str>,
    ) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Warms the asset cache for `character` with optional `expression`, in
    /// the background. `path` overrides asset resolution when the character is
    /// defined explicitly; renderers without a texture cache ignore it
    /// (default no-op).
    fn preload_character(
        &mut self,
        _character: &str,
        _expression: Option<&str>,
        _path: Option<&str>,
    ) -> impl Future<Output = ()> {
        std::future::ready(())
    }
}

/// Renders to the terminal: text to stdout, choices from stdin.
///
/// Waiting for the player is a genuine suspension: stdin reads run on
/// tokio's blocking pool while the story task parks. Terminal stories run
/// under [`crate::exec::block_on`].
#[derive(Default)]
pub struct TerminalRenderer {
    /// The slot the text overlay asked to load, waiting for the generated
    /// overlay check to consume it (spec §4.12).
    pending_load: Option<String>,
}

/// Appends ` (expression)`, ` at transform`, and ` with transition` details
/// to a show line.
fn show_details(
    line: &mut String,
    expression: Option<&str>,
    transform: Option<&Transform>,
    transition: Option<&str>,
) {
    if let Some(expression) = expression {
        line.push_str(" (");
        line.push_str(expression);
        line.push(')');
    }
    if let Some(transform) = transform {
        line.push_str(" at ");
        line.push_str(&transform.name);
    }
    if let Some(transition) = transition {
        line.push_str(" with ");
        line.push_str(transition);
    }
}

impl Renderer for TerminalRenderer {
    async fn narrate(&mut self, text: &str) {
        println!("{text}");
    }
    async fn say(&mut self, speaker: &str, text: &str) {
        println!("{speaker}: {text}");
    }
    async fn pause(&mut self) {
        // Ren'Py parity: a pause prints nothing — it only waits for the
        // player. EOF ends the story quietly, like a declined menu.
        if read_stdin_line().await.is_none() {
            std::process::exit(0);
        }
    }
    async fn pause_for(&mut self, seconds: f64) {
        // The timer is the advance in the terminal: the pause waits out the
        // duration even without input (spec §4.4b). `from_secs_f64` panics on
        // negatives, so the duration is clamped to zero.
        let duration = std::time::Duration::from_secs_f64(seconds.max(0.0));
        tokio::time::sleep(duration).await;
    }
    async fn scene(&mut self, image: &str, variant: Option<&str>, transition: Option<&str>) {
        let mut line = format!("[scene: {image}");
        if let Some(variant) = variant {
            line.push_str(" at ");
            line.push_str(variant);
        }
        if let Some(transition) = transition {
            line.push_str(" with ");
            line.push_str(transition);
        }
        line.push(']');
        println!("{line}");
    }
    async fn show(
        &mut self,
        character: &str,
        expression: Option<&str>,
        transform: Option<&Transform>,
        transition: Option<&str>,
    ) {
        let mut line = format!("[show {character}");
        show_details(&mut line, expression, transform, transition);
        line.push(']');
        println!("{line}");
    }
    async fn scene_defined(&mut self, name: &str, path: &str, transition: Option<&str>) {
        let mut line = format!("[scene: {name} = {path}");
        if let Some(transition) = transition {
            line.push_str(" with ");
            line.push_str(transition);
        }
        line.push(']');
        println!("{line}");
    }
    async fn show_defined(
        &mut self,
        character: &str,
        path: &str,
        expression: Option<&str>,
        transform: Option<&Transform>,
        transition: Option<&str>,
    ) {
        let mut line = format!("[show {character} = {path}");
        show_details(&mut line, expression, transform, transition);
        line.push(']');
        println!("{line}");
    }
    async fn hide(&mut self, character: &str, transition: Option<&str>) {
        let mut line = format!("[hide {character}");
        if let Some(transition) = transition {
            line.push_str(" with ");
            line.push_str(transition);
        }
        line.push(']');
        println!("{line}");
    }
    async fn choose(&mut self, prompts: &[&str]) -> usize {
        read_choice(prompts).await
    }
    /// The terminal overlay is a text slot list: pick a slot to load from,
    /// or back out without loading (spec §4.12). The picked slot becomes
    /// the load request the generated overlay check consumes.
    async fn overlay(&mut self) {
        let slots = crate::save::slots();
        let mut prompts: Vec<String> = Vec::with_capacity(slots.len() + 1);
        prompts.push("Back".to_string());
        for slot in &slots {
            prompts.push(format!("Load slot {}", slot.slot));
        }
        let refs: Vec<&str> = prompts.iter().map(String::as_str).collect();
        let picked = read_choice(&refs).await;
        if picked > 0 {
            self.pending_load = Some(slots[picked - 1].slot.clone());
        }
    }
    fn take_load_request(&mut self) -> Option<String> {
        self.pending_load.take()
    }
    /// The terminal gallery is a text list (spec §4.12b): one line per CG,
    /// locked entries marked. There is no picture to view in a terminal, so
    /// the wait completes at once — a ready future, not an `async fn`: there
    /// is nothing to suspend on.
    fn gallery(&mut self, items: &[GalleryItem]) -> impl Future<Output = ()> {
        if items.is_empty() {
            println!("[gallery: nothing to see yet]");
            return std::future::ready(());
        }
        for item in items {
            if item.unlocked {
                println!("[gallery: {}]", item.title);
            } else {
                println!("[gallery: {} — locked]", item.title);
            }
        }
        std::future::ready(())
    }
    async fn play_music(&mut self, track: &str) {
        println!("[music: {track}]");
    }
    async fn stop_music(&mut self) {
        println!("[music: stop]");
    }
    async fn play_sound(&mut self, path: &str) {
        println!("[sound: {path}]");
    }
    async fn play_voice(&mut self, path: &str) {
        println!("[voice: {path}]");
    }
}

/// Reads one line from stdin on tokio's blocking pool, returning `None` on
/// EOF or an I/O error.
///
/// The story task parks while the read runs, so nothing else on the executor
/// is blocked. The read goes through std's shared stdin buffer — the one
/// `std::io::stdin().read_line` uses — so piped or pasted lines survive
/// across reads; a per-call `BufReader` over [`tokio::io::stdin`] would drop
/// whatever it buffered but did not consume.
async fn read_stdin_line() -> Option<String> {
    let mut line = String::new();
    let read =
        tokio::task::spawn_blocking(move || std::io::stdin().read_line(&mut line).map(|_| line))
            .await;
    match read {
        Ok(Ok(line)) if !line.is_empty() => Some(line),
        _ => None,
    }
}

/// Prints the menu and reads one choice from stdin, re-prompting on bad input.
/// EOF or an I/O error means the player closed the game, so it exits.
async fn read_choice(prompts: &[&str]) -> usize {
    for (index, prompt) in prompts.iter().enumerate() {
        println!("{}. {prompt}", index + 1);
    }
    loop {
        print!("> ");
        match read_stdin_line().await {
            None => std::process::exit(0),
            Some(input) => {
                if let Some(index) = parse_selection(&input, prompts.len()) {
                    return index;
                }
                println!("Enter a number from 1 to {}.", prompts.len());
            }
        }
    }
}

/// Maps a player's menu input to a choice index (input is 1-based).
pub(crate) fn parse_selection(input: &str, count: usize) -> Option<usize> {
    let picked: usize = input.trim().parse().ok()?;
    if (1..=count).contains(&picked) {
        Some(picked - 1)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::parse_selection;

    #[test]
    fn parses_valid_one_based_selection() {
        assert_eq!(parse_selection("1", 3), Some(0));
        assert_eq!(parse_selection(" 3 ", 3), Some(2));
    }

    #[test]
    fn rejects_out_of_range_and_garbage_input() {
        assert_eq!(parse_selection("0", 3), None);
        assert_eq!(parse_selection("4", 3), None);
        assert_eq!(parse_selection("x", 3), None);
        assert_eq!(parse_selection("2", 0), None);
    }
}
