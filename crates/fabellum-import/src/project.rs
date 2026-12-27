// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Project import: many Ren'Py scripts of one game merged into a single
//! Fabellum Script, so cross-file labels and variables resolve.
//!
//! Each script is mapped on its own (Ren'Py state — flat labels, open
//! blocks, menus — is per-file), then the parts are merged: definitions
//! hoist to the top in file order, translation tables merge per language,
//! and statements concatenate in file order. A name introduced by
//! `define`/`default` in any script is declared in every script, so a
//! `$ x += 1` in one file sees the `default x` of another; a name first
//! introduced by `$ x = …` is declared with `let` in the script that
//! introduces it, and the later scripts assign it (Fabellum rejects a
//! duplicate variable).

use std::collections::{HashMap, HashSet};

use crate::map::merge_pairs;
use crate::map::{
    Mapped, call_sites, candidates, declare_phantoms, declare_stub_labels, label_names, map_with,
    retained,
};
use crate::scan;
use crate::{Diagnostic, Import};

/// One script of a Ren'Py project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFile {
    /// Name shown in diagnostics, e.g. `game/script.rpy`.
    pub name: String,
    /// The Ren'Py script text.
    pub source: String,
}

/// Converts a whole Ren'Py project to one Fabellum Script.
///
/// # Errors
///
/// Returns every diagnostic of every script, each tagged with its file;
/// the caller decides whether to abort (the CLI does).
pub fn import_project(files: &[ProjectFile]) -> Result<Import, Vec<Diagnostic>> {
    let scans: Vec<Vec<scan::Line>> = files.iter().map(|f| scan::scan(&f.source)).collect();
    // The label names the whole project defines — a transfer to a name
    // outside the set gets a stub label (decompiled sources can reference
    // labels they never define).
    let labels: HashSet<String> = scans.iter().flat_map(|lines| label_names(lines)).collect();
    // The label parameter lists and call sites of the whole project: a
    // parameter list survives only if every call of its label can carry its
    // arguments, so the decision is project-wide, like the label set.
    let mut param_candidates = HashMap::new();
    let mut sites = Vec::new();
    for lines in &scans {
        param_candidates.extend(candidates(lines));
        sites.extend(call_sites(lines));
    }
    let params = retained(param_candidates, &sites);
    // Pass 1: the names the whole project introduces with `define`/`default`
    // — every script maps knowing them, so a `$ x += 1` in one script sees
    // the `default x` of another.
    let mut defined = HashSet::new();
    // The kinds the whole project establishes — a `define` literal in one
    // script, a condition in another: a name compared with a name of known
    // kind takes that kind, so a phantom gets the value that compiles.
    let mut kinds = HashMap::new();
    for lines in &scans {
        defined.extend(map_with(lines, &mut HashSet::new(), &mut kinds, &labels, &params).defined);
    }
    // Pass 2: map each script with the project-wide declarations, carrying
    // the names the scripts themselves introduce (`$ x = …`) from script to
    // script, tag every diagnostic with its file, and merge the parts in
    // file order: the first script that introduces a variable declares it
    // with `let`, the later ones assign.
    let mut known = defined.clone();
    let mut merged = Mapped::default();
    let mut errors = Vec::new();
    for (file, lines) in files.iter().zip(&scans) {
        let mapped = map_with(lines, &mut known, &mut kinds, &labels, &params);
        for mut warning in mapped.warnings {
            warning.file = Some(file.name.clone());
            merged.warnings.push(warning);
        }
        for mut error in mapped.errors {
            error.file = Some(file.name.clone());
            errors.push(error);
        }
        merged.defines.extend(mapped.defines);
        merged.transforms.extend(mapped.transforms);
        merged.init_defines.extend(mapped.init_defines);
        merged.phantom_lets.extend(mapped.phantom_lets);
        merged.statements.extend(mapped.statements);
        merged.reads.extend(mapped.reads);
        merged.missing_labels.extend(mapped.missing_labels);
        merged.param_names.extend(mapped.param_names);
        merge_tables(&mut merged.tables, mapped.tables);
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    // Conditions may read Ren'Py globals set in `python:` blocks, which the
    // import skips; whatever no script introduces is declared with a
    // fresh-game value, so the story flow survives.
    let phantoms = declare_phantoms(&mut merged, &known);
    merged.warnings.extend(phantoms);
    declare_stub_labels(&mut merged);
    Ok(Import {
        script: merged.script(),
        warnings: merged.warnings,
    })
}

/// Merges one script's tables into the project tables: the same language
/// combines, a repeated key keeps the last value at the first position
/// (Fabellum rejects duplicate keys).
fn merge_tables(
    into: &mut Vec<(String, Vec<(String, String)>)>,
    tables: Vec<(String, Vec<(String, String)>)>,
) {
    for (lang, entries) in tables {
        match into.iter_mut().find(|(name, _)| *name == lang) {
            Some((_, existing)) => merge_pairs(existing, entries),
            None => into.push((lang, entries)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ProjectFile, import_project};
    use crate::Diagnostic;

    fn file(name: &str, source: &str) -> ProjectFile {
        ProjectFile {
            name: name.to_string(),
            source: source.to_string(),
        }
    }

    #[test]
    fn a_default_in_one_file_declares_a_variable_in_another() {
        let files = [
            file("a.rpy", "default trust = 0\n"),
            file("b.rpy", "label start:\n    $ trust += 1\n    return\n"),
        ];
        let result = import_project(&files).expect("import succeeds");
        // The `default` of file a makes `trust` declared in file b, so the
        // compound assignment maps instead of being skipped.
        assert_eq!(
            result.script,
            "let trust = 0\nlabel start:\n    trust = trust + 1\n    return\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_dollar_assignment_in_one_file_declares_a_variable_in_another() {
        let files = [
            file("a.rpy", "label start:\n    $ trust = 0\n    return\n"),
            file("b.rpy", "label later:\n    $ trust = 1\n    return\n"),
        ];
        let result = import_project(&files).expect("import succeeds");
        // The first `$` introduces the variable with `let`, every later one
        // assigns: Fabellum rejects a duplicate variable (spec §4.9), and a
        // Ren'Py `$ x = …` is an assignment, not a declaration.
        assert_eq!(
            result.script,
            "label start:\n    let trust = 0\n    return\n\
             label later:\n    trust = 1\n    return\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_dollar_introduced_variable_supports_compound_assignments_elsewhere() {
        let files = [
            file("a.rpy", "label start:\n    $ trust = 0\n    return\n"),
            file("b.rpy", "label later:\n    $ trust += 1\n    return\n"),
        ];
        let result = import_project(&files).expect("import succeeds");
        assert_eq!(
            result.script,
            "label start:\n    let trust = 0\n    return\n\
             label later:\n    trust = trust + 1\n    return\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn definitions_from_every_file_are_hoisted_above_all_statements() {
        let files = [
            file(
                "a.rpy",
                "label start:\n    narrator \"opening\"\n    return\n",
            ),
            file(
                "b.rpy",
                "image park = \"park.png\"\nlabel later:\n    narrator \"later\"\n    return\n",
            ),
        ];
        let result = import_project(&files).expect("import succeeds");
        assert_eq!(
            result.script,
            "image park = \"park.png\"\n\
             label start:\n    narrator \"opening\"\n    return\n\
             label later:\n    narrator \"later\"\n    return\n"
        );
    }

    #[test]
    fn errors_carry_the_file_they_came_from() {
        let files = [
            file("a.rpy", "label start:\n    narrator \"ok\"\n    return\n"),
            file("b.rpy", "label later:\n    play\n"),
        ];
        let errors = import_project(&files).expect_err("b.rpy cannot map `play`");
        assert_eq!(
            errors,
            [Diagnostic {
                file: Some("b.rpy".to_string()),
                line: 2,
                message: "`play` needs music or sound".to_string(),
            }]
        );
        assert_eq!(
            errors[0].to_string(),
            "b.rpy:2: `play` needs music or sound"
        );
    }

    #[test]
    fn warnings_carry_the_file_they_came_from() {
        let files = [
            file("a.rpy", "define e = Character(\"Eileen\")\n"),
            file("b.rpy", "label start:\n    narrator \"x\"\n    return\n"),
        ];
        let result = import_project(&files).expect("import succeeds");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert_eq!(result.warnings[0].file.as_deref(), Some("a.rpy"));
        assert!(
            result.warnings[0].message.contains("Character"),
            "{:?}",
            result.warnings[0]
        );
    }

    #[test]
    fn translation_tables_merge_across_files() {
        let files = [
            file(
                "a.rpy",
                "translate english strings:\n    old \"Hi.\"\n    new \"Hello.\"\n",
            ),
            file(
                "b.rpy",
                "translate english strings:\n    old \"Hi.\"\n    new \"Salut.\"\n    old \"Bye.\"\n    new \"Poka.\"\n",
            ),
        ];
        let result = import_project(&files).expect("import succeeds");
        // Same language merges into one table; a repeated key keeps the last
        // value at the first position (Fabellum rejects duplicate keys).
        assert_eq!(
            result.script,
            "table english:\n    \"Hi.\" = \"Salut.\"\n    \"Bye.\" = \"Poka.\"\n"
        );
    }

    #[test]
    fn a_phantom_condition_variable_is_declared_once_for_the_whole_project() {
        let files = [file(
            "a.rpy",
            "label start:\n    if ghost > 1:\n        return\n",
        )];
        let result = import_project(&files).expect("import succeeds");
        assert!(
            result.script.starts_with("let ghost = 0\n"),
            "{}",
            result.script
        );
        assert!(
            result.warnings.iter().any(|w| w.message.contains("ghost")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_condition_variable_declared_in_another_script_is_not_fabricated() {
        let files = [
            file(
                "a.rpy",
                "label start:\n    if trust:\n        narrator \"x\"\n        return\n",
            ),
            file("b.rpy", "label later:\n    $ trust = False\n    return\n"),
        ];
        let result = import_project(&files).expect("import succeeds");
        // File a reads `trust` before file b introduces it: the declaration
        // in b covers the read (Fabellum's variable namespace is flat), so
        // nothing is fabricated and nothing is warned about.
        assert_eq!(
            result.script.matches("let trust").count(),
            1,
            "{}",
            result.script
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_jump_to_a_label_defined_in_another_script_is_not_stubbed() {
        let files = [
            file("a.rpy", "label start:\n    jump later\n"),
            file("b.rpy", "label later:\n    narrator \"x\"\n    return\n"),
        ];
        let result = import_project(&files).expect("import succeeds");
        // The label exists in another script: the transfer maps as-is, no
        // stub and no warning.
        assert_eq!(
            result.script,
            "label start:\n    jump later\nlabel later:\n    narrator \"x\"\n    return\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_missing_label_gets_one_stub_whatever_the_site_count() {
        let files = [
            file("a.rpy", "label start:\n    jump ghost\n"),
            file("b.rpy", "label later:\n    jump ghost\n"),
        ];
        let result = import_project(&files).expect("import succeeds");
        // One stub for the whole project, a warning at every site.
        assert_eq!(result.script.matches("label ghost:").count(), 1);
        assert!(
            result.script.starts_with("label ghost:\n    return\n"),
            "{}",
            result.script
        );
        assert_eq!(result.warnings.len(), 2, "{:?}", result.warnings);
        assert!(
            result.warnings.iter().all(|w| w.message.contains("ghost")),
            "{:?}",
            result.warnings
        );
        assert_eq!(
            result.warnings[0].file.as_deref(),
            Some("a.rpy"),
            "{:?}",
            result.warnings
        );
        assert_eq!(
            result.warnings[1].file.as_deref(),
            Some("b.rpy"),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_define_kind_in_one_script_reaches_a_phantom_in_another() {
        let files = [
            file("a.rpy", "define DRAW = 4\n"),
            file(
                "b.rpy",
                "label start:\n    if _return == DRAW:\n        narrator \"x\"\n        return\n",
            ),
        ];
        let result = import_project(&files).expect("import succeeds");
        // The `define` of file a gives `DRAW` its integer kind project-wide,
        // so the phantom `_return` compared with it in file b is an integer.
        assert!(
            result.script.starts_with("let _return = 0\n"),
            "{}",
            result.script
        );
    }

    #[test]
    fn label_parameters_and_call_arguments_cross_files() {
        let files = [
            file("a.rpy", "label start:\n    call endgame(2.5)\n"),
            file("b.rpy", "label endgame(pause_length = 4.0):\n    pass\n"),
        ];
        let result = import_project(&files).expect("import succeeds");
        // The label of one file carries its parameter into the call of
        // another: the decision is project-wide, like the label set.
        assert_eq!(
            result.script,
            "label start:\n    call endgame(2.5)\n\
             label endgame(pause_length=4.0):\n    pass\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn an_empty_project_imports_to_an_empty_script() {
        let result = import_project(&[]).expect("import succeeds");
        assert_eq!(result.script, "");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }
}
