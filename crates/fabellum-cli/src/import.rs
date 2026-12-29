// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! `fabellum import` — convert a Ren'Py script, or a whole Ren'Py project
//! directory, to Fabellum Script.

use std::fs;
use std::path::{Path, PathBuf};

use fabellum_import::{Diagnostic, Import, ProjectFile, import, import_project};

/// The result of a successful import: where the script landed and what was
/// skipped along the way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// Path of the written `.fbl` file.
    pub output: PathBuf,
    /// Non-fatal warnings, in source order.
    pub warnings: Vec<Diagnostic>,
}

/// Reads `source` (a `.rpy` file or a Ren'Py project directory), converts
/// it, and writes the `.fbl` script to `output`, or beside the source when
/// `output` is `None`. A directory merges its scripts into one `.fbl`, so
/// cross-file labels and variables resolve.
///
/// # Errors
///
/// Returns a user-facing message when the source cannot be read, the script
/// has statements the importer cannot represent, or the output cannot be
/// written.
pub fn run(source: &Path, output: Option<&Path>) -> Result<Imported, String> {
    if source.is_dir() {
        return run_project(source, output);
    }
    let text = fs::read_to_string(source)
        .map_err(|err| format!("cannot read {}: {err}", source.display()))?;
    let imported = match import(&text) {
        Ok(imported) => imported,
        Err(errors) => return Err(format_errors(&errors)),
    };
    write_output(imported, output, source)
}

/// Reads every `.rpy` script of the Ren'Py project at `dir`, converts them
/// in path order, and writes one merged `.fbl` script.
fn run_project(dir: &Path, output: Option<&Path>) -> Result<Imported, String> {
    let files = collect_scripts(dir)?;
    if files.iter().all(|file| file.translations_only) {
        return Err(format!(
            "no .rpy scripts found outside tl/ in {}",
            dir.display()
        ));
    }
    let imported = match import_project(&files) {
        Ok(imported) => imported,
        Err(errors) => return Err(format_errors(&errors)),
    };
    write_output(imported, output, dir)
}

/// Writes the imported script to `output`, or `<stem>.fbl` beside `source`
/// when `output` is `None`.
fn write_output(
    imported: Import,
    output: Option<&Path>,
    source: &Path,
) -> Result<Imported, String> {
    let output = output.map_or_else(|| default_output(source), Path::to_path_buf);
    fs::write(&output, &imported.script)
        .map_err(|err| format!("cannot write {}: {err}", output.display()))?;
    Ok(Imported {
        output,
        warnings: imported.warnings,
    })
}

/// Every `.rpy` script under `dir` in path order: `dir/game` when `dir` is
/// a Ren'Py project root, `dir` itself otherwise. Mark translation files
/// relative to this root so parent directory names cannot change their role.
fn collect_scripts(dir: &Path) -> Result<Vec<ProjectFile>, String> {
    let game = dir.join("game");
    let root: &Path = if game.is_dir() { &game } else { dir };
    let mut paths = Vec::new();
    collect_rpy(root, &mut paths)?;
    paths.sort();
    let mut files = Vec::new();
    for path in paths {
        let source = fs::read_to_string(&path)
            .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
        files.push(ProjectFile {
            translations_only: path
                .strip_prefix(root)
                .is_ok_and(|relative| relative.iter().any(|component| component == "tl")),
            name: path.display().to_string(),
            source,
        });
    }
    Ok(files)
}

/// Collects scripts, including translation directories.
fn collect_rpy(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        fs::read_dir(dir).map_err(|err| format!("cannot read {}: {err}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("cannot read {}: {err}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            collect_rpy(&path, out)?;
        } else if path.extension().is_some_and(|ext| ext == "rpy") {
            out.push(path);
        }
    }
    Ok(())
}

/// `<stem>.fbl` beside the source, replacing any existing extension.
fn default_output(source: &Path) -> PathBuf {
    source.with_extension("fbl")
}

fn format_errors(errors: &[Diagnostic]) -> String {
    let details: Vec<String> = errors.iter().map(|error| format!("  {error}")).collect();
    format!("cannot convert the script:\n{}", details.join("\n"))
}
