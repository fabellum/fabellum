// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Definition-introducing statements: `define`/`default` → `let`, `image`,
//! and `$ …` assignments.

use crate::scan::Line;
use crate::text::{
    find_string_span, is_character_call, is_label_name, paren_balance, simple_assign,
    split_image_assign, strip_translation_wrapper,
};

use super::Mapper;

impl Mapper {
    /// `default x = expr` and `define NAME = expr` introduce game-wide
    /// variables — the counterpart is a top-level `let` (spec §8). Ren'Py
    /// translation wrappers (`_(…)`, `_p(…)`) around the value are dropped
    /// with a warning: Fabellum Script has no translation wrapper. A
    /// `define` of a `Character(...)` is a character definition; character
    /// names are implicit in Fabellum, so it is skipped with a warning.
    pub(super) fn default_define(&mut self, line: &Line, keyword: &str, tail: &str) {
        let Some((name, rhs)) = simple_assign(tail) else {
            self.warn(
                line,
                &format!("`{keyword}` skipped; only simple `name = value` forms map to `let`"),
            );
            return;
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
    pub(super) fn image(&mut self, line: &Line, tail: &str) {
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

    /// `$ …` — Ren'Py's inline-expression sugar. A first `$ x = rhs` introduces
    /// the variable (`let x = rhs`); later ones and compound operators are kept
    /// verbatim so they compile as assignments. A `$` call whose arguments
    /// span several lines is arbitrary Python: the whole call is skipped.
    pub(super) fn dollar(&mut self, line: &Line) {
        let balance = paren_balance(&line.text);
        if balance > 0 {
            self.warn(
                line,
                "`$` call skipped; arbitrary Python calls are not in Fabellum Script",
            );
            self.skip_parens = Some(balance);
            return;
        }
        let rest = line.text[1..].trim();
        if let Some((name, rhs)) = simple_assign(rest)
            && self.declared.insert(name.clone())
        {
            self.emit(line, &format!("let {name} = {rhs}"));
        } else {
            self.emit(line, &line.text);
        }
    }
}
