// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Text renderer and terminal input.

use super::{GalleryItem, Renderer, ShowCue, Transform};
use std::future::Future;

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
    slots: Option<fn() -> Vec<crate::save::SlotMeta>>,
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
    fn show_screen(
        &mut self,
        name: &str,
        items: &[super::ScreenItem],
        positions: &[super::Placement],
    ) -> impl Future<Output = ()> {
        for (item, pos) in items.iter().zip(positions) {
            if let Some((x, y)) = pos {
                let (kind, value) = match item {
                    super::ScreenItem::Image(path) => ("image", path),
                    super::ScreenItem::Text(text) => ("text", text),
                };
                println!("[screen {name}: {kind} {value} at {x},{y}]");
            }
        }
        std::future::ready(())
    }
    fn hide_screen(&mut self, name: &str) {
        println!("[hide screen {name}]");
    }
    fn supports_rollback(&self) -> bool {
        false
    }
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
        let Ok(duration) = std::time::Duration::try_from_secs_f64(seconds) else {
            eprintln!("fabellum: invalid pause duration {seconds}");
            return;
        };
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
    async fn show(&mut self, cue: ShowCue<'_>) {
        let ShowCue {
            character,
            tag,
            expression,
            transform,
            transition,
            ..
        } = cue;
        let mut line = format!("[show {character}");
        if let Some(tag) = tag {
            line.push_str(" as ");
            line.push_str(tag);
        }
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
    async fn show_defined(&mut self, cue: ShowCue<'_>, path: &str) {
        let ShowCue {
            character,
            tag,
            expression,
            transform,
            transition,
            ..
        } = cue;
        let mut line = format!("[show {character}");
        if let Some(tag) = tag {
            line.push_str(" as ");
            line.push_str(tag);
        }
        line.push_str(" = ");
        line.push_str(path);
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
    async fn choose(&mut self, caption: Option<&str>, prompts: &[&str]) -> usize {
        read_choice(caption, prompts).await
    }
    /// The terminal overlay is a text slot list: pick a slot to load from,
    /// or back out without loading (spec §4.12). The picked slot becomes
    /// the load request the generated overlay check consumes.
    fn set_slot_source(&mut self, list: fn() -> Vec<crate::save::SlotMeta>) {
        self.slots = Some(list);
    }
    async fn overlay(&mut self) {
        let slots = crate::storage::slots(self, self.slots).await;
        let mut prompts: Vec<String> = Vec::with_capacity(slots.len() + 1);
        prompts.push("Back".to_string());
        for slot in &slots {
            prompts.push(format!("Load slot {}", slot.slot));
        }
        let refs: Vec<&str> = prompts.iter().map(String::as_str).collect();
        let picked = read_choice(None, &refs).await;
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
    async fn play_music(&mut self, track: &str, _fades: super::Fades) {
        println!("[music: {track}]");
    }
    async fn stop_music(&mut self, _fadeout: Option<f32>) {
        println!("[music: stop]");
    }
    async fn play_ambient(&mut self, track: &str, _fades: super::Fades) {
        println!("[ambient: {track}]");
    }
    async fn stop_ambient(&mut self, _fadeout: Option<f32>) {
        println!("[ambient: stop]");
    }
    async fn stop_sound(&mut self, _fadeout: Option<f32>) {
        println!("[sound: stop]");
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
/// The optional caption (spec §4.5) prints as a line above the choices. EOF
/// or an I/O error means the player closed the game, so it exits.
async fn read_choice(caption: Option<&str>, prompts: &[&str]) -> usize {
    if let Some(caption) = caption {
        println!("{caption}");
    }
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

#[test]
fn slot_listing_keeps_the_story_executor_responsive() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static RESUMED: AtomicBool = AtomicBool::new(false);
    fn slow_storage() -> Vec<crate::save::SlotMeta> {
        let start = std::time::Instant::now();
        while !RESUMED.load(Ordering::Acquire)
            && start.elapsed() < std::time::Duration::from_secs(2)
        {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(
            RESUMED.load(Ordering::Acquire),
            "listing blocked the executor"
        );
        vec![crate::save::SlotMeta {
            slot: "slow".into(),
            label: "game".into(),
            saved_at: None,
            thumbnail: None,
        }]
    }
    crate::block_on(async {
        let signal = tokio::spawn(async {
            tokio::task::yield_now().await;
            RESUMED.store(true, Ordering::Release);
        });
        let slots =
            crate::storage::slots(&mut TerminalRenderer::default(), Some(slow_storage)).await;
        assert_eq!(slots[0].slot, "slow");
        signal.await.unwrap();
    });
}
