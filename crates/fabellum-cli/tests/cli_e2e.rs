// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! End-to-end: the real `fabellum` binary scaffolds, builds, and plays stories.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fabellum() -> Command {
    Command::new(env!("CARGO_BIN_EXE_fabellum"))
}

/// A unique scratch directory for one test, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fbl-e2e-{}-{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create scratch");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(dir: &Path, args: &[&str]) -> Output {
    fabellum()
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run fabellum")
}

fn stderr_text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn stdout_text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn new_creates_a_playable_project() {
    let scratch = Scratch::new("new");
    let out = run(scratch.path(), &["new", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    assert!(stdout_text(&out).contains("demo"), "{}", stdout_text(&out));
    let story = std::fs::read_to_string(scratch.path().join("demo/story.fbl")).expect("story.fbl");
    assert!(story.contains("label start:"), "{story}");
    assert!(scratch.path().join("demo/.gitignore").is_file());
}

#[test]
fn new_refuses_to_overwrite() {
    let scratch = Scratch::new("overwrite");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    let again = run(scratch.path(), &["new", "demo"]);
    assert!(!again.status.success());
    assert!(
        stderr_text(&again).contains("already exists"),
        "{}",
        stderr_text(&again)
    );
}

#[test]
fn build_compiles_the_story() {
    let scratch = Scratch::new("build");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    let out = run(scratch.path(), &["build", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let binary = scratch
        .path()
        .join("demo/.fabellum/build/target/debug/demo");
    assert!(binary.is_file(), "missing binary {}", binary.display());
}

#[test]
fn run_plays_the_story_to_the_end() {
    let scratch = Scratch::new("run");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(played.contains("Welcome to Fabellum."), "{played}");
    assert!(played.contains("This is your first story."), "{played}");
}

#[test]
fn build_without_a_story_fails_cleanly() {
    let scratch = Scratch::new("nostory");
    std::fs::create_dir(scratch.path().join("empty")).expect("create empty dir");
    let out = run(scratch.path(), &["build", "empty"]);
    assert!(!out.status.success());
    assert!(
        stderr_text(&out).contains("story.fbl"),
        "{}",
        stderr_text(&out)
    );
}

#[test]
fn a_broken_story_reports_the_compiler_error() {
    let scratch = Scratch::new("broken");
    std::fs::create_dir(scratch.path().join("bad")).expect("create dir");
    std::fs::write(
        scratch.path().join("bad/story.fbl"),
        "label start:\n    jump nowhere\n",
    )
    .expect("write story");
    let out = run(scratch.path(), &["build", "bad"]);
    assert!(!out.status.success());
    assert_ne!(stderr_text(&out), "");
}

#[test]
fn unknown_command_exits_with_usage() {
    let scratch = Scratch::new("usage");
    let out = run(scratch.path(), &["frobnicate"]);
    assert_eq!(out.status.code(), Some(2));
    let err = stderr_text(&out);
    assert!(err.contains("unknown command"), "{err}");
    assert!(err.contains("Usage:"), "{err}");
}

#[test]
fn version_and_help_succeed() {
    let scratch = Scratch::new("meta");
    let version = run(scratch.path(), &["--version"]);
    assert!(version.status.success());
    assert!(
        stdout_text(&version).contains("fabellum v"),
        "{}",
        stdout_text(&version)
    );
    let help = run(scratch.path(), &["help"]);
    assert!(help.status.success());
    assert!(
        stdout_text(&help).contains("Usage:"),
        "{}",
        stdout_text(&help)
    );
}

#[test]
fn graphics_build_produces_a_playable_game() {
    // Fixed directory on purpose: no pid suffix and no cleanup, so the
    // macroquad build cache under .fabellum survives across test runs and
    // later runs stay incremental.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics");
    std::fs::create_dir_all(dir.join("demo")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    scene street\n    narrator \"Hello, night.\"\n",
    )
    .expect("write story");
    let out = run(&dir, &["build", "demo", "--graphics"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let binary = dir.join("demo/.fabellum/build/target/debug/demo");
    assert!(binary.is_file(), "missing binary {}", binary.display());
    let play = Command::new(&binary)
        .env("FBL_AUTOCLOSE", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
}

#[test]
fn the_fbl_alias_behaves_like_fabellum() {
    let scratch = Scratch::new("alias");
    let out = Command::new(env!("CARGO_BIN_EXE_fbl"))
        .current_dir(scratch.path())
        .args(["new", "demo"])
        .output()
        .expect("run fbl");
    assert!(out.status.success(), "{}", stderr_text(&out));
    assert!(scratch.path().join("demo/story.fbl").is_file());
}
