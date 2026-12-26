// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! In-label statements: `scene`, `show`, `hide`, control flow, audio, and
//! dialogue lines.

use crate::scan::Line;
use crate::text::{
    delim_balance, find_string_span, is_definition_name, is_ident_start, is_label_name,
    split_first_word,
};

use super::{Mapper, POSITION_WORDS};

impl Mapper {
    pub(super) fn label(&mut self, line: &Line, tail: &str) {
        let Some(name) = tail.strip_suffix(':') else {
            self.error(line, "expected `label <name>:`");
            return;
        };
        let name = name.trim();
        if name.is_empty() || !is_label_name(name) {
            self.error(line, "`label` needs a name");
            return;
        }
        self.emit(line, &format!("label {name}:"));
    }

    pub(super) fn scene(&mut self, line: &Line, tail: &str) {
        let mut words = tail.split_whitespace();
        let first = words.next();
        let image = if first == Some("bg") || first == Some("cg") {
            words.next()
        } else {
            first
        };
        let Some(image) = image else {
            self.error(line, "`scene` needs an image");
            return;
        };
        let mut at = None;
        let mut with = None;
        let mut dropped = false;
        while let Some(word) = words.next() {
            match word {
                "at" => at = words.next(),
                "with" => with = words.next(),
                _ => dropped = true,
            }
        }
        if dropped {
            self.warn(line, "extra `scene` details dropped");
        }
        let variant = at.map_or_default(|v| format!(" at {v}"));
        let transition = with.map_or_default(|t| format!(" with {t}"));
        self.emit(line, &format!("scene {image}{variant}{transition}"));
    }

    pub(super) fn show(&mut self, line: &Line, tail: &str) {
        let mut words = tail.split_whitespace();
        let Some(character) = words.next() else {
            self.error(line, "`show` needs a character");
            return;
        };
        if character == "screen" {
            self.warn(
                line,
                "`show screen` skipped; screens are not in Fabellum Script yet",
            );
            return;
        }
        let rest: Vec<&str> = words.collect();
        // `at` introduces the placement; everything before it is the sprite
        // expression and extra details, everything after it is the placement.
        let at = rest.iter().position(|word| *word == "at");
        let (head, after_at): (&[&str], &[&str]) = match at {
            Some(index) => (&rest[..index], &rest[index + 1..]),
            None => (rest.as_slice(), &[]),
        };
        let expression = head
            .first()
            .copied()
            .filter(|word| !POSITION_WORDS.contains(word));
        let mut dropped: Vec<&str> = head.iter().copied().skip(1).collect();
        let mut transform = None;
        if let Some(index) = at {
            // Only user-defined transforms map: Ren'Py's built-in placements
            // (`left`, `truecenter`, …) and placement expressions (`Move(1,
            // 2)`) have no Fabellum equivalent, and a block whose properties
            // were all skipped must not be referenced.
            match after_at {
                [only] if is_definition_name(only) && self.emitted_transforms.contains(*only) => {
                    transform = Some(only);
                }
                _ => dropped.extend_from_slice(&rest[index..]),
            }
        }
        if !dropped.is_empty() {
            self.warn(line, "extra `show` details dropped");
        }
        let expr = expression.map_or_default(|e| format!(" {e}"));
        let placed = transform.map_or_default(|t| format!(" at {t}"));
        self.emit(line, &format!("show {character}{expr}{placed}"));
    }

    pub(super) fn hide(&mut self, line: &Line, tail: &str) {
        let mut words = tail.split_whitespace();
        let Some(character) = words.next() else {
            self.error(line, "`hide` needs a character");
            return;
        };
        if character == "screen" {
            self.warn(
                line,
                "`hide screen` skipped; screens are not in Fabellum Script yet",
            );
            return;
        }
        let extras: Vec<&str> = words.collect();
        if !extras.is_empty() {
            self.warn(line, "extra `hide` details dropped");
        }
        self.emit(line, &format!("hide {character}"));
    }

    pub(super) fn menu(&mut self, line: &Line, tail: &str) {
        // `menu:` or `menu name:` — the label lets a choice body `jump` back
        // to re-display the menu (spec §8).
        let name = tail.strip_suffix(':').unwrap_or(tail);
        if name.is_empty() {
            self.emit(line, "menu:");
        } else if is_label_name(name) {
            self.emit(line, &format!("menu {name}:"));
        } else {
            self.error(line, "expected `menu:` or `menu <name>:`");
            return;
        }
        self.menu_indents.push(line.indent);
    }

    pub(super) fn branch(&mut self, line: &Line, keyword: &str, tail: &str) {
        let Some(condition) = tail.strip_suffix(':') else {
            self.error(line, &format!("expected `{keyword} ...:`"));
            return;
        };
        let condition = condition.trim();
        self.emit(line, &format!("{keyword} {condition}:"));
    }

    pub(super) fn else_(&mut self, line: &Line, tail: &str) {
        if !tail.is_empty() {
            self.error(line, "expected `else:`");
            return;
        }
        self.emit(line, "else:");
    }

    pub(super) fn while_(&mut self, line: &Line, tail: &str) {
        let Some(condition) = tail.strip_suffix(':') else {
            self.error(line, "expected `while ...:`");
            return;
        };
        let condition = condition.trim();
        self.emit(line, &format!("while {condition}:"));
    }

    pub(super) fn transfer(&mut self, line: &Line, keyword: &str, tail: &str) {
        let mut name = tail.trim().to_string();
        if keyword == "call" {
            // Ren'Py's `call X from Y` names the frame that a bare `return`
            // inside X resumes; Fabellum calls return implicitly, so the tag
            // and everything after it are dropped with a warning.
            let words: Vec<&str> = name.split_whitespace().collect();
            if let Some(pos) = words.iter().position(|word| *word == "from") {
                name = words[..pos].join(" ");
                self.warn(line, "`from` tag dropped; Fabellum calls return implicitly");
            }
        }
        if name.is_empty() || !is_label_name(&name) {
            self.error(line, &format!("`{keyword}` needs a label name"));
            return;
        }
        self.emit(line, &format!("{keyword} {name}"));
    }

    /// `call screen …` — Ren'Py screens are not in Fabellum Script yet, so
    /// the statement is skipped with a warning. When its arguments span
    /// several lines, the open delimiter balance is tracked so the whole call
    /// is skipped, not just its first line.
    pub(super) fn call_screen(&mut self, line: &Line) {
        self.warn(
            line,
            "`call screen` skipped; screens are not in Fabellum Script yet",
        );
        let balance = delim_balance(&line.text);
        if balance > 0 {
            self.skip_delims = Some(balance);
        }
    }

    pub(super) fn play(&mut self, line: &Line, tail: &str) {
        let mut words = tail.split_whitespace();
        let Some(kind) = words.next() else {
            self.error(line, "`play` needs music or sound");
            return;
        };
        if kind != "music" && kind != "sound" {
            self.warn(line, "`play` skipped; only music and sound are supported");
            return;
        }
        let Some((string, start, end)) = find_string_span(tail) else {
            self.error(line, "`play music` and `play sound` need a file path");
            return;
        };
        let before: Vec<&str> = tail[..start].split_whitespace().skip(1).collect();
        let after: Vec<&str> = tail[end..].split_whitespace().collect();
        if !before.is_empty() || !after.is_empty() {
            self.warn(line, "extra `play` details dropped");
        }
        self.emit(line, &format!("{kind} {string}"));
    }

    pub(super) fn voice_(&mut self, line: &Line, tail: &str) {
        let Some((string, start, end)) = find_string_span(tail) else {
            self.error(line, "`voice` needs a file path");
            return;
        };
        let before: Vec<&str> = tail[..start].split_whitespace().collect();
        let after: Vec<&str> = tail[end..].split_whitespace().collect();
        if !before.is_empty() || !after.is_empty() {
            self.warn(line, "extra `voice` details dropped");
        }
        self.emit(line, &format!("voice {string}"));
    }

    pub(super) fn stop(&mut self, line: &Line, tail: &str) {
        match tail.split_whitespace().next() {
            Some("music") => self.emit(line, "music stop"),
            Some(other) => self.warn(
                line,
                &format!("`stop {other}` skipped; Fabellum sounds are one-shots"),
            ),
            None => self.warn(line, "`stop` skipped; Fabellum sounds are one-shots"),
        }
    }

    /// Maps Ren'Py `pause [duration] [hard]` to the Fabellum pause
    /// (spec §8). `hard` blocks skipping in Ren'Py; Fabellum pauses can
    /// always be skipped, so the modifier is dropped with a warning.
    pub(super) fn pause(&mut self, line: &Line, tail: &str) {
        let mut words = tail.split_whitespace();
        let Some(word) = words.next() else {
            self.emit(line, "pause");
            return;
        };
        if word == "hard" {
            self.warn(line, "`hard` dropped; Fabellum pauses can be skipped");
            self.emit(line, "pause");
            return;
        }
        let Ok(duration) = word.parse::<f64>() else {
            self.error(line, &format!("unsupported `pause` detail `{word}`"));
            return;
        };
        if !duration.is_finite() || duration <= 0.0 {
            self.error(line, "`pause` needs a positive duration");
            return;
        }
        match words.collect::<Vec<_>>().as_slice() {
            [] => {}
            ["hard"] => self.warn(line, "`hard` dropped; Fabellum pauses can be skipped"),
            _ => self.warn(line, "extra `pause` details dropped"),
        }
        self.emit(line, &format!("pause {word}"));
    }

    pub(super) fn other(&mut self, line: &Line) {
        if line.text.starts_with('"') || line.text.starts_with('\'') {
            self.string_line(line);
        } else if is_ident_start(&line.text) {
            self.dialogue(line);
        } else {
            self.error(line, &format!("unsupported statement `{}`", line.text));
        }
    }

    fn string_line(&mut self, line: &Line) {
        let Some((string, _, end)) = find_string_span(&line.text) else {
            self.error(line, "expected a string");
            return;
        };
        let after = line.text[end..].trim();
        if after.is_empty() {
            if !self.menu_indents.is_empty() {
                // A bare string inside a menu is a caption above the choices;
                // Fabellum Script has no menu captions yet.
                self.warn(line, "menu caption skipped; not in Fabellum Script");
                return;
            }
            self.emit(line, &format!("narrator {string}"));
        } else if after == ":" {
            self.emit(line, &format!("{string}:"));
        } else {
            let (word, rest) = split_first_word(after);
            if word == "if" && rest.ends_with(':') {
                self.warn(
                    line,
                    "choice condition dropped; the choice is always available",
                );
                self.emit(line, &format!("{string}:"));
            } else if word == "with" {
                self.warn(line, "`with` dropped from narration");
                self.emit(line, &format!("narrator {string}"));
            } else {
                self.error(line, &format!("unsupported `{after}` after a string"));
            }
        }
    }

    fn dialogue(&mut self, line: &Line) {
        let Some((string, start, end)) = find_string_span(&line.text) else {
            self.error(line, &format!("unsupported statement `{}`", line.text));
            return;
        };
        // The speaker and any attributes are everything before the string.
        // Slicing the prefix at the string's start (rather than at the first
        // token's length) keeps multi-line continuations such as
        // `yes_action=ShowMenu('save')` — whose first token runs past the
        // opening quote — from panicking on an inverted byte range.
        let before = &line.text[..start];
        let mut words = before.split_whitespace();
        let Some(character) = words.next() else {
            self.error(line, &format!("unsupported statement `{}`", line.text));
            return;
        };
        if !character.chars().all(|c| c.is_alphanumeric() || c == '_') {
            self.warn(line, "line skipped; not a dialogue speaker");
            return;
        }
        let extras: Vec<&str> = words.collect();
        let tail = line.text[end..].trim();
        if let Some(expr) = extras.first() {
            if extras.len() > 1 || !tail.is_empty() {
                self.warn(line, "extra dialogue attributes dropped");
            }
            self.emit(line, &format!("show {character} {expr}"));
        } else if !tail.is_empty() {
            self.warn(line, "`with` dropped from dialogue");
        }
        self.emit(line, &format!("{character} {string}"));
    }
}
