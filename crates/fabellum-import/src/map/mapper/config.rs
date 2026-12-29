// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::Mapper;
use crate::scan::Line;
use crate::text::split_first_word;

/// The keyword an `init` line wraps, if any: `init -501 screen …` →
/// `screen`, `init python:` → `python`, `init offset = N` → `offset`.
/// Priorities (`-1`, `499`) are not keywords.
fn init_sub_keyword(tail: &str) -> Option<&str> {
    tail.split_whitespace()
        .map(|word| word.trim_end_matches([':', '=']))
        .find(|word| !word.is_empty() && !word.chars().all(|c| c.is_ascii_digit() || c == '-'))
}

impl Mapper {
    /// Handles a line inside an open `skip_from` block: lines indented deeper
    /// than the block header are skipped. With `skip_init`, `image`,
    /// `transform`, `define`, and `default` lines still map (definitions are
    /// hoisted). Returns true when the line was consumed.
    pub(super) fn skip_body(&mut self, line: &Line) -> bool {
        let Some(header) = self.skip_from else {
            return false;
        };
        if line.indent <= header {
            return false;
        }
        if self.skip_init {
            let (keyword, tail) = split_first_word(&line.text);
            match keyword {
                "image" => self.image(line, tail),
                "transform" => self.transform(line, tail),
                "define" | "default" => self.init_define(line, keyword, tail),
                _ => {}
            }
        }
        true
    }

    /// `parallel:` runs animations concurrently; concurrent execution is not
    /// in Fabellum Script, so the block is skipped with a warning.
    pub(super) fn parallel(&mut self, line: &Line) {
        self.warn(
            line,
            "`parallel` skipped; concurrent execution is not in Fabellum Script",
        );
        if line.text.ends_with(':') {
            self.skip_from = Some(line.indent);
        }
    }

    pub(super) fn skip_config(&mut self, line: &Line, keyword: &str) {
        if keyword == "screen" && line.indent == 0 {
            let (_, tail) = split_first_word(&line.text);
            if tail
                .strip_suffix(':')
                .is_some_and(|header| self.screens.get(header).is_some())
            {
                self.skip_from = Some(line.indent);
                return;
            }
        }
        let message: String = match keyword {
            "style" => {
                "`style` skipped; Ren'Py style classes don't map to Fabellum Script styles".into()
            }
            "screen" => "`screen` skipped; presentation is not in Fabellum Script yet".into(),
            _ => "`python` skipped; arbitrary code is not in Fabellum Script".into(),
        };
        self.warn(line, &message);
        if line.text.ends_with(':') {
            self.skip_from = Some(line.indent);
        }
    }

    /// `init [priority] [keyword]:` — a Ren'Py init-phase block. The phase
    /// itself is not in Fabellum Script, so the header always warns; a plain
    /// block's `image`/`transform`/`define`/`default` lines still map (the
    /// definitions are hoisted to the top, spec §4.9), while a `python`,
    /// `screen`, or `style` body holds no Fabellum definitions. `init
    /// offset = N` only shifts Ren'Py priorities and is skipped quietly.
    pub(in crate::map) fn init(&mut self, line: &Line, tail: &str) {
        let sub = init_sub_keyword(tail);
        if sub == Some("offset") {
            return;
        }
        let message = match sub {
            Some("python") => "`python` block skipped; arbitrary code is not in Fabellum Script",
            Some("screen") => "`screen` skipped; presentation is not in Fabellum Script yet",
            Some("style") => {
                "`style` skipped; Ren'Py style classes don't map to Fabellum Script styles"
            }
            _ => "`init` block skipped; not in Fabellum Script yet",
        };
        self.warn(line, message);
        if line.text.ends_with(':') {
            self.skip_from = Some(line.indent);
            self.skip_init = !matches!(sub, Some("python" | "screen" | "style"));
        }
    }

    /// Python control flow that Fabellum cannot express (`for`, `try`, …).
    /// The header is skipped with a warning; if it opens a block (ends with
    /// `:`) the whole indented body is skipped too.
    pub(super) fn skip_python(&mut self, line: &Line, keyword: &str) {
        self.warn(
            line,
            &format!("`{keyword}` skipped; Python control flow is not in Fabellum Script"),
        );
        if line.text.ends_with(':') {
            self.skip_from = Some(line.indent);
            self.skip_init = false;
        }
    }
}
