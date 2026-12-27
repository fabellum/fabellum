// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! In-label statements: `label`, `menu`, and control flow (`if`/`while`
//! branches and `jump`/`call` transfers). Displayables (`scene`, `show`,
//! `hide`) live in `display`; audio in `audio`; dialogue in `dialogue`.

use crate::scan::Line;
use crate::text::{delim_balance, is_label_name, normalize_strings, quote_open};

use super::Mapper;
use super::condition;
use super::screen;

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
        // A flat label with an empty region: Ren'Py falls through into the
        // next label, so the body is that jump — or `pass` at end of input,
        // where falling through ends the story anyway (spec §4.10).
        if let Some(target) = self.flat.jumps.get(&line.number) {
            let pad = " ".repeat(line.indent + self.offset + 4);
            match target {
                Some(target) => self.out.push(format!("{pad}jump {target}")),
                None => self.out.push(format!("{pad}pass")),
            }
        }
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
        self.menu_captions.push(false);
    }

    pub(super) fn branch(&mut self, line: &Line, keyword: &str, tail: &str) {
        let Some(condition) = tail.strip_suffix(':') else {
            self.error(line, &format!("expected `{keyword} ...:`"));
            return;
        };
        let condition = condition.trim();
        if !condition::is_fabellum(condition) {
            self.warn(
                line,
                &format!("`{keyword}` skipped; the condition is not a Fabellum expression"),
            );
            self.skip_from = Some(line.indent);
            return;
        }
        // A string in the condition may carry a Ren'Py escape Fabellum
        // cannot lex raw; rewrite it before emitting.
        let condition = normalize_strings(condition);
        self.emit(line, &format!("{keyword} {condition}:"));
        // The condition may read a Python-side global the import skips; the
        // project import declares what nothing introduces.
        self.note_reads(&condition);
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
        if !condition::is_fabellum(condition) {
            self.warn(
                line,
                "`while` skipped; the condition is not a Fabellum expression",
            );
            self.skip_from = Some(line.indent);
            return;
        }
        let condition = normalize_strings(condition);
        self.emit(line, &format!("while {condition}:"));
        self.note_reads(&condition);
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
                    self.record_missing(line, keyword, base);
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
        self.record_missing(line, keyword, &name);
        self.emit(line, &format!("{keyword} {name}"));
    }

    /// Records a transfer target no script defines: the statement still
    /// maps, and the import declares a stub label for it (see
    /// [`declare_stub_labels`](crate::map::declare_stub_labels)). Every
    /// site gets its own warning, so the author can see where the missing
    /// label is referenced.
    pub(super) fn record_missing(&mut self, line: &Line, keyword: &str, name: &str) {
        if self.labels.contains(name) {
            return;
        }
        self.warn(
            line,
            &format!(
                "`{keyword} {name}` targets a label no script defines; an empty stub is declared"
            ),
        );
        self.missing_labels.push(name.to_string());
    }

    /// `call screen …` — the two modal message boxes every Ren'Py game
    /// shares (`dialog`, `confirm`) map onto a Fabellum `menu` (see
    /// [`screen`]); any other screen is skipped with a warning. A call whose
    /// arguments span lines is collected until its delimiters balance, then
    /// mapped as a whole.
    pub(super) fn call_screen(&mut self, line: &Line) {
        if delim_balance(&line.text) > 0 || quote_open(&line.text) {
            self.pending_call = Some((line.number, line.indent, line.text.clone()));
            return;
        }
        match screen::parse_call_screen(&line.text) {
            Ok(call) => screen::emit_menu(self, line, &call),
            Err(message) => self.warn(line, &message),
        }
    }
}
