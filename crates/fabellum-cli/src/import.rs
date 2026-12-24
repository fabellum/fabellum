// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! `fabellum import` — convert a Ren'Py script file to Fabellum Script.

use std::fs;
use std::path::{Path, PathBuf};

use fabellum_import::{Diagnostic, import};

/// The result of a successful import: where the script landed and what was
/// skipped along the way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// Path of the written `.fbl` file.
    pub output: PathBuf,
    /// Non-fatal warnings, in source order.
    pub warnings: Vec<Diagnostic>,
}

/// Reads `source` (a `.rpy` file), converts it, and writes the `.fbl` script
/// to `output`, or beside the source when `output` is `None`.
///
/// # Errors
///
/// Returns a user-facing message when the source cannot be read, the script
/// has statements the importer cannot represent, or the output cannot be
/// written.
pub fn run(source: &Path, output: Option<&Path>) -> Result<Imported, String> {
    let text = fs::read_to_string(source)
        .map_err(|err| format!("cannot read {}: {err}", source.display()))?;
    let imported = match import(&text) {
        Ok(imported) => imported,
        Err(errors) => return Err(format_errors(&errors)),
    };
    let output = output.map_or_else(|| default_output(source), Path::to_path_buf);
    fs::write(&output, &imported.script)
        .map_err(|err| format!("cannot write {}: {err}", output.display()))?;
    Ok(Imported {
        output,
        warnings: imported.warnings,
    })
}

/// `<stem>.fbl` beside the source, replacing any existing extension.
fn default_output(source: &Path) -> PathBuf {
    source.with_extension("fbl")
}

fn format_errors(errors: &[Diagnostic]) -> String {
    let details: Vec<String> = errors.iter().map(|error| format!("  {error}")).collect();
    format!("cannot convert the script:\n{}", details.join("\n"))
}
