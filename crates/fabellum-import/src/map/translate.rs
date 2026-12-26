// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Translation blocks: Ren'Py `translate` blocks and the `language` statement.
//!
//! `translate <lang> strings:` blocks (and identifier blocks whose body is
//! `old`/`new` pairs) map to a hoisted Fabellum `table <lang>:` (spec §4.14).
//! Blocks with statement bodies or `python:` have no Fabellum equivalent and
//! are skipped with a warning; `language <name>` becomes `language "<name>"`.

use crate::scan::Line;
use crate::text::{find_string_span, is_definition_name, split_first_word};

use super::Mapper;

/// A `translate` block whose `old`/`new` pairs are being collected.
#[derive(Default)]
pub(super) struct OpenBlock {
    /// Language the collected pairs feed (`table <lang>:`).
    lang: String,
    /// 1-based line of the header, for warnings about the block.
    number: usize,
    /// Indentation of the header; body lines are indented deeper.
    indent: usize,
    /// The `old` literal awaiting its `new`.
    pending: Option<String>,
    /// Collected original/translation literal pairs, in source order.
    pairs: Vec<(String, String)>,
    /// True once the body turned out to be statement lines rather than
    /// `old`/`new` pairs; the rest of the block is then skipped.
    statements: bool,
}

impl Mapper {
    /// Opens a `translate <lang> …:` block. `strings:` and identifier blocks
    /// collect `old`/`new` pairs; `python:` blocks and malformed headers are
    /// skipped. Which body form an identifier block has is decided by its
    /// first body line (see [`Mapper::translate_body`]).
    pub(super) fn translate(&mut self, line: &Line, tail: &str) {
        let mut words = tail.split_whitespace();
        let Some(lang) = words.next().map(|word| word.trim_end_matches(':')) else {
            self.warn(
                line,
                "`translate` skipped; expected `translate <language> …:`",
            );
            return;
        };
        let kind_word = words.next();
        if !line.text.ends_with(':') || words.next().is_some() {
            self.warn(
                line,
                "`translate` skipped; expected `translate <language> …:`",
            );
            return;
        }
        if !is_definition_name(lang) {
            self.warn(
                line,
                "`translate` skipped; the language must be a plain name",
            );
            return;
        }
        let kind = kind_word.map_or("", |word| word.trim_end_matches(':'));
        if kind == "python" {
            self.warn(
                line,
                "`translate` python block skipped; arbitrary code is not in Fabellum Script",
            );
            self.skip_from = Some(line.indent);
            self.skip_init = false;
            return;
        }
        self.translate_block = Some(OpenBlock {
            lang: lang.to_string(),
            number: line.number,
            indent: line.indent,
            ..OpenBlock::default()
        });
    }

    /// True when `line` is a body line of the open `translate` block.
    pub(super) fn in_translate_body(&self, line: &Line) -> bool {
        self.translate_block
            .as_ref()
            .is_some_and(|block| line.indent > block.indent)
    }

    /// One body line of an open `translate` block. `old`/`new` literals are
    /// collected into pairs; any other line marks the block as a statement
    /// body (label-translation form), which is skipped from there on.
    pub(super) fn translate_body(&mut self, line: &Line) {
        if self
            .translate_block
            .as_ref()
            .is_some_and(|block| block.statements)
        {
            return;
        }
        let (keyword, tail) = split_first_word(&line.text);
        match keyword {
            "old" => {
                let Some(literal) = self.pair_literal(tail, line, "old") else {
                    return;
                };
                let replaced = self
                    .translate_block
                    .as_mut()
                    .is_some_and(|block| block.pending.replace(literal).is_some());
                if replaced {
                    self.warn(line, "`old` dropped; the previous `old` had no `new`");
                }
            }
            "new" => {
                let Some(literal) = self.pair_literal(tail, line, "new") else {
                    return;
                };
                let pair = self
                    .translate_block
                    .as_mut()
                    .and_then(|block| block.pending.take().map(|old| (old, literal)));
                match pair {
                    Some(pair) => {
                        if let Some(block) = self.translate_block.as_mut() {
                            block.pairs.push(pair);
                        }
                    }
                    None => self.warn(line, "`new` dropped; no `old` before it"),
                }
            }
            _ => {
                if let Some(block) = self.translate_block.as_mut() {
                    block.statements = true;
                }
                self.warn(
                    line,
                    "`translate` block skipped; only `old`/`new` string pairs map to Fabellum tables",
                );
            }
        }
    }

    /// Ends the open `translate` block: collected pairs merge into the
    /// language's table, keeping the last value of a repeated key at the
    /// first position (Fabellum rejects duplicate table keys).
    pub(super) fn close_translate_block(&mut self) {
        let Some(block) = self.translate_block.take() else {
            return;
        };
        if block.pending.is_some() {
            self.warn_at(
                block.number,
                "`translate` block dropped an `old` with no `new`",
            );
        }
        if block.statements || block.pairs.is_empty() {
            return;
        }
        match self.tables.iter_mut().find(|(name, _)| *name == block.lang) {
            Some((_, entries)) => merge_pairs(entries, block.pairs),
            None => self.tables.push((block.lang, block.pairs)),
        }
    }

    /// The hoisted `table <lang>:` blocks, one per language, in the order the
    /// languages first appeared.
    pub(super) fn translate_tables(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (lang, entries) in &self.tables {
            out.push(format!("table {lang}:"));
            for (old, new) in entries {
                out.push(format!("    {old} = {new}"));
            }
        }
        out
    }

    /// `language <name>` activates a translation table; only plain names map,
    /// dynamic expressions like `gui.language` are skipped.
    pub(super) fn language(&mut self, line: &Line, tail: &str) {
        let name = tail.trim();
        if !name.is_empty() && is_definition_name(name) {
            self.emit(line, &format!("language \"{name}\""));
        } else {
            self.warn(line, "`language` skipped; only plain language names map");
        }
    }

    /// Extracts the string literal of an `old`/`new` line; trailing content
    /// after the literal means the line is not a plain pair and is dropped.
    fn pair_literal(&mut self, tail: &str, line: &Line, which: &str) -> Option<String> {
        let Some((string, _, end)) = find_string_span(tail) else {
            self.warn(line, &format!("`{which}` skipped; expected a string"));
            return None;
        };
        if !tail[end..].trim().is_empty() {
            self.warn(
                line,
                &format!("`{which}` skipped; trailing content after the string"),
            );
            return None;
        }
        Some(string.to_string())
    }
}

/// Merges `pairs` into `entries`, replacing the value of a repeated key while
/// keeping its first position.
fn merge_pairs(entries: &mut Vec<(String, String)>, pairs: Vec<(String, String)>) {
    for (old, new) in pairs {
        match entries.iter_mut().find(|(key, _)| *key == old) {
            Some(slot) => slot.1 = new,
            None => entries.push((old, new)),
        }
    }
}
