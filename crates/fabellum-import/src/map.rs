// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Statement mapping: Ren'Py lines to Fabellum Script lines.
//!
//! Every significant line is dispatched on its first word. Constructions with
//! a Fabellum equivalent are rewritten (spec §8); project configuration is
//! skipped with a warning; anything else is an error.

use std::collections::HashSet;

use super::scan::Line;
use super::text::{
    find_string_span, is_character_call, is_ident_start, is_label_name, simple_assign,
    split_first_word, split_image_assign,
};
use crate::Diagnostic;

/// Words that introduce a position or transition, never a sprite expression.
const POSITION_WORDS: [&str; 4] = ["at", "with", "behind", "zorder"];

/// Maps scanned Ren'Py lines to `.fbl` lines plus diagnostics.
pub(super) fn map(lines: &[Line]) -> (Vec<String>, Vec<Diagnostic>, Vec<Diagnostic>) {
    let mut mapper = Mapper::default();
    for line in lines {
        mapper.line(line);
    }
    // Hoisted image definitions come first: Fabellum requires them at the
    // top level regardless of where Ren'Py allowed them.
    let mut out = mapper.defines;
    out.extend(mapper.out);
    (out, mapper.warnings, mapper.errors)
}

#[derive(Default)]
struct Mapper {
    out: Vec<String>,
    warnings: Vec<Diagnostic>,
    errors: Vec<Diagnostic>,
    /// Indentation of a config block whose body is being skipped.
    skip_from: Option<usize>,
    /// True while skipping a plain `init:` block: `image` lines inside it
    /// still map (spec §4.3a allows only top-level definitions, but the
    /// definitions themselves are valid).
    skip_init: bool,
    /// Variables already introduced with `let`, so later `$ x = …` reassigns.
    declared: HashSet<String>,
    /// Mapped `image` definitions, hoisted to the top of the output.
    defines: Vec<String>,
}

impl Mapper {
    fn line(&mut self, line: &Line) {
        if let Some(header) = self.skip_from
            && line.indent > header
        {
            if self.skip_init {
                let (keyword, tail) = split_first_word(&line.text);
                if keyword == "image" {
                    self.image(line, tail);
                }
            }
            return;
        }
        self.skip_from = None;
        self.skip_init = false;
        let (keyword, tail) = split_first_word(&line.text);
        match keyword {
            "define" | "default" => self.default_define(line, keyword, tail),
            "image" => self.image(line, tail),
            "transform" | "style" | "screen" | "python" | "init" => {
                self.skip_config(line, keyword, tail);
            }
            "label" => self.label(line, tail),
            "scene" => self.scene(line, tail),
            "show" => self.show(line, tail),
            "hide" => self.hide(line, tail),
            "menu" => self.menu(line, tail),
            "if" | "elif" => self.branch(line, keyword, tail),
            "else" => self.else_(line, tail),
            "jump" | "call" => self.transfer(line, keyword, tail),
            "return" => self.emit(line, "return"),
            "play" => self.play(line, tail),
            "stop" => self.stop(line, tail),
            "queue" | "voice" | "with" => {
                self.warn(
                    line,
                    &format!("`{keyword}` skipped; not in Fabellum Script"),
                );
            }
            keyword if keyword.starts_with('$') => self.dollar(line),
            _ => self.other(line),
        }
    }

    /// `default x = expr` and `define NAME = expr` introduce game-wide
    /// variables — the counterpart is a top-level `let` (spec §8). A
    /// `define` of a `Character(...)` is a character definition; character
    /// names are implicit in Fabellum, so it is skipped with a warning.
    fn default_define(&mut self, line: &Line, keyword: &str, tail: &str) {
        let Some((name, rhs)) = simple_assign(tail) else {
            self.warn(
                line,
                &format!("`{keyword}` skipped; only simple `name = value` forms map to `let`"),
            );
            return;
        };
        if is_character_call(&rhs) {
            self.warn(
                line,
                "`define` of a Character skipped; character names are implicit in Fabellum Script",
            );
            return;
        }
        self.declared.insert(name.clone());
        self.emit(line, &format!("let {name} = {rhs}"));
    }

    /// `image NAME [words...] = "path"` — an image definition. The `bg`/`cg`
    /// prefix carries no meaning in Fabellum and is stripped; definitions are
    /// hoisted to the top of the output because Fabellum only allows them at
    /// the top level (spec §4.3a). Only plain string paths map; `im`/
    /// `Composite` values and trailing `at` transforms are skipped with a
    /// warning.
    fn image(&mut self, line: &Line, tail: &str) {
        let Some((name, value)) = split_image_assign(tail) else {
            self.warn(line, "`image` skipped; expected `image NAME = \"path\"`");
            return;
        };
        let mut words: Vec<&str> = name.split_whitespace().collect();
        if let Some(first) = words.first()
            && (*first == "bg" || *first == "cg")
        {
            words.remove(0);
        }
        if words.is_empty() || !words.iter().all(|word| is_label_name(word)) {
            self.warn(
                line,
                "`image` skipped; the name must be plain identifier words",
            );
            return;
        }
        if !value.starts_with(['"', '\'']) {
            self.warn(
                line,
                "`image` skipped; only string paths map, `im`/`Composite` values do not",
            );
            return;
        }
        let Some((path, _, end)) = find_string_span(value) else {
            self.warn(line, "`image` skipped; the path string is not closed");
            return;
        };
        if end != value.len() {
            self.warn(line, "`image` skipped; trailing content after the path");
            return;
        }
        self.defines
            .push(format!("image {} = {path}", words.join(" ")));
    }

    fn skip_config(&mut self, line: &Line, keyword: &str, tail: &str) {
        let message: String = match keyword {
            "transform" | "style" | "screen" => {
                format!("`{keyword}` skipped; presentation is not in Fabellum Script yet")
            }
            "python" => "`python` skipped; arbitrary code is not in Fabellum Script".into(),
            _ => {
                let sub = tail
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_end_matches(':');
                if sub == "python" {
                    "`python` block skipped; arbitrary code is not in Fabellum Script".into()
                } else {
                    "`init` block skipped; not in Fabellum Script yet".into()
                }
            }
        };
        self.warn(line, &message);
        if line.text.ends_with(':') {
            self.skip_from = Some(line.indent);
            self.skip_init = keyword == "init"
                && tail
                    .split_whitespace()
                    .next()
                    .is_none_or(|sub| sub != "python");
        }
    }

    fn label(&mut self, line: &Line, tail: &str) {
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

    fn scene(&mut self, line: &Line, tail: &str) {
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

    fn show(&mut self, line: &Line, tail: &str) {
        let mut words = tail.split_whitespace();
        let Some(character) = words.next() else {
            self.error(line, "`show` needs a character");
            return;
        };
        let expression = words.next().filter(|word| !POSITION_WORDS.contains(word));
        let extras: Vec<&str> = words.collect();
        if !extras.is_empty() {
            self.warn(line, "extra `show` details dropped");
        }
        let expr = expression.map_or_default(|e| format!(" {e}"));
        self.emit(line, &format!("show {character}{expr}"));
    }

    fn hide(&mut self, line: &Line, tail: &str) {
        let mut words = tail.split_whitespace();
        let Some(character) = words.next() else {
            self.error(line, "`hide` needs a character");
            return;
        };
        let extras: Vec<&str> = words.collect();
        if !extras.is_empty() {
            self.warn(line, "extra `hide` details dropped");
        }
        self.emit(line, &format!("hide {character}"));
    }

    fn menu(&mut self, line: &Line, tail: &str) {
        if !tail.is_empty() {
            self.error(line, "expected `menu:`");
            return;
        }
        self.emit(line, "menu:");
    }

    fn branch(&mut self, line: &Line, keyword: &str, tail: &str) {
        let Some(condition) = tail.strip_suffix(':') else {
            self.error(line, &format!("expected `{keyword} ...:`"));
            return;
        };
        let condition = condition.trim();
        self.emit(line, &format!("{keyword} {condition}:"));
    }

    fn else_(&mut self, line: &Line, tail: &str) {
        if !tail.is_empty() {
            self.error(line, "expected `else:`");
            return;
        }
        self.emit(line, "else:");
    }

    fn transfer(&mut self, line: &Line, keyword: &str, tail: &str) {
        let name = tail.trim();
        if name.is_empty() || !is_label_name(name) {
            self.error(line, &format!("`{keyword}` needs a label name"));
            return;
        }
        self.emit(line, &format!("{keyword} {name}"));
    }

    fn play(&mut self, line: &Line, tail: &str) {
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

    fn stop(&mut self, line: &Line, tail: &str) {
        match tail.split_whitespace().next() {
            Some("music") => self.emit(line, "music stop"),
            Some(other) => self.warn(
                line,
                &format!("`stop {other}` skipped; Fabellum sounds are one-shots"),
            ),
            None => self.warn(line, "`stop` skipped; Fabellum sounds are one-shots"),
        }
    }

    /// `$ …` — Ren'Py's inline-expression sugar. A first `$ x = rhs` introduces
    /// the variable (`let x = rhs`); later ones and compound operators are kept
    /// verbatim so they compile as assignments.
    fn dollar(&mut self, line: &Line) {
        let rest = line.text[1..].trim();
        if let Some((name, rhs)) = simple_assign(rest)
            && self.declared.insert(name.clone())
        {
            self.emit(line, &format!("let {name} = {rhs}"));
        } else {
            self.emit(line, &line.text);
        }
    }

    fn other(&mut self, line: &Line) {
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
        let character = line.text.split_whitespace().next().unwrap_or("");
        let between = &line.text[character.len()..start];
        let extras: Vec<&str> = between.split_whitespace().collect();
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

    fn emit(&mut self, line: &Line, text: &str) {
        self.out.push(format!("{}{text}", " ".repeat(line.indent)));
    }

    fn warn(&mut self, line: &Line, message: &str) {
        self.warnings.push(Diagnostic {
            line: line.number,
            message: message.to_string(),
        });
    }

    fn error(&mut self, line: &Line, message: &str) {
        self.errors.push(Diagnostic {
            line: line.number,
            message: message.to_string(),
        });
    }
}
