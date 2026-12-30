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
//! `transform` (reusable placements), and `tags` (the `as` clause on
//! `show`). `condition` validates branch and loop conditions.

mod audio;
mod backfill;
mod composite;
mod condition;
mod continuation;
mod declarations;
mod define;
pub(super) use declarations::collect_declarations;
mod depth;
mod dialogue;
mod display;
mod flat;
mod labels;
mod mapped;
mod mapper;
mod params;
mod scene;
mod screen;
mod statement;
mod tags;
mod transform;
mod translate;

use std::collections::{HashMap, HashSet};

use crate::Diagnostic;
use crate::scan::Line;
use mapper::Mapper;

pub(crate) use labels::label_names;
pub(crate) use mapped::Mapped;
pub(crate) use params::{arg_value, call_sites, candidates, kind_of, retained};
pub(crate) use screen::Screens;
use std::rc::Rc;
pub(crate) use transform::emitted_transform_names;
pub(crate) use translate::translations;

/// Words that introduce a position or transition, never a sprite expression.
const POSITION_WORDS: [&str; 5] = ["at", "with", "behind", "zorder", "before"];

/// Maps scanned Ren'Py lines to a [`Mapped`], knowing no variables beyond
/// this script's own and no labels beyond the ones this script defines.
pub(super) fn map(lines: &[Line]) -> Mapped {
    let labels = labels::label_names(lines);
    let params = params::retained(params::candidates(lines), &params::call_sites(lines));
    // A single script is its own project: the transform names it emits are
    // exactly the ones its `show ... at …` may reference.
    let emitted_transforms = transform::emitted_transform_names(lines);
    // The declaration pass runs first: a screen body may read any name this
    // script introduces with `define`/`default`/`$`, exactly like a project
    // import seeds the whole project's names.
    let mut known = HashSet::new();
    let mut kinds = HashMap::new();
    collect_declarations(lines, &mut known, &mut kinds);
    let screens = Rc::new(Screens::collect([lines], &known));
    map_with(
        lines,
        &mut known,
        &mut kinds,
        &labels,
        &params,
        &screens,
        &emitted_transforms,
    )
}

/// Maps scanned Ren'Py lines, additionally knowing the names the rest of
/// the project introduced — a `$ x += 1` maps only over declared variables.
/// `known` is seeded with the project-wide set and updated with whatever
/// this script introduces, so a project import carries the declarations
/// from script to script: the first `$ x = …` declares `x` with `let`,
/// every later one assigns. `kinds` carries the same way for what the
/// project says about each name's kind — a `define` literal in one script
/// gives a condition comparing two names in another the pair's kind.
/// `labels` is the project-wide set of label names every script defines;
/// a transfer outside it gets a stub (see [`declare_stub_labels`]).
/// `params` carries the label parameter lists the pre-pass retained
/// (see [`params`]): a `label` header emits its list, a `call` its
/// arguments, and a condition reading a parameter name gets no phantom.
/// `emitted_transforms` is the project-wide set of transform names a
/// `show ... at …` may reference; it holds only names whose block emits at
/// least one property, so a reference is never left dangling.
pub(super) fn map_with(
    lines: &[Line],
    known: &mut HashSet<String>,
    kinds: &mut HashMap<String, condition::ReadKind>,
    labels: &HashSet<String>,
    params: &HashMap<String, Vec<String>>,
    screens: &Rc<Screens>,
    emitted_transforms: &HashSet<String>,
) -> Mapped {
    let flat = flat::flat_labels(lines);
    let mut mapper = Mapper {
        screens: Rc::clone(screens),
        emitted_transforms: emitted_transforms.clone(),
        flat,
        declared: std::mem::take(known),
        kinds: std::mem::take(kinds),
        labels: labels.clone(),
        label_params: params.clone(),
        ..Mapper::default()
    };
    for (index, line) in lines.iter().enumerate() {
        mapper.offset = mapper.flat.offsets[index];
        mapper.line(line);
    }
    mapper.finish_statement();
    // A block left open at end of input is closed like any other.
    mapper.close_transform_block();
    mapper.close_scene_block();
    mapper.close_translate_block();
    // A branch whose body was entirely skipped would be an empty block,
    // which Fabellum rejects; backfill `pass` before assembling.
    backfill::backfill_empty_bodies(&mut mapper.out);
    // A screen definition may `Jump`/`Call` a label no script defines; the
    // stub machinery covers those transfers too, so a missing target gets
    // the same warning and stub as a statement-level transfer.
    for (keyword, target) in screen::literal_transfers(&mapper.screen_defs) {
        if !mapper.labels.contains(&target) {
            mapper.warn_at(
                0,
                &format!(
                    "`{keyword} {target}` targets a label no script defines; an empty stub is declared"
                ),
            );
            mapper.missing_labels.push(target);
        }
    }
    *known = std::mem::take(&mut mapper.declared);
    *kinds = std::mem::take(&mut mapper.kinds);
    Mapped {
        defines: mapper.defines,
        transforms: mapper.transforms,
        screen_defs: std::mem::take(&mut mapper.screen_defs),
        tables: mapper.tables,
        init_defines: mapper.init_defines,
        phantom_lets: Vec::new(),
        stub_labels: Vec::new(),
        statements: mapper.out,
        reads: std::mem::take(&mut mapper.reads),
        missing_labels: std::mem::take(&mut mapper.missing_labels),
        declared: known.clone(),
        param_names: params::declared_names(params),
        warnings: mapper.warnings,
        errors: mapper.errors,
    }
}

/// Declares a stub label for every transfer target no script defines —
/// decompiled sources can reference labels they never define (the game
/// itself may guard with `renpy.has_label`). The stub's `return` body
/// resumes a `call` site correctly and ends a `jump` flow cleanly; the
/// names are deduplicated, so one missing label gets one stub however
/// many sites jump to it.
pub(crate) fn declare_stub_labels(mapped: &mut Mapped) {
    let mut names = std::mem::take(&mut mapped.missing_labels);
    names.sort();
    names.dedup();
    for name in names {
        mapped
            .stub_labels
            .push(format!("label {name}:\n    return"));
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
        // `_return` is the built-in screen return value (spec §4.16); a
        // phantom `let` would shadow the built-in the compiler reads.
        if name == "_return" {
            continue;
        }
        // A retained label parameter declares the name itself; a phantom
        // `let` would collide with the parameter on type.
        if mapped.param_names.contains(&name) {
            continue;
        }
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
