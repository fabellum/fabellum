// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! In-label statements: `label`, `menu`, and control flow (`if`/`while`
//! branches and `jump`/`call` transfers). Displayables (`scene`, `show`,
//! `hide`) live in `display`; audio in `audio`; dialogue in `dialogue`.

use crate::scan::Line;
use crate::text::{delim_balance, is_label_name, normalize_strings, quote_open};

use super::Mapper;
use super::condition;
use super::mapper::OpenMenu;
use super::params;
use super::screen::{self, ScreenEntry};

impl Mapper {
    pub(super) fn label(&mut self, line: &Line, tail: &str) {
        let Some(name) = tail.strip_suffix(':') else {
            self.error(line, "expected `label <name>:`");
            return;
        };
        // Ren'Py labels can declare default parameters (`label x(v=1):`);
        // the params pre-pass kept the lists every call site can carry, and
        // a kept list maps as-is — a dropped one warns.
        let (name, parameterized) = match name.split_once('(') {
            Some((bare, _)) => (bare.trim(), true),
            None => (name.trim(), false),
        };
        if name.is_empty() || !is_label_name(name) {
            self.error(line, "`label` needs a name");
            return;
        }
        let kept = self.label_params.get(name).cloned();
        let header = match (parameterized, kept) {
            (true, Some(specs)) => format!("label {name}({}):", specs.join(", ")),
            (true, None) => {
                self.warn(
                    line,
                    "label parameters dropped; a default is not a Fabellum literal or a call cannot carry the arguments",
                );
                format!("label {name}:")
            }
            (false, _) => format!("label {name}:"),
        };
        self.emit(line, &header);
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
        self.menus.push(OpenMenu {
            indent: line.indent,
            caption_taken: false,
            child_indent: None,
        });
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
            // `call NAME(args)` passes arguments to a label. The params
            // pre-pass retained the argument list when every call of NAME
            // can carry its arguments as Fabellum literals; otherwise the
            // name maps and the arguments drop.
            if let Some((base, _)) = name.split_once('(') {
                let base = base.trim();
                if !base.is_empty() && is_label_name(base) {
                    let args = self
                        .label_params
                        .get(base)
                        .and_then(|specs| params::callable_args(line, specs));
                    if let Some(args) = args {
                        self.record_missing(line, keyword, base);
                        self.emit(line, &format!("call {base}({args})"));
                        return;
                    }
                    self.drop_arguments(line, keyword, base);
                    return;
                }
                self.warn(
                    line,
                    "`call` skipped; a dynamic target is not a static label name",
                );
                return;
            }
        }
        // `jump NAME(args)` — Fabellum jumps take no arguments, but the
        // transfer itself is control flow: it maps, the arguments drop.
        if let Some((base, _)) = name.split_once('(') {
            let base = base.trim();
            if !base.is_empty() && is_label_name(base) {
                self.drop_arguments(line, keyword, base);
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

    /// Emits a transfer whose argument list drops: the target maps, the
    /// arguments warn, and a list spanning lines is skipped until its
    /// delimiters balance.
    fn drop_arguments(&mut self, line: &Line, keyword: &str, base: &str) {
        self.warn(
            line,
            &format!("`{keyword}` arguments dropped; Fabellum transfers take none"),
        );
        self.record_missing(line, keyword, base);
        self.emit(line, &format!("{keyword} {base}"));
        let balance = delim_balance(&line.text);
        if balance > 0 {
            self.skip_expression(line);
        }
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

    /// `call screen …` — a call to a native screen definition (spec §4.16)
    /// maps to a `call screen` statement with its arguments bound to the
    /// definition's parameters. The two modal message boxes every Ren'Py
    /// game shares (`dialog`, `confirm`) map onto a Fabellum `menu` (see
    /// [`screen`]). A call whose arguments span lines is collected until its
    /// delimiters balance, then mapped as a whole.
    pub(super) fn call_screen(&mut self, line: &Line) {
        if delim_balance(&line.text) > 0 || quote_open(&line.text) {
            self.join_call(line);
            return;
        }
        let (_, tail) = crate::text::split_first_word(&line.text);
        let (_, expression) = crate::text::split_first_word(tail);
        if let Some((name, args, trailing)) = screen::split_screen_target(expression)
            && let Some(entry) = self.screens.get(name).cloned()
        {
            self.native_call(line, name, args, trailing, entry);
            return;
        }
        match screen::parse_call_screen(&line.text) {
            Ok(call) => screen::emit_menu(self, line, &call),
            Err(message) => self.warn(line, &message),
        }
    }

    /// Maps a `call screen` against a native definition: trailing details
    /// warn and skip; a `Defined` entry binds its arguments to the
    /// definition's parameters and emits the native call.
    fn native_call(
        &mut self,
        line: &Line,
        name: &str,
        args: Option<&str>,
        trailing: &str,
        entry: ScreenEntry,
    ) {
        if !trailing.is_empty() {
            self.warn(
                line,
                &format!(
                    "`call screen {name}` skipped; transitions and extra details are not in \
                     Fabellum Script yet"
                ),
            );
            return;
        }
        match entry {
            ScreenEntry::Defined(def) => {
                let mut allowed = self.declared.clone();
                allowed.insert("_return".to_string());
                match screen::bind_args(&def.params, args, &allowed) {
                    Some(values) if values.is_empty() => {
                        self.emit(line, &format!("call screen {name}"));
                    }
                    Some(values) => {
                        self.emit(line, &format!("call screen {name}({})", values.join(", ")));
                    }
                    None => self.warn(
                        line,
                        &format!(
                            "`call screen {name}` skipped; the call cannot carry the screen's \
                             parameters"
                        ),
                    ),
                }
            }
            ScreenEntry::Duplicate => self.warn(
                line,
                &format!("`call screen {name}` skipped; the screen is defined more than once"),
            ),
            ScreenEntry::Unsupported => self.warn(
                line,
                &format!(
                    "`call screen {name}` skipped; its body is not in the Fabellum Script \
                     screen subset"
                ),
            ),
        }
    }
}
