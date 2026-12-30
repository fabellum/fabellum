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

use crate::map::{
    Mapped, Screens, arg_value, call_sites, candidates, declare_phantoms, declare_stub_labels,
    emitted_transform_names, kind_of, label_names, map_with, retained,
};
use crate::scan;
use crate::{Diagnostic, Import};
use std::rc::Rc;

/// One script of a Ren'Py project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFile {
    /// Name shown in diagnostics, e.g. `game/script.rpy`.
    pub name: String,
    /// The Ren'Py script text.
    pub source: String,
    /// Only import translation pairs, excluding all story declarations.
    pub translations_only: bool,
}

/// Converts a whole Ren'Py project to one Fabellum Script.
///
/// # Errors
///
/// Returns every diagnostic of every script, each tagged with its file;
/// the caller decides whether to abort (the CLI does).
pub fn import_project(files: &[ProjectFile]) -> Result<Import, Vec<Diagnostic>> {
    let mut errors = Vec::new();
    let scans: Vec<Vec<scan::Line>> = files
        .iter()
        .map(|f| {
            if f.translations_only {
                Vec::new()
            } else {
                scan_file(f, &mut errors)
            }
        })
        .collect();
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
    // The transform names the whole project defines — `show ... at NAME` in
    // one script resolves a transform defined in another, mirroring the
    // label set and parameter lists. Only names whose block emits at least
    // one property are in the set, so a reference is never left dangling.
    let emitted_transforms: HashSet<String> = scans
        .iter()
        .flat_map(|lines| emitted_transform_names(lines))
        .collect();
    // Pass 1: the names the whole project introduces with `define`/`default`
    // — every script maps knowing them, so a `$ x += 1` in one script sees
    // the `default x` of another.
    let mut defined = HashSet::new();
    // The kinds the whole project establishes — a `define` literal in one
    // script, a condition in another: a name compared with a name of known
    // kind takes that kind, so a phantom gets the value that compiles.
    let mut kinds = HashMap::new();
    for lines in scans.iter().filter(|lines| !lines.is_empty()) {
        crate::map::collect_declarations(lines, &mut defined, &mut kinds);
    }
    // Screens are collected after the declaration pass: a screen body may
    // read any name the project introduces with `define`/`default`, and a
    // call of a screen defined in another file resolves project-wide.
    let screens = Rc::new(Screens::collect(scans.iter().map(Vec::as_slice), &defined));
    // Pass 2: map each script with the project-wide declarations, carrying
    // the names the scripts themselves introduce (`$ x = …`) from script to
    // script, tag every diagnostic with its file, and merge the parts in
    // file order: the first script that introduces a variable declares it
    // with `let`, the later ones assign.
    let mut known = defined;
    let mut merged = Mapped::default();
    for (file, lines) in files.iter().zip(&scans) {
        let mapped = if file.translations_only {
            crate::map::translations(&scan_file(file, &mut errors))
        } else {
            map_with(
                lines,
                &mut known,
                &mut kinds,
                &labels,
                &params,
                &screens,
                &emitted_transforms,
            )
        };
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
        merged.screen_defs.extend(mapped.screen_defs);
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
    // A label whose required parameters lost every call to a skipped block
    // would keep a required parameter with no call site to type it from;
    // give those parameters a default so the header compiles.
    merged.warnings.extend(default_orphaned_params(
        &mut merged.statements,
        &params,
        &sites,
    ));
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

fn scan_file(file: &ProjectFile, errors: &mut Vec<Diagnostic>) -> Vec<scan::Line> {
    scan::scan(&file.source).unwrap_or_else(|mut error| {
        error.file = Some(file.name.clone());
        errors.push(error);
        Vec::new()
    })
}

/// Combine languages in source order. Resolve keys when emitting the table.
fn merge_tables(
    into: &mut Vec<(String, Vec<(String, String)>)>,
    tables: Vec<(String, Vec<(String, String)>)>,
) {
    for (lang, entries) in tables {
        match into.iter_mut().find(|(name, _)| *name == lang) {
            Some((_, existing)) => existing.extend(entries),
            None => into.push((lang, entries)),
        }
    }
}

/// The labels whose required parameters lost every call to a skipped block:
/// a `call` inside an unmappable condition is dropped by the mapping, so a
/// label whose only callers were such calls keeps a required parameter with
/// no surviving call site to infer its type from — and the label header
/// would not compile. Each such parameter takes a default of the kind its
/// raw call sites imply, so the story flow survives.
fn default_orphaned_params(
    statements: &mut [String],
    params: &HashMap<String, Vec<String>>,
    sites: &[(String, Option<Vec<String>>)],
) -> Vec<Diagnostic> {
    // The labels with at least one surviving call: a `call NAME` in the
    // mapped statements (a call inside a skipped block is gone).
    let surviving: HashSet<String> = statements.iter().filter_map(|s| call_target(s)).collect();
    let mut warnings = Vec::new();
    for (label, specs) in params {
        let orphaned = specs.iter().any(|spec| !spec.contains('=')) && !surviving.contains(label);
        if !orphaned {
            continue;
        }
        let Some(header) = statements
            .iter_mut()
            .find(|s| s.starts_with(&format!("label {label}(")))
        else {
            continue;
        };
        let Some(defaulted) = defaulted_header(label, specs, sites) else {
            continue;
        };
        *header = defaulted;
        warnings.push(Diagnostic {
            file: None,
            line: 0,
            message: format!(
                "label {label}: every call was skipped, so its required \
                 parameters take defaults"
            ),
        });
    }
    warnings
}

/// The label a mapped `call` statement names, or `None` for any other
/// statement: `call f(1)` and `call f` both name `f`. A call inside a label
/// is indented, so leading whitespace is skipped.
fn call_target(statement: &str) -> Option<String> {
    let mut words = statement.split_whitespace();
    if words.next()? != "call" {
        return None;
    }
    let name = words.next()?.split('(').next()?;
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

/// The label header with every required parameter given a default of the
/// kind its raw call sites imply: `label f(a, b=1)` becomes
/// `label f(a="", b=1)`. A defaulted parameter keeps its default.
fn defaulted_header(
    label: &str,
    specs: &[String],
    sites: &[(String, Option<Vec<String>>)],
) -> Option<String> {
    let mut out = Vec::with_capacity(specs.len());
    for (index, spec) in specs.iter().enumerate() {
        if spec.contains('=') {
            out.push(spec.clone());
            continue;
        }
        let kind = param_kind(label, index, spec, sites)?;
        out.push(format!("{spec}={}", default_value(kind)));
    }
    Some(format!("label {label}({}):", out.join(", ")))
}

/// The kind a required parameter takes, from the first raw call site that
/// carries an argument at its position. The parameter list survived the
/// retention pass, so every site agrees on one kind.
fn param_kind(
    label: &str,
    index: usize,
    spec: &str,
    sites: &[(String, Option<Vec<String>>)],
) -> Option<&'static str> {
    for (target, args) in sites {
        if target != label {
            continue;
        }
        let Some(args) = args else { continue };
        let Some(arg) = args.get(index) else { continue };
        let Some(value) = arg_value(arg, spec) else {
            continue;
        };
        return kind_of(&value);
    }
    None
}

/// The zero default of a kind: `false` for a bool, `0` for a number, the
/// empty string for a string.
fn default_value(kind: &str) -> &'static str {
    match kind {
        "bool" => "false",
        "int" | "float" => "0",
        _ => "\"\"",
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
            translations_only: false,
        }
    }

    #[test]
    fn later_init_declarations_cross_files_but_skipped_bodies_do_not() {
        let files = [
            file(
                "a.rpy",
                "label start:\n    $ total += 1\n    $ hidden = 3\n    if score == LIMIT:\n        return\n",
            ),
            file(
                "b.rpy",
                "init -2:\n    default total = 0\n    define LIMIT = 7\ninit python:\n    default hidden = 0\n",
            ),
        ];
        let result = import_project(&files).unwrap();
        for expected in ["let score = 0", "total = total + 1", "let hidden = 3"] {
            assert!(result.script.contains(expected), "{}", result.script);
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
    fn a_transform_defined_in_one_file_is_referenced_from_another() {
        let files = [
            file(
                "ui.rpy",
                "transform tworight:\n    xpos 0.7\n    xanchor 0.5\n",
            ),
            file(
                "script.rpy",
                "label start:\n    show monika at tworight\n    return\n",
            ),
        ];
        let result = import_project(&files).expect("import succeeds");
        // The transform is hoisted from its own file, and the `show … at`
        // in the other file resolves against the project-wide set of
        // transform names instead of being dropped as an extra detail.
        assert_eq!(
            result.script,
            "transform tworight:\n    xpos 0.7\n    xanchor 0.5\n\
             label start:\n    show monika at tworight\n    return\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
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
                message: "`play` needs music, sound, or ambient".to_string(),
            }]
        );
        assert_eq!(
            errors[0].to_string(),
            "b.rpy:2: `play` needs music, sound, or ambient"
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
    fn catalog_keeps_the_last_value_at_the_first_position() {
        let catalog = ProjectFile {
            translations_only: true,
            ..file(
                "tl/ru/strings.rpy",
                r#"translate ru strings:
    old "A"
    new "one"
    old "B"
    new "two"
    old "A"
    new "three"
"#,
            )
        };
        let result = import_project(&[catalog]).unwrap();
        assert_eq!(
            result.script,
            "table ru:\n    \"A\" = \"three\"\n    \"B\" = \"two\"\n"
        );
    }

    #[test]
    fn malformed_catalog_never_introduces_declarations() {
        let catalog = ProjectFile {
            translations_only: true,
            ..file(
                "tl/ru/bad.rpy",
                r#"translate ru bad header:
    label rogue:
        "hidden"
translate ru python:
    default x = 1
translate ru strings:
    old "A"
    new "ok"
    old "incomplete"
"#,
            )
        };
        let result = import_project(&[catalog]).unwrap();
        assert_eq!(result.script, "table ru:\n    \"A\" = \"ok\"\n");
        assert_eq!(
            result.warnings.iter().map(|w| w.line).collect::<Vec<_>>(),
            [1, 4, 6]
        );
        assert!(
            result
                .warnings
                .iter()
                .all(|w| w.file.as_deref() == Some("tl/ru/bad.rpy"))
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
                "label start:\n    if ghost == DRAW:\n        narrator \"x\"\n        return\n",
            ),
        ];
        let result = import_project(&files).expect("import succeeds");
        // The `define` of file a gives `DRAW` its integer kind project-wide,
        // so the phantom `ghost` compared with it in file b is an integer.
        // (`_return` is a built-in screen variable and never becomes a
        // phantom.)
        assert!(
            result.script.starts_with("let ghost = 0\n"),
            "{}",
            result.script
        );
    }

    #[test]
    fn a_screen_defined_in_one_file_is_called_from_another() {
        let files = [
            file(
                "ui.rpy",
                "screen routes():\n    textbutton \"Go\" action Return(\"garden\")\n",
            ),
            file(
                "story.rpy",
                "label start:\n    call screen routes\n    if _return == \"garden\":\n        narrator \"g\"\n    return\n",
            ),
        ];
        let result = import_project(&files).expect("import succeeds");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        assert_eq!(
            result.script,
            "screen routes():\n    textbutton \"Go\" action Return(\"garden\")\n\
             label start:\n    call screen routes\n    if _return == \"garden\":\n        narrator \"g\"\n    return\n"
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

    #[test]
    fn a_required_parameter_whose_calls_are_all_skipped_takes_a_default() {
        let files = [
            file(
                "a.rpy",
                "label start:\n    if not renpy.ios:\n        call act_op(\"x.mp4\")\n    return\n",
            ),
            file("b.rpy", "label act_op(this_video):\n    return\n"),
        ];
        let result = import_project(&files).expect("import succeeds");
        // act_op's only call is inside an unmappable condition (`renpy.ios`),
        // so the mapping skips it. The required parameter would then have no
        // surviving call site to take its type from, and the label header
        // would not compile — so it takes a default of the kind its call
        // sites imply, a string here.
        assert!(
            result.script.contains("label act_op(this_video=\"\"):"),
            "{}",
            result.script
        );
    }

    #[test]
    fn a_required_parameter_with_a_surviving_call_keeps_its_header() {
        let files = [
            file("a.rpy", "label start:\n    call act_op(\"x.mp4\")\n"),
            file("b.rpy", "label act_op(this_video):\n    return\n"),
        ];
        let result = import_project(&files).expect("import succeeds");
        // The call survives (it is not inside a skipped block), so its
        // argument types the parameter: the header keeps the required
        // parameter and the call carries its argument — no default.
        assert!(
            result.script.contains("label act_op(this_video):"),
            "{}",
            result.script
        );
        assert!(
            !result.script.contains("this_video=\"\""),
            "{}",
            result.script
        );
    }
}
