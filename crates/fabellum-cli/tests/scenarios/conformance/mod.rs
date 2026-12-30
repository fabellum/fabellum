// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

#[test]
fn rejects_divergent_transcripts() {
    assert!(check("ok\n", "ok\n", "ok\n").is_ok());
    assert!(check("ok\n", "wrong\n", "ok\n").is_err());
    assert!(check("ok\n", "ok\n", "wrong\n").is_err());
    assert!(check("ok\n", "wrong\n", "wrong\n").is_err());
}

use super::{parity::build_files, stdout_text};
use crate::Scratch;

mod sdk;

fn check(expected: &str, reference: &str, actual: &str) -> Result<(), String> {
    if reference != expected {
        return Err(format!(
            "SDK differs from fixture: {reference:?} vs {expected:?}"
        ));
    }
    if actual != reference {
        return Err(format!(
            "Fabellum differs from SDK: {actual:?} vs {reference:?}"
        ));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Target {
    Both,
    Reference,
    Candidate,
}

pub(super) fn target() -> Target {
    match std::env::var("FBL_COMPARE").as_deref() {
        Err(std::env::VarError::NotPresent) | Ok("both") => Target::Both,
        Ok("sdk") => Target::Reference,
        Ok("fabellum") => Target::Candidate,
        _ => panic!("FBL_COMPARE must be both, sdk or fabellum"),
    }
}

fn compare(name: &str, story: &str, definitions: &str, runs: &[(&str, &str)]) {
    let mode = target();
    let files = [("definitions.rpy", definitions), ("script.rpy", story)];
    let name = format!("compare-{name}");
    let mut game = None;
    for &(input, expected) in runs {
        let work = Scratch::new(&name);
        let reference =
            (mode != Target::Candidate).then(|| sdk::record(work.path(), &files, input, false));
        if let Some(output) = &reference {
            assert_eq!(
                output, expected,
                "reference SDK vs fixture for input {input:?}"
            );
        }
        if mode != Target::Reference {
            let built = game.get_or_insert_with(|| build_files(&name, &files));
            let actual = stdout_text(&built.play(input));
            if let Some(output) = &reference {
                check(expected, output, &actual).unwrap_or_else(|e| panic!("{input:?}: {e}"));
            } else {
                assert_eq!(actual, expected, "Fabellum vs fixture for input {input:?}");
            }
        }
    }
}

// Reuse the exact Python fixtures, including currently unsupported cases.
// This suite has its own opt-in gate because the SDK runs external processes.
macro_rules! example {
    ($(#[$attr:meta])* $name:ident, $story:expr, $defs:expr, $($input:expr => $expected:expr),+ $(,)?) => {
        #[test]
        #[ignore = "differential Ren'Py SDK suite"]
        fn $name() {
            super::compare(stringify!($name),$story,$defs,&[$(($input,$expected)),+]);
        }
    };
}
include!("../parity/python/branch.rs");
mod api;
mod collections {
    include!("../parity/python/collections.rs");
}
mod control;
mod functions {
    include!("../parity/python/functions.rs");
}
mod initialization {
    include!("../parity/python/initialization.rs");
}
mod objects {
    include!("../parity/python/objects.rs");
}
mod lifecycle;
mod pixels;
mod services;
mod signatures;

mod actions;
mod contexts;
mod images;
mod language;
mod restart;
mod storage;
mod widgets;
