// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Statement mapping: Ren'Py lines to Fabellum Script lines.
//!
//! Scanned lines enter through [`map`] and [`map_with`], which run the
//! dispatcher in `mapper` and collect its [`Mapped`] output. Constructions
//! with a Fabellum equivalent are rewritten (spec §8); project configuration
//! is skipped with a warning; anything else is an error. The statement
//! handlers live in `define` (definition-introducing statements),
//! `statement` (labels, menus, and control flow), `display` (`scene`,
//! `show`, `hide`), `audio` (audio and timing), `dialogue` (dialogue
//! lines), `scene` (scene blocks with transform properties), and
//! `transform` (reusable placements). `condition` validates branch and
//! loop conditions.

mod audio;
mod backfill;
mod condition;
mod define;
mod dialogue;
mod display;
mod flat;
mod mapped;
mod mapper;
mod scene;
mod statement;
mod transform;
mod translate;

use std::collections::HashSet;

use crate::Diagnostic;
use crate::scan::Line;
use mapper::Mapper;

pub(crate) use mapped::Mapped;
pub(crate) use translate::merge_pairs;

/// Words that introduce a position or transition, never a sprite expression.
const POSITION_WORDS: [&str; 4] = ["at", "with", "behind", "zorder"];

/// Maps scanned Ren'Py lines to a [`Mapped`], knowing no variables beyond
/// this script's own.
pub(super) fn map(lines: &[Line]) -> Mapped {
    map_with(lines, &mut HashSet::new())
}

/// Maps scanned Ren'Py lines, additionally knowing the names the rest of
/// the project introduced — a `$ x += 1` maps only over declared variables.
/// `known` is seeded with the project-wide set and updated with whatever
/// this script introduces, so a project import carries the declarations
/// from script to script: the first `$ x = …` declares `x` with `let`,
/// every later one assigns.
pub(super) fn map_with(lines: &[Line], known: &mut HashSet<String>) -> Mapped {
    // Which transforms `show ... at …` may reference is decided before the
    // mapping starts, so a reference is never left dangling when its block
    // turns out to emit nothing.
    let emitted_transforms = transform::emitted_transform_names(lines);
    let flat = flat::flat_labels(lines);
    let mut mapper = Mapper {
        emitted_transforms,
        flat,
        declared: std::mem::take(known),
        ..Mapper::default()
    };
    for (index, line) in lines.iter().enumerate() {
        mapper.offset = mapper.flat.offsets[index];
        mapper.line(line);
    }
    // A block left open at end of input is closed like any other.
    mapper.close_transform_block();
    mapper.close_scene_block();
    mapper.close_translate_block();
    // A branch whose body was entirely skipped would be an empty block,
    // which Fabellum rejects; backfill `pass` before assembling.
    backfill::backfill_empty_bodies(&mut mapper.out);
    *known = std::mem::take(&mut mapper.declared);
    Mapped {
        defines: mapper.defines,
        transforms: mapper.transforms,
        tables: mapper.tables,
        init_defines: mapper.init_defines,
        phantom_lets: Vec::new(),
        statements: mapper.out,
        defined: mapper.defined,
        reads: std::mem::take(&mut mapper.reads),
        declared: known.clone(),
        warnings: mapper.warnings,
        errors: mapper.errors,
    }
}

/// Declares the variables conditions read but nothing introduces — Ren'Py
/// globals set in `python:` blocks, which the import skips. Each gets a
/// hoisted top-level `let` with a fresh-game value and a warning, so the
/// story flow survives instead of dropping the branch (the analyzer
/// rejects a read of an undeclared name). Returns the warnings.
pub(crate) fn declare_phantoms(mapped: &mut Mapped, declared: &HashSet<String>) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (name, value) in condition::phantoms(&mapped.reads, declared) {
        mapped.phantom_lets.push(format!("let {name} = {value}"));
        out.push(Diagnostic {
            file: None,
            line: 1,
            message: format!(
                "`{name}` is read but never introduced (set in a `python:` block?); declared as `{value}`"
            ),
        });
    }
    out
}
