// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Rendering seam: how story text reaches the player.

/// Receives everything the story shows; implemented by the terminal renderer
/// and by test or embedding recorders.
pub trait Renderer {
    /// Shows narration text.
    fn narrate(&mut self, text: &str);
    /// Shows one character's line.
    fn say(&mut self, speaker: &str, text: &str);
    /// Shows a scene with optional variant and transition.
    fn scene(&mut self, image: &str, variant: Option<&str>, transition: Option<&str>);
    /// Puts `character` on stage with an optional expression.
    fn show(&mut self, character: &str, expression: Option<&str>);
    /// Takes `character` off stage.
    fn hide(&mut self, character: &str);
    /// Presents the menu and returns the chosen index.
    fn choose(&mut self, prompts: &[&str]) -> usize;
}

/// Renders to the terminal: text to stdout, choices from stdin.
#[derive(Default)]
pub struct TerminalRenderer;

impl Renderer for TerminalRenderer {
    fn narrate(&mut self, text: &str) {
        println!("{text}");
    }
    fn say(&mut self, speaker: &str, text: &str) {
        println!("{speaker}: {text}");
    }
    fn scene(&mut self, image: &str, variant: Option<&str>, transition: Option<&str>) {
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
    fn show(&mut self, character: &str, expression: Option<&str>) {
        match expression {
            Some(expression) => println!("[show {character} ({expression})]"),
            None => println!("[show {character}]"),
        }
    }
    fn hide(&mut self, character: &str) {
        println!("[hide {character}]");
    }
    fn choose(&mut self, prompts: &[&str]) -> usize {
        for (index, prompt) in prompts.iter().enumerate() {
            println!("{}. {prompt}", index + 1);
        }
        loop {
            print!("> ");
            let mut input = String::new();
            match std::io::stdin().read_line(&mut input) {
                // EOF or an I/O error means the player closed the game.
                Ok(0) | Err(_) => std::process::exit(0),
                Ok(_) => {
                    if let Some(index) = parse_selection(&input, prompts.len()) {
                        return index;
                    }
                    println!("Enter a number from 1 to {}.", prompts.len());
                }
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
