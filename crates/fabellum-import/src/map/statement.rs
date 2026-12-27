// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! In-label statements: `scene`, `show`, `hide`, `menu`, and control flow.
//! Audio lives in `audio`; dialogue lines live in `dialogue`.

use crate::scan::Line;
use crate::text::{delim_balance, is_definition_name, is_label_name};

use super::{Mapper, POSITION_WORDS};

impl Mapper {
    pub(super) fn label(&mut self, line: &Line, tail: &str) {
        let Some(name) = tail.strip_suffix(':') else {
            self.error(line, "expected `label <name>:`");
            return;
        };
        // Ren'Py labels can declare default parameters (`label x(v=1):`);
        // Fabellum labels take none, so a parameter list is dropped.
        let (name, parameterized) = match name.split_once('(') {
            Some((bare, _)) => (bare.trim(), true),
            None => (name.trim(), false),
        };
        if name.is_empty() || !is_label_name(name) {
            self.error(line, "`label` needs a name");
            return;
        }
        if parameterized {
            self.warn(
                line,
                "label parameters dropped; Fabellum labels take no parameters",
            );
        }
        self.emit(line, &format!("label {name}:"));
    }

    pub(super) fn scene(&mut self, line: &Line, tail: &str) {
        // `scene X:` opens a block of transform properties; collect them and
        // create a transform when the block closes.
        if tail.trim_end().ends_with(':') {
            let mut words = tail.split_whitespace();
            let first = words.next();
            let image = if first == Some("bg") || first == Some("cg") {
                words.next()
            } else {
                first
            };
            let Some(image) = image.map(|word| word.trim_end_matches(':')) else {
                self.error(line, "`scene` needs an image");
                return;
            };
            self.scene_block = Some((line.number, line.indent, image.to_string(), Vec::new()));
            return;
        }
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
        // Ren'Py's instant switch is `with None` (capitalized); Fabellum's
        // standard name is lowercase `none` and the transition parser is
        // case-sensitive, so the name is lowercased.
        let transition = with.map_or_default(|t| {
            let name = if t == "None" { "none" } else { t };
            format!(" with {name}")
        });
        self.emit(line, &format!("scene {image}{variant}{transition}"));
    }

    pub(super) fn show(&mut self, line: &Line, tail: &str) {
        // `show X:` opens a block of animation commands; animation is not in
        // Fabellum Script, so the whole block is skipped.
        if tail.trim_end().ends_with(':') {
            self.warn(
                line,
                "`show` block skipped; animation commands are not in Fabellum Script",
            );
            self.skip_from = Some(line.indent);
            return;
        }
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
        // `show expression <expr>` shows a dynamically computed displayable;
        // Fabellum Script has no equivalent, so the statement is skipped. When
        // the expression spans several lines, the open delimiter balance is
        // tracked so the whole statement is skipped, not just its first line.
        if character == "expression" {
            self.warn(
                line,
                "`show expression` skipped; dynamic expressions are not in Fabellum Script",
            );
            let balance = delim_balance(&line.text);
            if balance > 0 {
                self.skip_delims = Some(balance);
            }
            return;
        }
        let mut rest: Vec<&str> = words.collect();
        // A `with` clause on a sprite has no Fabellum equivalent: Script v0.1
        // carries transitions only on `scene` (spec §4.3a/§6). The clause is
        // removed up front and reported on its own, naming the transition,
        // since it is a loss of presentation rather than just an unknown
        // extra; whatever follows the clause stays a dropped extra.
        if let Some(index) = rest.iter().position(|word| *word == "with") {
            let name = rest.get(index + 1).copied();
            rest.splice(index..index + 2, []);
            if let Some(name) = name {
                self.warn(
                    line,
                    &format!(
                        "`with {name}` dropped; sprite transitions are not in Fabellum Script"
                    ),
                );
            }
        }
        // `at` introduces the placement; everything before it is the sprite
        // expression and extra details, everything after it is the placement.
        let at = rest.iter().position(|word| *word == "at");
        let (head, after_at): (&[&str], &[&str]) = match at {
            Some(index) => (&rest[..index], &rest[index + 1..]),
            None => (rest.as_slice(), &[]),
        };
        // The expression is the first word before `at`, but only when it is a
        // plain name: Ren'Py also allows digit-leading tags (`4p`), string
        // literals (`"_"`), and dynamic expressions, none of which Fabellum
        // Script can lex as a sprite name. Those are dropped with a warning.
        let first_word = head.first().copied();
        let expression = first_word
            .filter(|word| !POSITION_WORDS.contains(word))
            .filter(|word| is_definition_name(word));
        if let Some(word) =
            first_word.filter(|word| !POSITION_WORDS.contains(word) && !is_definition_name(word))
        {
            self.warn(
                line,
                &format!(
                    "`show` expression `{word}` dropped; sprite names must be plain identifier words"
                ),
            );
        }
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
        let mut extras: Vec<&str> = words.collect();
        // A `with` clause on a sprite has no Fabellum equivalent: Script v0.1
        // carries transitions only on `scene` (spec §4.3a/§6). The clause is
        // removed up front and reported on its own, naming the transition,
        // since it is a loss of presentation rather than just an unknown
        // extra; whatever follows the clause stays a dropped extra.
        if let Some(index) = extras.iter().position(|word| *word == "with") {
            let name = extras.get(index + 1).copied();
            extras.splice(index..index + 2, []);
            if let Some(name) = name {
                self.warn(
                    line,
                    &format!(
                        "`with {name}` dropped; sprite transitions are not in Fabellum Script"
                    ),
                );
            }
        }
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
            // `call NAME(args)` passes arguments to a label; Fabellum calls
            // take none, so the name maps and the arguments are dropped.
            if let Some((base, _)) = name.split_once('(') {
                let base = base.trim();
                if !base.is_empty() && is_label_name(base) {
                    self.warn(
                        line,
                        "call arguments dropped; Fabellum calls take no arguments",
                    );
                    self.emit(line, &format!("call {base}"));
                    let balance = delim_balance(&line.text);
                    if balance > 0 {
                        self.skip_delims = Some(balance);
                    }
                    return;
                }
                self.warn(
                    line,
                    "`call` skipped; a dynamic target is not a static label name",
                );
                return;
            }
        }
        if name.is_empty() || !is_label_name(&name) {
            self.warn(
                line,
                &format!("`{keyword}` skipped; `{name}` is not a static label name"),
            );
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
}
