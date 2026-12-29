// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Definition-introducing statements: `define`/`default` → `let`, `image`,
//! and `$ …` assignments.

use crate::scan::Line;
use crate::text::{
    AssignOp, delim_balance, find_string_span, is_character_call, map_expression,
    map_literal_value, normalize_display_name, normalize_string, simple_assign, split_assign,
    split_image_assign, strip_priority, strip_translation_wrapper,
};

use super::Mapper;
use super::condition;

/// The kind a mapped literal value establishes: `true`/`false` a boolean,
/// a quoted literal a string, a number an integer. A compound expression
/// (`x + 1`, a name) establishes nothing.
fn kind_of_literal(value: &str) -> Option<condition::ReadKind> {
    let first = value.chars().next()?;
    match value {
        "true" | "false" => Some(condition::ReadKind::Bool),
        _ if first == '"' || first == '\'' => Some(condition::ReadKind::Str),
        _ if first.is_ascii_digit() || first == '-' => Some(condition::ReadKind::Int),
        _ => None,
    }
}

impl Mapper {
    /// `default x = expr` and `define NAME = expr` introduce game-wide
    /// variables — the counterpart is a top-level `let` (spec §8).
    pub(super) fn default_define(&mut self, line: &Line, keyword: &str, tail: &str) {
        if let Some(text) = self.mapped_define(line, keyword, tail) {
            self.emit(line, &text);
        }
    }

    /// `define`/`default` inside an `init` block: the definition maps like a
    /// top-level one, but is hoisted to the top of the output — Fabellum has
    /// no init phase, and a top-level `let` runs once at startup (spec §4.9).
    pub(super) fn init_define(&mut self, line: &Line, keyword: &str, tail: &str) {
        if let Some(text) = self.mapped_define(line, keyword, tail) {
            self.init_defines.push(text);
        }
    }

    /// Maps `define`/`default` to a top-level `let` line; `None` when the
    /// form does not map (each failure warns here). A Ren'Py init priority
    /// (`define -2 …`) is dropped: Fabellum Script has no init priorities.
    /// Ren'Py translation wrappers (`_(…)`, `_p(…)`) around the value are
    /// dropped with a warning: Fabellum Script has no translation wrapper. A
    /// `define` of a `Character(...)` is a character definition; character
    /// names are implicit in Fabellum, so it is skipped with a warning. Only
    /// literal values map — a list, dict, call, `None`, or variable reference
    /// is skipped with a warning rather than emitted verbatim, because
    /// Fabellum Script has no such `let` value. A value that spans several
    /// lines (a dict/list comprehension, …) is skipped whole: multi-line
    /// expressions are not in Fabellum Script.
    fn mapped_define(&mut self, line: &Line, keyword: &str, tail: &str) -> Option<String> {
        let balance = delim_balance(&line.text);
        if balance > 0 {
            self.warn(
                line,
                &format!("`{keyword}` skipped; multi-line expressions are not in Fabellum Script"),
            );
            self.skip_expression(line);
            return None;
        }
        let Some((name, rhs)) = simple_assign(strip_priority(tail)) else {
            self.warn(
                line,
                &format!("`{keyword}` skipped; only simple `name = value` forms map to `let`"),
            );
            return None;
        };
        let (rhs, wrapped) = strip_translation_wrapper(&rhs);
        if wrapped {
            self.warn(
                line,
                "`_`/`_p` translation wrapper dropped; Fabellum Script has no translation wrapper",
            );
        }
        if is_character_call(&rhs) {
            self.warn(
                line,
                "`define` of a Character skipped; character names are implicit in Fabellum Script",
            );
            return None;
        }
        let Some(value) = map_literal_value(&rhs) else {
            self.warn(
                line,
                &format!(
                    "`{keyword}` skipped; only literal values (numbers, strings, true/false) map to `let`"
                ),
            );
            return None;
        };
        if let Some(kind) = kind_of_literal(&value) {
            self.remember_kind(&name, kind);
        }
        if self.declarations_only {
            self.defined.insert(name.clone());
            self.declared.insert(name);
            return None;
        }
        let line = format!("let {name} = {value}");
        self.declared.insert(name);
        Some(line)
    }

    /// `image NAME [words...] = "path"` — an image definition. The `bg`/`cg`
    /// prefix carries no meaning in Fabellum and is stripped; definitions are
    /// hoisted to the top of the output because Fabellum only allows them at
    /// the top level (spec §4.3a). Plain string paths and Ren'Py `Composite`
    /// values map; other `im` values and trailing `at` transforms are skipped
    /// with a warning. A trailing colon opens a block of transform properties,
    /// which are not in Fabellum Script: the whole block is skipped.
    pub(super) fn image(&mut self, line: &Line, tail: &str) {
        // `image NAME = Expression(` — a dynamic image whose value spans
        // lines is skipped whole, like a multi-line `default`.
        let balance = delim_balance(&line.text);
        if balance > 0 {
            self.warn(
                line,
                "`image` skipped; multi-line expressions are not in Fabellum Script",
            );
            self.skip_expression(line);
            return;
        }
        if tail.trim_end().ends_with(':') {
            self.warn(
                line,
                "`image` block skipped; transform properties are not in Fabellum Script",
            );
            // Inside an already-skipped region (`init`, `screen`, …) the
            // outer header covers the body; replacing it would end the
            // region early at the block's indentation.
            if self.skip_from.is_none() {
                self.skip_from = Some(line.indent);
            }
            return;
        }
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
        // Every word must map to a plain identifier: Fabellum's lexer cannot
        // lex a word that starts with a digit (`4p`), so such a name is
        // skipped rather than emitted as output that would not compile.
        // Hyphens (`splash-glitch2`) map to underscores.
        let words: Option<Vec<String>> = if words.is_empty() {
            None
        } else {
            words
                .iter()
                .map(|word| normalize_display_name(word))
                .collect()
        };
        let Some(words) = words else {
            self.warn(
                line,
                "`image` skipped; the name must be plain identifier words",
            );
            return;
        };
        let value = value.trim();
        if value.starts_with("Composite")
            && value["Composite".len()..].trim_start().starts_with('(')
        {
            self.composite_image(line, &words, value);
            return;
        }
        if !value.starts_with(['"', '\'']) {
            self.warn(
                line,
                "`image` skipped; only string paths map, other `im` values do not",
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
        let path = normalize_string(path);
        self.defines
            .push(format!("image {} = {path}", words.join(" ")));
    }

    /// `$ …` — Ren'Py's inline-expression sugar. `$ x = value` introduces
    /// the variable when it is new (`let x = value`) and reassigns it
    /// afterwards (`x = value`); a compound operator (`x += 1`) desugars to
    /// a full assignment (`x = x + 1`). The value maps only over declared
    /// variables, literals, and the operators both languages share —
    /// anything else (a call, a list, a dotted name, an undeclared
    /// variable) is skipped with a warning rather than emitted verbatim,
    /// because the output would not compile. A `$` statement that spans
    /// several lines is arbitrary Python: the whole statement is skipped.
    pub(super) fn dollar(&mut self, line: &Line) {
        let balance = delim_balance(&line.text);
        if balance > 0 {
            self.warn(
                line,
                "`$` statement skipped; multi-line expressions are not in Fabellum Script",
            );
            self.skip_expression(line);
            return;
        }
        let rest = line.text[1..].trim();
        let Some((name, op, rhs)) = split_assign(rest) else {
            self.warn(
                line,
                "`$` statement skipped; only assignments to plain names map",
            );
            return;
        };
        let Some(value) = map_expression(&rhs, &self.declared) else {
            self.warn(
                line,
                "`$` assignment skipped; the value must use declared variables and literals",
            );
            return;
        };
        if let Some(kind) = kind_of_literal(&value) {
            self.remember_kind(&name, kind);
        }
        if self.declarations_only {
            if matches!(op, AssignOp::Set) {
                self.declared.insert(name);
            }
            return;
        }
        match op {
            AssignOp::Set if self.declared.contains(&name) => {
                self.emit(line, &format!("{name} = {value}"));
            }
            AssignOp::Set => {
                self.declared.insert(name.clone());
                self.emit(line, &format!("let {name} = {value}"));
            }
            compound if self.declared.contains(&name) => {
                self.emit(
                    line,
                    &format!("{name} = {name} {} {value}", compound.infix()),
                );
            }
            _ => {
                self.warn(
                    line,
                    "`$` assignment skipped; the variable is not declared yet",
                );
            }
        }
    }
}
