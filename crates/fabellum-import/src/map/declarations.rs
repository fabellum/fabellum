// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Index definitions and infer types without rendering the story twice.
use super::{Mapper, condition::ReadKind};
use crate::{
    scan::Line,
    text::{delim_balance, quote_open, split_first_word},
};
use std::collections::{HashMap, HashSet};

pub(crate) fn collect_declarations(
    lines: &[Line],
    names: &mut HashSet<String>,
    kinds: &mut HashMap<String, ReadKind>,
) {
    let Some(last) = lines.iter().rposition(|line| {
        let keyword = split_first_word(&line.text).0;
        matches!(keyword, "define" | "default" | "if" | "elif" | "while")
            || keyword.starts_with('$')
    }) else {
        return;
    };
    let mut mapper = Mapper {
        declarations_only: true,
        kinds: std::mem::take(kinds),
        ..Mapper::default()
    };
    for line in &lines[..=last] {
        mapper.line(line);
        // Keep only facts and structural state. The output pass owns diagnostics.
        mapper.out.clear();
        mapper.reads.clear();
        mapper.warnings.clear();
        mapper.errors.clear();
        mapper.defines.clear();
        mapper.transforms.clear();
    }
    names.extend(mapper.defined);
    *kinds = mapper.kinds;
}

impl Mapper {
    // The common dispatcher already handles skipped bodies, continuations
    // and skipped elif chains. Only these statements establish facts or
    // change which subsequent lines may introduce them.
    pub(super) fn declaration_line(&mut self, line: &Line) {
        let (keyword, tail) = split_first_word(&line.text);
        match keyword {
            "define" | "default" => self.default_define(line, keyword, tail),
            word if word.starts_with('$') => self.dollar(line),
            "if" | "elif" => self.branch(line, keyword, tail),
            "while" => self.while_(line, tail),
            "init" => self.init(line, tail),
            "image" | "call" | "jump" | "jump_out" if delim_balance(&line.text) > 0 => {
                self.skip_expression(line);
            }
            "image" | "show" | "scene" | "transform" | "translate" | "screen" | "style"
            | "python" | "parallel" | "for" | "try" | "except" | "finally"
                if line.text.ends_with(':') =>
            {
                self.skip_from = Some(line.indent);
            }
            _ if quote_open(&line.text) => self.join_dialogue(line),
            _ => {}
        }
    }
}
