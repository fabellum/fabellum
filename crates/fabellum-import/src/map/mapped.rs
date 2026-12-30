// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The parts of one mapped Ren'Py script, kept separate so a project import
//! can hoist every script's definitions to the top of the merged script
//! before concatenating the statements.

use std::collections::{HashMap, HashSet};

use super::condition;
use crate::Diagnostic;

/// The result of mapping one Ren'Py script: hoisted definition blocks, the
/// statement lines, and diagnostics. The parts stay separate so a project
/// import can hoist every script's definitions to the top of the merged
/// script before concatenating the statements.
#[derive(Default)]
pub(crate) struct Mapped {
    /// Mapped `image` definitions, in source order.
    pub defines: Vec<String>,
    /// Mapped `transform` definitions, in source order.
    pub transforms: Vec<String>,
    /// Mapped native screen definitions (spec §4.16), each a complete
    /// definition (header plus body), in source order.
    pub screen_defs: Vec<String>,
    /// Translation tables as `(language, pairs)`, in first-appearance order.
    pub tables: Vec<(String, Vec<(String, String)>)>,
    /// `let` lines from `define`/`default` inside `init` blocks.
    pub init_defines: Vec<String>,
    /// Top-level `let` lines fabricated for variables the conditions read
    /// but no script introduces (Ren'Py globals set in `python:` blocks).
    pub phantom_lets: Vec<String>,
    /// Top-level stub labels declared for transfer targets no script
    /// defines: `label NAME:` with a `return` body, deduplicated.
    pub stub_labels: Vec<String>,
    /// The mapped statement lines, labels and blocks included.
    pub statements: Vec<String>,
    /// Variables this script's conditions read, with the kind each read
    /// implies — a project import declares the ones nothing introduces.
    pub reads: Vec<(String, condition::ReadKind)>,
    /// `jump`/`call` targets this script maps but no script defines — the
    /// merged import declares a stub label for each.
    pub missing_labels: Vec<String>,
    /// Every name this script knows after mapping: the project-wide set it
    /// was seeded with plus whatever `define`/`default`/`$ x = …`
    /// introduced here.
    pub declared: HashSet<String>,
    /// Names the retained label parameters declare: a phantom `let` for one
    /// would collide with the parameter on type — the parameter is the
    /// declaration.
    pub param_names: HashSet<String>,
    pub warnings: Vec<Diagnostic>,
    pub errors: Vec<Diagnostic>,
}

impl Mapped {
    /// Joins the parts into one `.fbl` script. Hoisted definitions come
    /// first: Fabellum requires them at the top level regardless of where
    /// Ren'Py allowed them (spec §4.3a, §4.3b).
    pub(crate) fn script(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        out.extend(self.defines.iter().cloned());
        out.extend(self.transforms.iter().cloned());
        out.extend(self.screen_defs.iter().cloned());
        out.extend(format_tables(&self.tables));
        out.extend(self.init_defines.iter().cloned());
        out.extend(self.phantom_lets.iter().cloned());
        out.extend(self.stub_labels.iter().cloned());
        out.extend(self.statements.iter().cloned());
        if out.is_empty() {
            String::new()
        } else {
            format!("{}\n", out.join("\n"))
        }
    }
}

/// The hoisted `table <lang>:` blocks, one per language, in the order the
/// languages first appeared.
fn format_tables(tables: &[(String, Vec<(String, String)>)]) -> Vec<String> {
    let mut out = Vec::new();
    for (lang, entries) in tables {
        out.push(format!("table {lang}:"));
        // Preserve first appearance but use the last translation, even
        // when a key repeats within the very first block of a catalog.
        let mut keys = Vec::new();
        let mut values = HashMap::new();
        for (old, new) in entries {
            if values.insert(old, new).is_none() {
                keys.push(old);
            }
        }
        for old in keys {
            out.push(format!("    {old} = {}", values[old]));
        }
    }
    out
}
