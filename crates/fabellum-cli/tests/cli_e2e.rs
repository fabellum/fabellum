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

/// Writes a solid-color RGB PNG; e2e fixtures need real image files to prove
/// the game loads actual art instead of placeholders.
fn write_png(path: &Path, width: u32, height: u32, rgb: [u8; 3]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create asset dir");
    }
    let mut file = std::fs::File::create(path).expect("create png");
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("png header");
    let pixel = [rgb[0], rgb[1], rgb[2]];
    let pixels_in_image = usize::try_from(width * height).unwrap_or(0);
    let pixels: Vec<u8> = pixel
        .iter()
        .copied()
        .cycle()
        .take(pixel.len() * pixels_in_image)
        .collect();
    if let Err(err) = writer.write_image_data(&pixels) {
        panic!("png pixels: {err:?}");
    }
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
fn a_graphics_game_loads_real_assets() {
    // Fixed directory on purpose: the macroquad build cache under .fabellum
    // survives across test runs so later runs stay incremental.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-assets");
    std::fs::create_dir_all(dir.join("demo")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    scene street\n    narrator \"Hello, night.\"\n",
    )
    .expect("write story");
    write_png(
        &dir.join("demo/assets/scenes/street.png"),
        64,
        64,
        [30, 34, 66],
    );
    let out = run(&dir, &["build", "demo", "--graphics"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let binary = dir.join("demo/.fabellum/build/target/debug/demo");
    assert!(binary.is_file(), "missing binary {}", binary.display());
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(
        played.contains("loaded assets/scenes/street.png"),
        "the real backdrop was not picked up: {played}"
    );
}

#[test]
fn run_plays_a_graphics_game_from_its_own_directory() {
    // `fabellum run` must start the game inside the game directory so the
    // `assets/` convention resolves; smoke mode announces every loaded asset.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-run");
    std::fs::create_dir_all(dir.join("demo")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    scene street\n    narrator \"Hi.\"\n",
    )
    .expect("write story");
    write_png(
        &dir.join("demo/assets/scenes/street.png"),
        64,
        64,
        [30, 34, 66],
    );
    let out = fabellum()
        .current_dir(&dir)
        .args(["run", "demo", "--graphics"])
        .env("FBL_AUTOCLOSE", "1")
        .output()
        .expect("run fabellum");
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stderr_text(&out);
    assert!(
        played.contains("loaded assets/scenes/street.png"),
        "the game did not run from its own directory: {played}"
    );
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
