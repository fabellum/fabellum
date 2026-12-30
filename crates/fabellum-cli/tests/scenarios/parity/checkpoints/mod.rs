// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! A fresh process per phase, one isolated game directory per scenario.
use crate::{stderr_text, stdout_text};
use std::path::{Path, PathBuf};
use std::process::Command;

fn compile_driver(project: &Path) -> PathBuf {
    std::fs::create_dir(project.join("tests")).unwrap();
    std::fs::write(
        project.join("tests/checkpoint.rs"),
        include_str!("driver.rs.txt"),
    )
    .unwrap();
    let result = Command::new("cargo")
        .current_dir(project)
        .args([
            "test",
            "--target-dir",
            "target",
            "--test",
            "checkpoint",
            "--no-run",
            "--message-format=json-render-diagnostics",
        ])
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", stderr_text(&result));
    stdout_text(&result)
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find_map(|msg| {
            if msg["target"]["name"] == "checkpoint" && msg["profile"]["test"] == true {
                msg["executable"].as_str().map(PathBuf::from)
            } else {
                None
            }
        })
        .expect("cargo did not report the checkpoint test binary")
}

fn verify(name: &str, script: &str, definitions: &str, profile: &str) {
    let game = super::build(&format!("checkpoint-{name}"), script, definitions);
    let demo = game.0.path().join("demo");
    let driver = compile_driver(&demo.join(".fabellum/build"));
    for phase in [
        "record",
        "fork",
        "left",
        "right",
        "missing",
        "switch",
        "rewind",
        "loaded-rewind",
        "overwrite",
        "replaced",
        "truncated",
        "left",
    ] {
        if phase == "truncated" {
            // Damage only a slot just written by this game. Never create
            // an absent slot or depend on fields inside the snapshot.
            std::fs::OpenOptions::new()
                .write(true)
                .open(crate::slot_path(game.0.path(), "right"))
                .unwrap()
                .set_len(1)
                .unwrap();
        }
        let result = Command::new(&driver)
            .current_dir(&demo)
            .env("FBL_TEST_CHECKPOINT_PHASE", phase)
            .env("FBL_TEST_CHECKPOINT_PROFILE", profile)
            .args(["--exact", "checkpoint", "--nocapture"])
            .output()
            .unwrap();
        assert!(
            result.status.success() && stdout_text(&result).contains("checkpoint complete"),
            "{name} / {phase}: {}{}",
            stdout_text(&result),
            stderr_text(&result)
        );
    }
}

macro_rules! checkpoint {
    ($(#[$attr:meta])* $name:ident, $script:expr, $defs:expr $(,)?) => {
        checkpoint!($(#[$attr])* $name, $script, $defs, "story");
    };
    ($(#[$attr:meta])* $name:ident, $script:expr, $defs:expr, $profile:literal $(,)?) => {
        $(#[$attr])*
        #[test]
        fn $name() {
            super::verify(stringify!($name), $script, $defs, $profile);
        }
    };
}

mod branches;
mod lifecycle;
mod screens;
mod state;
