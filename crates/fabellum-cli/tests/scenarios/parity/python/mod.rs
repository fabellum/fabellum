// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Import Python-bearing stories through the public project importer.
//! Only game output can satisfy a case. No Python fallback in the harness.
use super::{build_files, stdout_text};

// The CLI supplies source files in filename order, including for tied priorities.
fn play(name: &str, story: &str, definitions: &str, runs: &[(&str, &str)]) {
    let game = build_files(
        name,
        &[("definitions.rpy", definitions), ("script.rpy", story)],
    );
    for &(input, expected) in runs {
        assert_eq!(
            stdout_text(&game.play(input)),
            expected,
            "{name} with input {input:?}"
        );
    }
}

macro_rules! branch {
    ($(#[$attr:meta])* $name:ident, $defs:literal, $steps:literal, $condition:literal $(,)?) => {
        example!($(#[$attr])* $name,
            concat!("label start:\n", $steps, "    if ", $condition,
                ":\n        \"matched\"\n    else:\n        \"wrong\"\n    return\n"),
            $defs, "" => "matched\n");
    };
}

mod collections;
mod functions;
mod initialization;
mod objects;
