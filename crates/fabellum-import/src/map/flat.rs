// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Flat label bodies: Ren'Py's `label` block is optional (parser.py
//! `label_statement`), so a script that does not indent its label bodies
//! parses as empty labels plus a flat sequence of statements that fall
//! through in file order — Katawa Shoujo's scripts are written this way.
//! Fabellum requires every label body to be a non-empty indented block
//! (spec §4.1), so the importer synthesizes the structure: the lines
//! between a flat label and the next label at the same indent move into
//! the label's body, and a label whose region is empty jumps to the next
//! label — the exact fall-through equivalent.

use std::collections::HashMap;

use crate::scan::Line;
use crate::text::{is_label_name, split_first_word};

/// The structural fix for flat scripts, computed before mapping starts.
#[derive(Default)]
pub(super) struct FlatLabels {
    /// Per-line output indent offset: a line inside a synthesized label
    /// body is shifted right by one level (four spaces). Regions nest, so
    /// offsets add up.
    pub offsets: Vec<usize>,
    /// Labels whose region is empty (back-to-back labels, or a label at
    /// end of input), by source line number: the label to jump to for
    /// fall-through, or `None` at end of input, where `pass` keeps the
    /// body non-empty.
    pub jumps: HashMap<usize, Option<String>>,
}

/// True for a line that opens a label: the `label` keyword with a `:`-ended
/// tail. A Python `label = …` inside a skipped block is not one.
fn is_label_header(line: &Line) -> bool {
    split_first_word(&line.text).0 == "label"
        && line
            .text
            .split_whitespace()
            .last()
            .is_some_and(|w| w.ends_with(':'))
}

/// The target name of a label header line, for the jump synthesis.
fn label_target(line: &Line) -> Option<String> {
    let (_, tail) = split_first_word(&line.text);
    let name = tail.split_once('(').map_or(tail, |(bare, _)| bare);
    let name = name.trim().trim_end_matches(':');
    is_label_name(name).then(|| name.to_string())
}

/// Computes the per-line indent offsets and the empty-region jump fixes.
pub(super) fn flat_labels(lines: &[Line]) -> FlatLabels {
    let mut result = FlatLabels {
        offsets: vec![0; lines.len()],
        jumps: HashMap::new(),
    };
    for (i, line) in lines.iter().enumerate() {
        if !is_label_header(line) {
            continue;
        }
        // A flat label: the next significant line is not indented deeper,
        // so Ren'Py gives the label an empty block.
        let Some(next) = lines.get(i + 1) else {
            result.jumps.insert(line.number, None);
            continue;
        };
        if next.indent > line.indent {
            continue;
        }
        // The body runs to the next label at the same indent or shallower;
        // deeper labels (nested in a menu, say) do not close the region.
        let end = lines[i + 1..]
            .iter()
            .position(|l| is_label_header(l) && l.indent <= line.indent)
            .map_or(lines.len(), |p| i + 1 + p);
        if end == i + 1 {
            // Empty region: Ren'Py falls through into the next label.
            result
                .jumps
                .insert(line.number, lines.get(end).and_then(label_target));
            continue;
        }
        for offset in &mut result.offsets[i + 1..end] {
            *offset += 4;
        }
    }
    result
}
