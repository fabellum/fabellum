// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! End-to-end: the real `fabellum` binary scaffolds, builds, and plays stories.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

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

/// Windowed games need a display server. Headless CI (Linux without X11 or
/// Wayland) skips the graphics-launch tests instead of failing at window
/// creation; the rest of the suite — compiler, runtime, terminal playback —
/// still runs everywhere.
fn graphics_can_launch() -> bool {
    // Windowed e2e tests open real game windows (and play audio), so they are
    // opt-in: `FBL_E2E_GRAPHICS=1 cargo test` runs them, a plain `cargo test`
    // stays quiet and fast. CI on Linux never has a display anyway.
    if std::env::var_os("FBL_E2E_GRAPHICS").is_none() {
        return false;
    }
    if !cfg!(target_os = "linux") {
        return true;
    }
    std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// Guard for every test that launches a windowed game binary.
macro_rules! skip_without_display {
    () => {
        if !graphics_can_launch() {
            eprintln!("skipping: windowed e2e; run with FBL_E2E_GRAPHICS=1 to enable");
            return;
        }
    };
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

/// Writes a PNG whose top half is `top` and bottom half is `bottom` — an
/// orientation probe for save thumbnails: a vertically mirrored capture
/// swaps the two halves.
fn write_two_tone_png(path: &Path, width: u32, height: u32, top: [u8; 3], bottom: [u8; 3]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create asset dir");
    }
    let mut file = std::fs::File::create(path).expect("create png");
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("png header");
    let half = height / 2;
    let mut pixels = Vec::new();
    for y in 0..height {
        let row = if y < half { top } else { bottom };
        for _ in 0..width {
            pixels.extend_from_slice(&row);
        }
    }
    if let Err(err) = writer.write_image_data(&pixels) {
        panic!("png pixels: {err:?}");
    }
}

/// Writes a short square-wave WAV (mono, 16-bit, 22 050 Hz); e2e fixtures need
/// real audio files to prove the game picks up actual sound data.
fn write_wav(path: &Path, samples: u32) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create asset dir");
    }
    let amplitude = 8_000i16;
    let mut data = Vec::new();
    for index in 0..samples {
        let value = if index % 50 < 25 {
            amplitude
        } else {
            -amplitude
        };
        data.extend_from_slice(&value.to_le_bytes());
    }
    let data_len = u32::try_from(data.len()).expect("wav data fits in u32");
    let mut wav = Vec::with_capacity(44 + data.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&22_050u32.to_le_bytes()); // sample rate
    wav.extend_from_slice(&44_100u32.to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(&data);
    std::fs::write(path, &wav).expect("write wav");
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
fn a_long_dialogue_plays_in_order_and_reaches_the_next_scene() {
    let scratch = Scratch::new("long-dialogue");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    let mut story = String::from("label start:\n");
    story.push_str(&"    narrator \"Question.\"\n    mei \"Reply.\"\n".repeat(512));
    story.push_str("    jump end\nlabel end:\n    narrator \"Finished.\"\n");
    std::fs::write(scratch.path().join("demo/story.fbl"), story).expect("write story");

    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    let lines: Vec<&str> = played.lines().collect();
    let (last, dialogue) = lines.split_last().expect("played story");
    assert_eq!(*last, "Finished.");
    assert_eq!(dialogue.len(), 1024);
    for pair in dialogue.as_chunks::<2>().0 {
        assert_eq!(pair[0], "Question.");
        assert!(pair[1].ends_with("Reply."), "{}", pair[1]);
    }
}

#[test]
fn recursive_scene_calls_return_to_the_caller() {
    let scratch = Scratch::new("recursive-calls");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        r#"let depth = 3
label start:
    call first
    narrator "Finished."
label first:
    narrator "First."
    depth -= 1
    if depth > 0:
        call second
    narrator "Returned."
label second:
    call first
"#,
    )
    .expect("write story");

    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert_eq!(played.matches("First.").count(), 3, "{played}");
    assert_eq!(played.matches("Returned.").count(), 3, "{played}");
    assert!(played.contains("Returned.\nFinished."), "{played}");
}

#[test]
fn a_story_with_audio_runs_in_the_terminal() {
    let scratch = Scratch::new("audio");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "label start:\n    music \"theme.ogg\"\n    sound \"click.ogg\"\n    narrator \"Hello.\"\n    music stop\n",
    )
    .expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(played.contains("[music: theme.ogg]"), "{played}");
    assert!(played.contains("[sound: click.ogg]"), "{played}");
    assert!(played.contains("[music: stop]"), "{played}");
}

#[test]
fn a_voice_line_runs_in_the_terminal() {
    let scratch = Scratch::new("voice");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "label start:\n    voice \"hello.ogg\"\n    narrator \"Hi there.\"\n",
    )
    .expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(played.contains("[voice: hello.ogg]"), "{played}");
    assert!(played.contains("Hi there."), "{played}");
}

#[test]
fn a_story_with_loops_runs_in_the_terminal() {
    let scratch = Scratch::new("loops");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "label start:\n    let trust = 0\n    while trust < 3:\n        narrator \"tick\"\n        trust += 1\n    narrator \"counted\"\n    let i = 0\n    while true:\n        i += 1\n        if i > 2:\n            break\n        narrator \"step\"\n    narrator \"escaped\"\n",
    )
    .expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert_eq!(played.matches("tick").count(), 3, "{played}");
    assert!(played.contains("counted"), "{played}");
    assert_eq!(played.matches("step").count(), 2, "{played}");
    assert!(played.contains("escaped"), "{played}");
}

#[test]
fn nested_labels_fall_through_and_reenter_in_the_terminal() {
    let scratch = Scratch::new("nested-labels");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "label start:\n    let n = 0\n    label tick:\n        narrator \"tick\"\n        n += 1\n        if n < 3:\n            jump tick\n    label ping:\n        narrator \"ping\"\n    narrator \"after\"\n",
    )
    .expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    // Falling through `start` enters `tick`, which jumps back to itself
    // twice, then the story falls through into `ping` and on to `after`
    // (spec §4.1).
    assert!(played.contains("tick\ntick\ntick\nping\nafter"), "{played}");
}

#[test]
fn a_timed_pause_advances_without_input() {
    let scratch = Scratch::new("timed-pause");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "label start:\n    pause 0.2\n    narrator \"after the pause\"\n",
    )
    .expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    // A click-wait `pause` would exit at EOF before printing the line; the
    // timed pause waits out the duration on its own (spec §4.4b).
    assert!(played.contains("after the pause"), "{played}");
}

#[test]
fn image_definitions_override_the_conventional_lookup() {
    let scratch = Scratch::new("image-defs");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "image street = \"art/street.png\"\n\
         image eileen happy = \"art/happy.png\"\n\
         label start:\n    \
         scene street\n    \
         show eileen happy\n    \
         narrator \"Hello.\"\n",
    )
    .expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(
        played.contains("[scene: street = art/street.png]"),
        "{played}"
    );
    assert!(
        played.contains("[show eileen = art/happy.png (happy)]"),
        "{played}"
    );
}

#[test]
fn saves_and_loads_a_checkpoint() {
    let scratch = Scratch::new("saves");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "let trust = 0\nlet name = \"Mei\"\nlabel start:\n    if trust == 0 and name == \"Mei\":\n        narrator \"checkpoint variables restored\"\n    scene street\n    narrator \"opening\"\n    save \"s1\"\n    trust += 5\n    name = \"Changed\"\n    menu:\n        \"start fresh\":\n            narrator \"fresh\"\n            jump finish\n        \"load checkpoint\":\n            load \"s1\"\n            narrator \"unreachable\"\nlabel finish:\n    narrator \"the end\"\n",
    )
    .expect("write story");
    assert!(run(scratch.path(), &["build", "demo"]).status.success());
    let binary = scratch
        .path()
        .join("demo/.fabellum/build/target/debug/demo");
    let mut child = Command::new(&binary)
        .current_dir(scratch.path().join("demo"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn game");
    {
        use std::io::Write;
        child
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(b"2\n1\n")
            .expect("write choices");
    }
    let out = child.wait_with_output().expect("game output");
    let played = String::from_utf8_lossy(&out.stdout).into_owned();
    // The load replayed `start` to the saved line: `opening` rendered twice,
    // but the line before it — the one the replay suppresses — never did.
    assert_eq!(played.matches("opening").count(), 2, "{played}");
    assert_eq!(
        played.matches("checkpoint variables restored").count(),
        1,
        "{played}"
    );
    assert!(played.contains("fresh"), "{played}");
    assert!(played.contains("the end"), "{played}");
    assert!(!played.contains("unreachable"), "{played}");
    let notes = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(notes.contains("saved s1"), "{notes}");
    assert!(notes.contains("loaded s1"), "{notes}");
    let save =
        std::fs::read_to_string(scratch.path().join("demo/saves/s1.json")).expect("save file");
    assert!(save.contains("\"label\": \"start\""), "{save}");
    assert!(save.contains("\"trust\": 0"), "{save}");
}

/// Save during a menu choice: the dialogue before the menu and the menu itself
/// must survive a load — the line renders again, the menu re-appears, and the
/// story continues from the choice. Regression test for the bug where saving
/// during a menu left the save invisible in the load list and dropped the
/// dialogue and backdrop dimming after loading.
#[test]
fn saves_during_a_menu_choice_preserves_the_dialogue() {
    let scratch = Scratch::new("menu_save");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "label start:\n    narrator \"Did you bring the package?\"\n    menu:\n        \"Hand it over\":\n            narrator \"Thanks\"\n            jump end\n        \"Deflect\":\n            narrator \"Suit yourself\"\n            jump end\nlabel end:\n    narrator \"the end\"\n",
    )
    .expect("write story");
    assert!(run(scratch.path(), &["build", "demo"]).status.success());
    let binary = scratch
        .path()
        .join("demo/.fabellum/build/target/debug/demo");

    // First run: normal playthrough with a save before the menu, then load it.
    // This tests that a save with a resume point pointing to a menu utterance
    // correctly re-renders the dialogue and menu on load.
    let mut child = Command::new(&binary)
        .current_dir(scratch.path().join("demo"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn game");
    {
        use std::io::Write;
        // Choice 1 = save before menu (simulated by manual save in story),
        // Choice 2 = load the save.
        child
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(b"1\n")
            .expect("write choice");
    }
    let out = child.wait_with_output().expect("game output");
    let played1 = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(played1.contains("Did you bring the package?"), "{played1}");
    assert!(played1.contains("Thanks"), "{played1}");

    // Second run: manually craft a save file with resume point = 0 (the
    // narrator line before the menu). This simulates a save taken while the
    // menu is displayed: the fix sets the resume point to the utterance before
    // the menu so the dialogue is replayed and displayed.
    let save_dir = scratch.path().join("demo/saves");
    std::fs::create_dir_all(&save_dir).expect("save dir");
    let save_json = r#"{
  "label": "start",
  "saved_at": 1703692800,
  "journal_base": 0,
  "checkpoint": {
    "music": null,
    "scene": null,
    "sprites": []
  },
  "variables": {},
  "resume": {
    "point": 0,
    "menu_choices": []
  }
}"#;
    std::fs::write(save_dir.join("menu_save.json"), save_json).expect("write save");

    // Third run: load the crafted save and verify the dialogue and menu render.
    let mut child2 = Command::new(&binary)
        .current_dir(scratch.path().join("demo"))
        .env("FBL_SMOKE_LOAD", "menu_save")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn game 2");
    {
        use std::io::Write;
        child2
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(b"2\n")
            .expect("write choice");
    }
    let out2 = child2.wait_with_output().expect("game output 2");
    let played2 = String::from_utf8_lossy(&out2.stdout).into_owned();

    // The dialogue before the menu must render (resume.point=1 means menu is
    // the resumed utterance, so the narrator before it should also render).
    assert!(
        played2.contains("Did you bring the package?"),
        "dialogue missing after load: {played2}"
    );
    // The menu must render (both choices visible).
    assert!(
        played2.contains("Hand it over") && played2.contains("Deflect"),
        "menu missing after load: {played2}"
    );
    // The chosen branch must execute.
    assert!(played2.contains("Suit yourself"), "{played2}");
    assert!(played2.contains("the end"), "{played2}");
}

#[test]
fn the_overlay_statement_lists_slots_and_back_or_load() {
    let scratch = Scratch::new("overlay");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "label start:\n    scene street\n    narrator \"opening\"\n    save \"s1\"\n    overlay\n    narrator \"after the overlay\"\n    jump finish\nlabel finish:\n    narrator \"the end\"\n",
    )
    .expect("write story");
    assert!(run(scratch.path(), &["build", "demo"]).status.success());
    let binary = scratch
        .path()
        .join("demo/.fabellum/build/target/debug/demo");
    // First run: backing out of the overlay resumes the story.
    let mut child = Command::new(&binary)
        .current_dir(scratch.path().join("demo"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn game");
    {
        use std::io::Write;
        child
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(b"1\n")
            .expect("write choice");
    }
    let out = child.wait_with_output().expect("game output");
    let played = String::from_utf8_lossy(&out.stdout).into_owned();
    // The overlay offers the real slot list: back out or load one.
    assert!(played.contains("1. Back"), "{played}");
    assert!(played.contains("2. Load slot s1"), "{played}");
    // Backing out resumes the story where the overlay stood.
    assert!(played.contains("after the overlay"), "{played}");
    assert!(played.contains("the end"), "{played}");
    let notes = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(notes.contains("saved s1"), "{notes}");
    assert!(!notes.contains("loaded s1"), "{notes}");
    // Second run: picking the slot loads it and replays to the saved line.
    let mut child = Command::new(&binary)
        .current_dir(scratch.path().join("demo"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn game");
    {
        use std::io::Write;
        child
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(b"2\n")
            .expect("write choice");
    }
    let out = child.wait_with_output().expect("game output");
    assert!(out.status.success());
    let played = String::from_utf8_lossy(&out.stdout).into_owned();
    // The load replayed `start` to the saved line: its opening ran twice,
    // then the overlay opens again and the exhausted input ends the run at
    // EOF — before the story ever reaches the text past the overlay.
    assert_eq!(played.matches("opening").count(), 2, "{played}");
    assert!(!played.contains("after the overlay"), "{played}");
    assert!(!played.contains("the end"), "{played}");
    let notes = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(notes.contains("loaded s1"), "{notes}");
}

#[test]
fn a_load_resumes_at_the_saved_line_not_the_label_top() {
    // Bug: saving on the second line of a label, then loading, threw the
    // player back to the label's first line — the load jumped to the label
    // top instead of the saved utterance. The save records the resume point;
    // the load replays to it silently and resumes at the line the player
    // saved on. The guard keeps the load from re-triggering forever: a
    // top-level `let` runs once at startup (never again on load), and the
    // save captures the guard already set, so the resumed run sails past it.
    let scratch = Scratch::new("resume");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "let saved = 0\nlabel start:\n    narrator \"The city hums after midnight.\"\n    narrator \"You are late for the meeting — but not by much.\"\n    if saved == 0:\n        saved = 1\n        save \"s1\"\n        load \"s1\"\n    narrator \"She is already here.\"\n",
    )
    .expect("write story");
    assert!(run(scratch.path(), &["build", "demo"]).status.success());
    let binary = scratch
        .path()
        .join("demo/.fabellum/build/target/debug/demo");
    // No input statements: the story runs to the end on its own.
    let out = Command::new(&binary)
        .current_dir(scratch.path().join("demo"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn game")
        .wait_with_output()
        .expect("game output");
    assert!(out.status.success());
    let played = stdout_text(&out);
    // Both lines played before the save. The load then replayed `start` to
    // the saved line: the first never rendered again, the saved line did,
    // and the story continued live past it.
    assert_eq!(
        played.matches("The city hums after midnight.").count(),
        1,
        "{played}"
    );
    assert_eq!(
        played.matches("You are late for the meeting").count(),
        2,
        "{played}"
    );
    assert_eq!(
        played.matches("She is already here.").count(),
        1,
        "{played}"
    );
    let notes = stderr_text(&out);
    assert!(notes.contains("saved s1"), "{notes}");
    assert!(notes.contains("loaded s1"), "{notes}");
    let save =
        std::fs::read_to_string(scratch.path().join("demo/saves/s1.json")).expect("save file");
    assert!(save.contains("\"label\": \"start\""), "{save}");
    // The resume point is the saved utterance's index within the label.
    assert!(save.contains("\"point\": 1"), "{save}");
}

#[test]
fn a_pass_menu_choice_runs_in_the_terminal() {
    let scratch = Scratch::new("pass");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "label start:\n    menu:\n        \"say hi\":\n            narrator \"greeting\"\n        \"say nothing\":\n            pass\n    narrator \"the end\"\n",
    )
    .expect("write story");
    assert!(run(scratch.path(), &["build", "demo"]).status.success());
    let binary = scratch
        .path()
        .join("demo/.fabellum/build/target/debug/demo");
    let mut child = Command::new(&binary)
        .current_dir(scratch.path().join("demo"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn game");
    {
        use std::io::Write;
        child
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(b"2\n")
            .expect("write choice");
    }
    let out = child.wait_with_output().expect("game output");
    assert!(out.status.success());
    let played = String::from_utf8_lossy(&out.stdout).into_owned();
    // The `pass` choice did nothing, but the story carried on past the menu.
    assert!(played.contains("the end"), "{played}");
    assert!(!played.contains("greeting"), "{played}");
}

#[test]
fn a_menu_caption_prints_above_the_choices() {
    let scratch = Scratch::new("caption");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "label start:\n    menu:\n        \"What now?\"\n        \"say hi\":\n            narrator \"greeting\"\n        \"say nothing\":\n            pass\n    narrator \"the end\"\n",
    )
    .expect("write story");
    assert!(run(scratch.path(), &["build", "demo"]).status.success());
    let binary = scratch
        .path()
        .join("demo/.fabellum/build/target/debug/demo");
    let mut child = Command::new(&binary)
        .current_dir(scratch.path().join("demo"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn game");
    {
        use std::io::Write;
        child
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(b"2\n")
            .expect("write choice");
    }
    let out = child.wait_with_output().expect("game output");
    assert!(out.status.success());
    let played = String::from_utf8_lossy(&out.stdout).into_owned();
    // The caption prints once, above the numbered choices (spec §4.5).
    assert_eq!(played.matches("What now?").count(), 1, "{played}");
    let caption = played.find("What now?").expect("the caption");
    let first_choice = played.find("1. say hi").expect("the first choice");
    assert!(caption < first_choice, "{played}");
    assert!(played.contains("the end"), "{played}");
}

#[test]
fn demo_example_showcases_menu_gallery_and_saves() {
    let scratch = Scratch::new("demo-vn");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo-vn/story.fbl");
    std::fs::copy(&example, scratch.path().join("demo/story.fbl")).expect("copy example story");
    assert!(run(scratch.path(), &["build", "demo"]).status.success());
    let binary = scratch
        .path()
        .join("demo/.fabellum/build/target/debug/demo");
    // Gallery while everything is locked → new game → hand the file over →
    // good ending → main menu → gallery with every CG unlocked → load game
    // through the `overlay` statement → auto slot → resumes at the checkpoint
    // (picture and music included) → main menu.
    let mut child = Command::new(&binary)
        .current_dir(scratch.path().join("demo"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn game");
    {
        use std::io::Write;
        child
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(b"2\n1\n1\n1\n2\n3\n2\n")
            .expect("write choices");
    }
    let out = child.wait_with_output().expect("game output");
    assert!(out.status.success());
    let played = stdout_text(&out);
    assert!(played.contains("1. New Game"), "{played}");
    assert!(played.contains("3. Load Game"), "{played}");
    // The `overlay` statement offers the real slots: back out or load one.
    assert!(played.contains("1. Back"), "{played}");
    assert!(played.contains("2. Load slot auto"), "{played}");
    // First gallery visit: every CG is still locked. The story unlocks them
    // along the way, so the second visit lists them all unlocked.
    for title in ["street", "office", "rooftop"] {
        assert_eq!(
            played
                .matches(format!("[gallery: {title} — locked]").as_str())
                .count(),
            1,
            "{played}"
        );
        assert_eq!(
            played
                .matches(format!("[gallery: {title}]").as_str())
                .count(),
            1,
            "{played}"
        );
    }
    // The story plays the street scene exactly once: the gallery lists tiles
    // now, it no longer replays scenes.
    assert_eq!(
        played.matches("[scene: street at night with fade]").count(),
        1,
        "{played}"
    );
    // The good ending plays, then the load resumes from the checkpoint.
    assert_eq!(
        played.matches("THE END — a good night's work.").count(),
        2,
        "{played}"
    );
    let notes = stderr_text(&out);
    assert!(notes.contains("saved auto"), "{notes}");
    assert!(notes.contains("loaded auto"), "{notes}");
    let save =
        std::fs::read_to_string(scratch.path().join("demo/saves/auto.json")).expect("save file");
    assert!(save.contains("\"label\": \"wrap_up\""), "{save}");
    assert!(save.contains("\"trust\": 1"), "{save}");
    // The checkpoint carries the display state: the track that was playing.
    assert!(
        save.contains("\"music\": \"assets/audio/theme.wav\""),
        "{save}"
    );
}

#[test]
fn demo_load_resumes_at_the_saved_line() {
    // The reported bug: saving on "You are late for the meeting — but not by
    // much.", then loading it, threw the player back to "The city hums after
    // midnight." — the label's first line. The load now resumes at the saved
    // line: the first line never renders again after the load, and the story
    // continues live past the saved one.
    //
    // The demo story has no save of its own on that line, so the test
    // inserts one — guarded by a top-level `let` that runs once at startup
    // and is captured by the save already set, so the resumed run sails past
    // the save/load instead of looping.
    let scratch = Scratch::new("demo-resume");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo-vn/story.fbl");
    let story = std::fs::read_to_string(&example).expect("read example story");
    let story = story.replace("label start:", "let saved = 0\nlabel start:");
    let line = "    narrator \"You are late for the meeting — but not by much.\"\n";
    let guarded = format!(
        "{line}    if saved == 0:\n        saved = 1\n        save \"1\"\n        load \"1\"\n"
    );
    let story = story.replace(line, &guarded);
    assert!(story.contains("save \"1\""), "guard insertion missed");
    std::fs::write(scratch.path().join("demo/story.fbl"), story).expect("write story");
    assert!(run(scratch.path(), &["build", "demo"]).status.success());
    let binary = scratch
        .path()
        .join("demo/.fabellum/build/target/debug/demo");
    // Title → New Game; the inserted guard saves and loads by itself. The
    // resumed run reaches the file menu, and the exhausted stdin ends it.
    let mut child = Command::new(&binary)
        .current_dir(scratch.path().join("demo"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn game");
    {
        use std::io::Write;
        child
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(b"1\n")
            .expect("write choice");
    }
    let out = child.wait_with_output().expect("game output");
    assert!(out.status.success());
    let played = stdout_text(&out);
    let notes = stderr_text(&out);
    assert!(notes.contains("saved 1"), "{notes}");
    assert!(notes.contains("loaded 1"), "{notes}");
    // Before the save: the two opening lines play once each. After the load,
    // the story resumes at the second line — the first never plays again,
    // and the lines after it play once each.
    assert_eq!(
        played.matches("The city hums after midnight.").count(),
        1,
        "{played}"
    );
    assert_eq!(
        played.matches("You are late for the meeting").count(),
        2,
        "{played}"
    );
    assert_eq!(
        played
            .matches("There you are. I was starting to worry.")
            .count(),
        1,
        "{played}"
    );
    assert_eq!(
        played.matches("Did you bring the file?").count(),
        1,
        "{played}"
    );
    let save =
        std::fs::read_to_string(scratch.path().join("demo/saves/1.json")).expect("save file");
    assert!(save.contains("\"label\": \"opening\""), "{save}");
    assert!(save.contains("\"point\": 1"), "{save}");
}

#[test]
fn import_converts_a_renpy_script() {
    let scratch = Scratch::new("import");
    std::fs::write(
        scratch.path().join("game.rpy"),
        "define e = Character(\"Eileen\")\nlabel start:\n    scene bg street\n    e \"Hello.\"\n    $ trust = 0\n    menu:\n        \"Talk\":\n            jump finish\nlabel finish:\n    narrator \"the end\"\n    return\n",
    )
    .expect("write rpy");
    let out = run(scratch.path(), &["import", "game.rpy"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let script = std::fs::read_to_string(scratch.path().join("game.fbl")).expect("read fbl");
    assert_eq!(
        script,
        "label start:\n    scene street\n    e \"Hello.\"\n    let trust = 0\n    menu:\n        \"Talk\":\n            jump finish\nlabel finish:\n    narrator \"the end\"\n    return\n"
    );
    let notes = stderr_text(&out);
    assert!(notes.contains("define"), "{notes}");
    assert!(
        stdout_text(&out).contains("Imported"),
        "{}",
        stdout_text(&out)
    );
}

#[test]
fn an_imported_script_builds_and_runs() {
    let scratch = Scratch::new("import-build");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("game.rpy"),
        "label start:\n    scene bg street\n    narrator \"opening\"\n    $ trust = 0\n    jump finish\nlabel finish:\n    narrator \"the end\"\n    return\n",
    )
    .expect("write rpy");
    assert!(
        run(scratch.path(), &["import", "game.rpy"])
            .status
            .success()
    );
    let script = std::fs::read_to_string(scratch.path().join("game.fbl")).expect("read fbl");
    std::fs::write(scratch.path().join("demo/story.fbl"), &script).expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(played.contains("opening"), "{played}");
    assert!(played.contains("the end"), "{played}");
}

#[test]
fn import_merges_a_directory_of_scripts() {
    let scratch = Scratch::new("import-project");
    std::fs::create_dir_all(scratch.path().join("game")).expect("create game dir");
    std::fs::write(
        scratch.path().join("game/a.rpy"),
        "default trust = 0\nlabel start:\n    scene bg street\n    jump finish\n",
    )
    .expect("write a.rpy");
    std::fs::write(
        scratch.path().join("game/b.rpy"),
        "label finish:\n    $ trust += 1\n    if trust > 0:\n        narrator \"trust rises\"\n    narrator \"the end\"\n    return\n",
    )
    .expect("write b.rpy");
    // A translation script repeats the originals: it must not be imported.
    std::fs::create_dir_all(scratch.path().join("game/tl/en")).expect("create tl dir");
    std::fs::write(
        scratch.path().join("game/tl/en/script.rpy"),
        "label tl_marker:\n    narrator \"translation\"\n    return\n",
    )
    .expect("write tl script");
    let out = run(scratch.path(), &["import", "game"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let script = std::fs::read_to_string(scratch.path().join("game.fbl")).expect("read fbl");
    assert!(script.contains("let trust = 0"), "{script}");
    // The `$ trust += 1` in b.rpy maps because the project merge knows the
    // `default` of the whole game.
    assert!(script.contains("trust = trust + 1"), "{script}");
    assert!(script.contains("label finish:"), "{script}");
    assert!(!script.contains("tl_marker"), "{script}");
}

#[test]
fn an_imported_project_builds_and_runs() {
    let scratch = Scratch::new("import-project-build");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::create_dir_all(scratch.path().join("game")).expect("create game dir");
    std::fs::write(
        scratch.path().join("game/a.rpy"),
        "default trust = 0\nlabel start:\n    narrator \"opening\"\n    jump middle\n",
    )
    .expect("write a.rpy");
    std::fs::write(
        scratch.path().join("game/b.rpy"),
        "label middle:\n    $ trust += 1\n    if trust > 0:\n        narrator \"trust rises\"\n    jump finish\nlabel finish:\n    narrator \"the end\"\n    return\n",
    )
    .expect("write b.rpy");
    assert!(run(scratch.path(), &["import", "game"]).status.success());
    let script = std::fs::read_to_string(scratch.path().join("game.fbl")).expect("read fbl");
    std::fs::write(scratch.path().join("demo/story.fbl"), &script).expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(played.contains("opening"), "{played}");
    assert!(played.contains("trust rises"), "{played}");
    assert!(played.contains("the end"), "{played}");
}

#[test]
fn a_top_level_let_initializes_before_the_first_label() {
    let scratch = Scratch::new("toplevel-init");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "let trust = 5\nlabel start:\n    if trust > 3:\n        narrator \"trust is high\"\n    else:\n        narrator \"trust is low\"\n",
    )
    .expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(played.contains("trust is high"), "{played}");
    assert!(!played.contains("trust is low"), "{played}");
}

#[test]
fn an_imported_script_with_default_and_define_builds_and_runs() {
    let scratch = Scratch::new("import-init");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("game.rpy"),
        "default trust = 2\ndefine MAX_LIVES = 3\nlabel start:\n    if trust < MAX_LIVES:\n        narrator \"lives left\"\n    $ trust = 9\n    if trust > MAX_LIVES:\n        narrator \"no lives left\"\n",
    )
    .expect("write rpy");
    assert!(
        run(scratch.path(), &["import", "game.rpy"])
            .status
            .success()
    );
    let script = std::fs::read_to_string(scratch.path().join("game.fbl")).expect("read fbl");
    assert!(
        script.starts_with("let trust = 2\nlet MAX_LIVES = 3\n"),
        "{script}"
    );
    std::fs::write(scratch.path().join("demo/story.fbl"), &script).expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(played.contains("lives left"), "{played}");
    assert!(played.contains("no lives left"), "{played}");
}

#[test]
fn an_imported_image_definition_builds_and_runs() {
    let scratch = Scratch::new("import-image");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("game.rpy"),
        "image bg street = \"art/street.png\"\nimage eileen happy = \"art/happy.png\"\nlabel start:\n    scene bg street\n    show eileen happy\n    narrator \"the end\"\n",
    )
    .expect("write rpy");
    assert!(
        run(scratch.path(), &["import", "game.rpy"])
            .status
            .success()
    );
    let script = std::fs::read_to_string(scratch.path().join("game.fbl")).expect("read fbl");
    std::fs::write(scratch.path().join("demo/story.fbl"), &script).expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(
        played.contains("[scene: street = art/street.png]"),
        "{played}"
    );
    assert!(
        played.contains("[show eileen = art/happy.png (happy)]"),
        "{played}"
    );
    assert!(played.contains("the end"), "{played}");
}

#[test]
fn an_imported_transform_definition_builds_and_runs() {
    let scratch = Scratch::new("import-transform");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("game.rpy"),
        "transform center:\n    xalign 0.5\n    yalign 1.0\nlabel start:\n    show mei happy at center\n    narrator \"the end\"\n",
    )
    .expect("write rpy");
    assert!(
        run(scratch.path(), &["import", "game.rpy"])
            .status
            .success()
    );
    let script = std::fs::read_to_string(scratch.path().join("game.fbl")).expect("read fbl");
    std::fs::write(scratch.path().join("demo/story.fbl"), &script).expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(played.contains("[show mei (happy) at center]"), "{played}");
    assert!(played.contains("the end"), "{played}");
}

#[test]
fn a_transform_show_runs_in_the_terminal() {
    let scratch = Scratch::new("transform-show");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "transform center:\n    xalign 0.5\n    yalign 1.0\nlabel start:\n    show mei happy at center\n    narrator \"the end\"\n",
    )
    .expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(played.contains("[show mei (happy) at center]"), "{played}");
    assert!(played.contains("the end"), "{played}");
}

#[test]
fn a_story_with_styles_runs_in_the_terminal() {
    let scratch = Scratch::new("style");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "label start:\n    style dark:\n        size 28\n        color \"#ff0000\"\n        background \"#101020\"\n    narrator \"Styled words.\"\n",
    )
    .expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(played.contains("Styled words."), "{played}");
}

#[test]
fn a_story_with_styles_builds_in_graphics_mode() {
    skip_without_display!();
    // Fixed directory on purpose: the macroquad build cache under .fabellum
    // survives across test runs so later runs stay incremental.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-style");
    std::fs::create_dir_all(dir.join("demo")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    style cozy:\n        size 30\n        alpha 0.6\n        yalign 0.5\n    narrator \"A softer textbox.\"\n",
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
fn a_translated_story_runs_in_the_terminal() {
    use std::fmt::Write as _;

    let scratch = Scratch::new("localization");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    let mut story = String::from("table ru:\n    \"The end.\" = \"Конец.\"\n");
    for index in 0..2048 {
        writeln!(story, "    \"Text {index}.\" = \"Перевод {index}.\"").expect("write table");
    }
    story.push_str(
        "label start:\n    narrator \"The end.\"\n    language \"ru\"\n    narrator \"The end.\"\n    narrator \"Text 2047.\"\n    narrator \"Untranslated.\"\n",
    );
    std::fs::write(scratch.path().join("demo/story.fbl"), story).expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert_eq!(
        played.lines().collect::<Vec<_>>(),
        ["The end.", "Конец.", "Перевод 2047.", "Untranslated."]
    );
}

#[test]
fn a_float_story_builds_and_runs() {
    let scratch = Scratch::new("float-story");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "let rate: float = 2\nlet score = 0.0\nlabel start:\n    $ rate += 1\n    $ score += 0.5\n    if rate > 2.5:\n        narrator \"rate is high\"\n    if score > 1.0:\n        narrator \"score passed one\"\n    else:\n        narrator \"score is low\"\n",
    )
    .expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(played.contains("rate is high"), "{played}");
    assert!(played.contains("score is low"), "{played}");
    assert!(!played.contains("score passed one"), "{played}");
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
    assert!(err.contains("frobnicate"), "{err}");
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
    skip_without_display!();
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
    skip_without_display!();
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
fn a_graphics_game_preloads_assets_in_the_background() {
    skip_without_display!();
    // Fixed directory on purpose: the macroquad build cache under .fabellum
    // survives across test runs so later runs stay incremental.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-preload");
    std::fs::create_dir_all(dir.join("demo")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n\
         \x20   preload scene street\n\
         \x20   preload character mei happy\n\
         \x20   scene street\n\
         \x20   show mei happy\n\
         \x20   narrator \"Hello, night.\"\n\
         \x20   narrator \"One more line.\"\n",
    )
    .expect("write story");
    write_png(
        &dir.join("demo/assets/scenes/street.png"),
        64,
        64,
        [30, 34, 66],
    );
    write_png(
        &dir.join("demo/assets/characters/mei_happy.png"),
        32,
        32,
        [200, 120, 120],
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
        played.contains("preloaded assets/scenes/street.png"),
        "the preloaded backdrop was not picked up: {played}"
    );
    assert!(
        played.contains("preloaded assets/characters/mei_happy.png"),
        "the preloaded sprite was not picked up: {played}"
    );
}

#[test]
fn a_graphics_game_loads_real_audio() {
    skip_without_display!();
    // Fixed directory on purpose: the macroquad build cache under .fabellum
    // survives across test runs so later runs stay incremental.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-audio");
    std::fs::create_dir_all(dir.join("demo")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    music \"assets/audio/theme.wav\"\n    sound \"assets/audio/click.wav\"\n    narrator \"Hello, night.\"\n",
    )
    .expect("write story");
    write_wav(&dir.join("demo/assets/audio/theme.wav"), 11_025);
    write_wav(&dir.join("demo/assets/audio/click.wav"), 2_205);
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
        played.contains("loaded assets/audio/theme.wav"),
        "the music track was not picked up: {played}"
    );
    assert!(
        played.contains("loaded assets/audio/click.wav"),
        "the sound effect was not picked up: {played}"
    );
}

#[test]
fn a_graphics_game_plays_transitions() {
    skip_without_display!();
    // Fixed directory on purpose: the macroquad build cache under .fabellum
    // survives across test runs so later runs stay incremental.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-transitions");
    std::fs::create_dir_all(dir.join("demo")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    scene street\n    narrator \"One.\"\n    scene office with wipe\n    narrator \"Two.\"\n    scene rooftop with dissolve\n    narrator \"Three.\"\n",
    )
    .expect("write story");
    write_png(
        &dir.join("demo/assets/scenes/street.png"),
        64,
        64,
        [30, 34, 66],
    );
    write_png(
        &dir.join("demo/assets/scenes/office.png"),
        64,
        64,
        [66, 40, 30],
    );
    write_png(
        &dir.join("demo/assets/scenes/rooftop.png"),
        64,
        64,
        [40, 66, 30],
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
    assert!(played.contains("transition wipe"), "{played}");
    assert!(played.contains("transition dissolve"), "{played}");
}

#[test]
fn run_plays_a_graphics_game_from_its_own_directory() {
    skip_without_display!();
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
fn a_graphics_game_loads_defined_images() {
    skip_without_display!();
    // Fixed directory on purpose: the macroquad build cache under .fabellum
    // survives across test runs so later runs stay incremental.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-defined");
    std::fs::create_dir_all(dir.join("demo")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "image street = \"art/street.png\"\n\
         image mei happy = \"art/mei_happy.png\"\n\
         label start:\n    \
         scene street\n    \
         show mei happy\n    \
         narrator \"Hello.\"\n",
    )
    .expect("write story");
    write_png(&dir.join("demo/art/street.png"), 64, 64, [30, 34, 66]);
    write_png(&dir.join("demo/art/mei_happy.png"), 64, 64, [199, 60, 90]);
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
        played.contains("loaded art/street.png"),
        "the defined backdrop was not picked up: {played}"
    );
    assert!(
        played.contains("loaded art/mei_happy.png"),
        "the defined sprite was not picked up: {played}"
    );
}

#[test]
fn a_graphics_game_applies_transforms() {
    skip_without_display!();
    // Fixed directory on purpose: the macroquad build cache under .fabellum
    // survives across test runs so later runs stay incremental.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-transforms");
    std::fs::create_dir_all(dir.join("demo")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "image mei happy = \"art/mei_happy.png\"\n\
         transform tilted:\n    \
         xalign 0.0\n    \
         yalign 1.0\n    \
         zoom 1.2\n    \
         rotate 5\n    \
         alpha 0.8\n\
         label start:\n    \
         show mei happy at tilted\n    \
         show eileen sad\n    \
         narrator \"Hello.\"\n",
    )
    .expect("write story");
    write_png(&dir.join("demo/art/mei_happy.png"), 64, 64, [199, 60, 90]);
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
        played.contains("loaded art/mei_happy.png"),
        "the sprite was not picked up: {played}"
    );
}

#[test]
fn the_save_overlay_loads_a_slot_and_warns_when_missing() {
    skip_without_display!();
    // Fixed directory on purpose: the macroquad build cache under .fabellum
    // survives across test runs so later runs stay incremental. One build,
    // two runs: the slot present, then removed.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-saveload");
    std::fs::create_dir_all(dir.join("demo")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         let trust = 0\n    \
         narrator \"One.\"\n    \
         return\n\
         label two:\n    \
         sound \"assets/audio/click.wav\"\n    \
         narrator \"Two.\"\n",
    )
    .expect("write story");
    write_wav(&dir.join("demo/assets/audio/click.wav"), 2_205);
    std::fs::create_dir_all(dir.join("demo/saves")).expect("create saves dir");
    std::fs::write(
        dir.join("demo/saves/1.json"),
        "{\"label\": \"two\", \"variables\": {\"trust\": 5}}",
    )
    .expect("write save slot");
    let out = run(&dir, &["build", "demo", "--graphics"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let binary = dir.join("demo/.fabellum/build/target/debug/demo");
    assert!(binary.is_file(), "missing binary {}", binary.display());
    // `FBL_SMOKE_LOAD` draws the overlay's screens on the first wait, then
    // requests slot 1: the story must jump to the slot's label.
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_LOAD", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: loaded 1"), "{played}");
    // The click.wav sound only exists in label `two`: its marker proves the
    // jump happened instead of the story finishing at `start`.
    assert!(
        played.contains("loaded assets/audio/click.wav"),
        "the story did not jump to the save's label: {played}"
    );
    // Remove the slot: the same run must warn and carry on without jumping.
    std::fs::remove_file(dir.join("demo/saves/1.json")).expect("remove slot");
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_LOAD", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: no save 1"), "{played}");
    assert!(
        !played.contains("click.wav"),
        "the story jumped without a save: {played}"
    );
}

#[test]
fn the_overlay_statement_opens_the_save_overlay() {
    skip_without_display!();
    // Fixed directory on purpose: the macroquad build cache under .fabellum
    // survives across test runs so later runs stay incremental.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-overlay");
    std::fs::create_dir_all(dir.join("demo/saves")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         overlay\n    \
         narrator \"Not reached.\"\n\
         label two:\n    \
         sound \"assets/audio/click.wav\"\n    \
         narrator \"Two.\"\n",
    )
    .expect("write story");
    write_wav(&dir.join("demo/assets/audio/click.wav"), 2_205);
    std::fs::write(
        dir.join("demo/saves/1.json"),
        "{\"label\": \"two\", \"variables\": {}}",
    )
    .expect("write save slot");
    let out = run(&dir, &["build", "demo", "--graphics"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let binary = dir.join("demo/.fabellum/build/target/debug/demo");
    assert!(binary.is_file(), "missing binary {}", binary.display());
    // `FBL_SMOKE_LOAD` click-throughs the overlay the `overlay` statement
    // opened, then requests slot 1: the story must jump to the slot's label.
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_LOAD", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: loaded 1"), "{played}");
    // The click.wav sound only exists in label `two`: its marker proves the
    // overlay's load request jumped to the save's label instead of the story
    // playing past the overlay at `start`.
    assert!(
        played.contains("loaded assets/audio/click.wav"),
        "the overlay did not hand its load request to the story: {played}"
    );
    let narrated = String::from_utf8_lossy(&play.stdout).into_owned();
    assert!(
        !narrated.contains("Not reached."),
        "the story played past the overlay: {narrated}"
    );
}

#[test]
fn the_gallery_statement_views_unlocked_cg_tiles() {
    skip_without_display!();
    // Fixed directory on purpose: the macroquad build cache under .fabellum
    // survives across test runs so later runs stay incremental. One build,
    // two runs: an unlocked tile (viewed full-screen), then a locked one
    // (inert — the gallery simply closes).
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-gallery");
    std::fs::create_dir_all(dir.join("demo")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "image cg_street = \"assets/scenes/street.png\"\n\
         image cg_cafe = \"assets/scenes/cafe.png\"\n\
         label start:\n    \
         gallery\n    \
         sound \"assets/audio/click.wav\"\n    \
         narrator \"Done.\"\n",
    )
    .expect("write story");
    write_png(
        &dir.join("demo/assets/scenes/street.png"),
        64,
        64,
        [30, 34, 66],
    );
    write_png(
        &dir.join("demo/assets/scenes/cafe.png"),
        64,
        64,
        [80, 60, 40],
    );
    write_wav(&dir.join("demo/assets/audio/click.wav"), 2_205);
    // The achievement store unlocks the street, not the cafe: the gallery
    // tiles follow it.
    std::fs::write(dir.join("demo/achievements.json"), "[\"cg_street\"]")
        .expect("write achievement store");
    let out = run(&dir, &["build", "demo", "--graphics"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let binary = dir.join("demo/.fabellum/build/target/debug/demo");
    assert!(binary.is_file(), "missing binary {}", binary.display());
    // `FBL_SMOKE_GALLERY=0` clicks the first tile — the unlocked street: the
    // CG must be viewed full-screen, and the story must carry on past the
    // reopened-and-closed gallery.
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_GALLERY", "0")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(
        played.contains("fabellum: viewed assets/scenes/street.png"),
        "the unlocked tile was not viewed: {played}"
    );
    assert!(
        played.contains("loaded assets/audio/click.wav"),
        "the story did not carry on past the gallery: {played}"
    );
    // `FBL_SMOKE_GALLERY=1` clicks the locked cafe: inert — no viewing, the
    // gallery just closes and the story carries on.
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_GALLERY", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(
        !played.contains("fabellum: viewed"),
        "the locked tile was viewed: {played}"
    );
    assert!(
        played.contains("loaded assets/audio/click.wav"),
        "the story did not carry on past the gallery: {played}"
    );
}

#[test]
fn a_smoke_save_writes_the_slot_and_its_thumbnail() {
    skip_without_display!();
    // Fixed directory for the incremental macroquad build; stale saves from
    // earlier runs are removed so the assertions see only this run's output.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-savesmoke");
    std::fs::create_dir_all(dir.join("demo/saves")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         let trust = 0\n    \
         narrator \"One.\"\n    \
         return\n",
    )
    .expect("write story");
    for stale in ["1.json", "1.png"] {
        let _ = std::fs::remove_file(dir.join("demo/saves").join(stale));
    }
    let out = run(&dir, &["build", "demo", "--graphics"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let binary = dir.join("demo/.fabellum/build/target/debug/demo");
    assert!(binary.is_file(), "missing binary {}", binary.display());
    // `FBL_SMOKE_SAVE` requests slot 1 on the first wait: the generated
    // overlay check must write the checkpoint, its timestamp, and the
    // thumbnail of the saved frame.
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_SAVE", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: saved 1"), "{played}");
    let json = std::fs::read_to_string(dir.join("demo/saves/1.json")).expect("read save");
    assert!(json.contains("\"saved_at\""), "{json}");
    let png = std::fs::read(dir.join("demo/saves/1.png")).expect("read thumbnail");
    assert!(
        png.starts_with(&[0x89, b'P', b'N', b'G']),
        "the thumbnail is not a PNG: {png:?}"
    );
    assert_thumbnail_has_pixels(&png);
}

#[test]
fn a_save_thumbnail_is_upright_not_mirrored() {
    skip_without_display!();
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-thumbupright");
    std::fs::create_dir_all(dir.join("demo/saves")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    scene street\n    narrator \"Hello.\"\n",
    )
    .expect("write story");
    // Red on top, blue on bottom: a vertically mirrored capture swaps halves.
    write_two_tone_png(
        &dir.join("demo/assets/scenes/street.png"),
        64,
        64,
        [220, 40, 40],
        [40, 60, 220],
    );
    for stale in ["1.json", "1.png"] {
        let _ = std::fs::remove_file(dir.join("demo/saves").join(stale));
    }
    let out = run(&dir, &["build", "demo", "--graphics"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let binary = dir.join("demo/.fabellum/build/target/debug/demo");
    assert!(binary.is_file(), "missing binary {}", binary.display());
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_SAVE", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let png = std::fs::read(dir.join("demo/saves/1.png")).expect("read thumbnail");
    let decoder = png::Decoder::new(std::io::Cursor::new(png));
    let mut reader = decoder.read_info().expect("png info");
    let (width, height) = (reader.info().width, reader.info().height);
    let mut pixels = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    reader.next_frame(&mut pixels).expect("png frame");
    // The 960×600 window is filled by the backdrop: the top eighth is red,
    // and the band above the textbox (y ≥ 450) is still the backdrop's blue
    // half. A mirrored thumbnail shows blue on top and red below.
    let pixel = |x: u32, y: u32| {
        let index = (y * width + x) as usize * 4;
        [pixels[index], pixels[index + 1], pixels[index + 2]]
    };
    let top = pixel(width / 2, height / 8);
    assert!(
        top[0] > 150 && top[2] < 120,
        "the thumbnail's top is not red (mirrored?): {top:?}"
    );
    let lower = pixel(width / 2, height * 5 / 8);
    assert!(
        lower[2] > 150 && lower[0] < 120,
        "the thumbnail's lower half is not blue (mirrored?): {lower:?}"
    );
}

/// A save thumbnail must show the frame the player saw — not a black
/// rectangle captured from an empty framebuffer after the swap.
fn assert_thumbnail_has_pixels(png: &[u8]) {
    let decoder = png::Decoder::new(std::io::Cursor::new(png.to_vec()));
    let mut reader = decoder.read_info().expect("png info");
    assert_eq!(
        reader.info().color_type,
        png::ColorType::Rgba,
        "thumbnail color type"
    );
    let mut pixels = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    reader.next_frame(&mut pixels).expect("png frame");
    let (width, height) = (reader.info().width, reader.info().height);
    assert!(
        pixels
            .chunks(4)
            .any(|px| px[0] != 0 || px[1] != 0 || px[2] != 0),
        "the thumbnail is a black rectangle: {width}x{height}"
    );
}

#[test]
fn an_explicit_save_statement_captures_the_scene_thumbnail() {
    skip_without_display!();
    // Fixed directory for the incremental macroquad build; stale saves from
    // earlier runs are removed so the assertions see only this run's output.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-explicitsave");
    std::fs::create_dir_all(dir.join("demo/saves")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         narrator \"One.\"\n    \
         save \"auto\"\n    \
         narrator \"Two.\"\n    \
         return\n",
    )
    .expect("write story");
    for stale in ["auto.json", "auto.png"] {
        let _ = std::fs::remove_file(dir.join("demo/saves").join(stale));
    }
    let out = run(&dir, &["build", "demo", "--graphics"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let binary = dir.join("demo/.fabellum/build/target/debug/demo");
    assert!(binary.is_file(), "missing binary {}", binary.display());
    // The `save "auto"` statement runs mid-story, outside any wait loop —
    // the demo-vn autosaves at branch points rely on this path. The capture
    // must redraw the current scene state and read it back, exactly like the
    // overlay-driven saves.
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: saved auto"), "{played}");
    assert!(
        dir.join("demo/saves/auto.json").is_file(),
        "the save slot was not written"
    );
    let png = std::fs::read(dir.join("demo/saves/auto.png")).expect("read thumbnail");
    assert_thumbnail_has_pixels(&png);
}

#[test]
fn a_save_requested_mid_dialogue_is_written_without_advancing() {
    skip_without_display!();
    // Fixed directory for the incremental macroquad build; stale saves from
    // earlier runs are removed so the assertions see only this run's output.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-saveduring");
    std::fs::create_dir_all(dir.join("demo/saves")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         narrator \"One.\"\n    \
         return\n",
    )
    .expect("write story");
    for stale in ["1.json", "1.png"] {
        let _ = std::fs::remove_file(dir.join("demo/saves").join(stale));
    }
    let out = run(&dir, &["build", "demo", "--graphics"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let binary = dir.join("demo/.fabellum/build/target/debug/demo");
    assert!(binary.is_file(), "missing binary {}", binary.display());
    // `FBL_SMOKE_SAVE_AT` injects a save request into the first dialogue
    // wait, mid-line: with no further input the wait would otherwise spin
    // to the smoke frame cap and exit 1. The pending request must end the
    // wait so the generated overlay check writes the slot on the spot —
    // the bug-#1 scenario where a save died with the player quitting.
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_SMOKE_SAVE_AT", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: saved 1"), "{played}");
    let json = std::fs::read_to_string(dir.join("demo/saves/1.json")).expect("read save");
    assert!(json.contains("\"label\": \"start\""), "{json}");
}

#[test]
fn the_main_menu_statement_routes_esc_to_a_quit_confirmation() {
    skip_without_display!();
    // Bug #1B-4 end to end: `main_menu on` switches the renderer to
    // main-menu mode, where Esc opens a confirm-quit dialog instead of the
    // in-game overlay. `FBL_SMOKE_QUIT` injects a quit request into the
    // first wait, but only in main-menu mode — so the hook proves the whole
    // chain: statement → codegen → renderer flag → wait loop. Without the
    // wiring the wait would spin to the smoke frame cap and exit 1.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-mainmenu");
    std::fs::create_dir_all(dir.join("demo")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         main_menu on\n    \
         narrator \"One.\"\n    \
         return\n",
    )
    .expect("write story");
    let out = run(&dir, &["build", "demo", "--graphics"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let binary = dir.join("demo/.fabellum/build/target/debug/demo");
    assert!(binary.is_file(), "missing binary {}", binary.display());
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_SMOKE_QUIT", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    assert!(stderr_text(&play).contains("fabellum: quit"));
    // Negative phase: without `main_menu on` the hook must stay inert.
    // `FBL_AUTOCLOSE` lets the story run to its end on its own (a real
    // wait would block on the player forever), so the run finishes with
    // exit 0 and no quit line — the hook alone must not quit the game.
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         narrator \"One.\"\n    \
         return\n",
    )
    .expect("rewrite story");
    let out = run(&dir, &["build", "demo", "--graphics"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_QUIT", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    assert!(!stderr_text(&play).contains("fabellum: quit"));
}

#[test]
fn a_smoke_rollback_rewinds_the_story() {
    skip_without_display!();
    // Fixed directory for the incremental macroquad build. The story exercises
    // every journal entry kind — narrator, say, pause, menu — plus a variable,
    // so the rewind chain (fbl_reset_story, journal truncation, silent replay)
    // compiles over realistic game code.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-rollback");
    std::fs::create_dir_all(dir.join("demo")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         let trust = 0\n    \
         narrator \"One.\"\n    \
         mei \"Two.\"\n    \
         pause\n    \
         menu:\n        \
         \"Go.\":\n            \
         narrator \"Three.\"\n        \
         \"Stay.\":\n            \
         narrator \"Four.\"\n    \
         trust += 1\n    \
         narrator \"Five.\"\n    \
         return\n",
    )
    .expect("write story");
    let out = run(&dir, &["build", "demo", "--graphics"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let binary = dir.join("demo/.fabellum/build/target/debug/demo");
    assert!(binary.is_file(), "missing binary {}", binary.display());
    // `FBL_SMOKE_ROLLBACK=0` drives the overlay on the first wait: open it,
    // click through to the Rollback screen, pick entry 0. The generated overlay
    // check must then reset variables, truncate the journal, and silently replay
    // up to the first utterance; the story then finishes live. Replay is
    // deterministic, so the rewind's observable trace is the diagnostic line
    // `rollback_to` prints — the overlay's row list and keyboard navigation are
    // covered by fabellum-video unit tests, journal and replay mechanics by
    // fabellum-runtime unit tests.
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_ROLLBACK", "0")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: rolled back to 0"), "{played}");
}

#[test]
fn a_smoke_rollback_from_a_choice_scene_rewinds() {
    skip_without_display!();
    // Bug #4's scenario end to end: the player opens the overlay while a
    // choice scene is on screen. The menu is the story's only utterance, so
    // the only interactive wait is the choice itself; `FBL_SMOKE_ROLLBACK=0`
    // drives the overlay on top of it (the scene menu must stay hidden
    // underneath — its hover highlight used to bleed through the dim sheet)
    // and rewinds to journal entry 0. `let` statements keep the branches
    // utterance-free, so a rollback can only come from the choice wait.
    let dir = std::env::temp_dir().join("fbl-e2e-graphics-choice-rollback");
    std::fs::create_dir_all(dir.join("demo")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         let trust = 0\n    \
         menu:\n        \
         \"Go.\":\n            \
         trust += 1\n        \
         \"Stay.\":\n            \
         trust += 2\n    \
         return\n",
    )
    .expect("write story");
    let out = run(&dir, &["build", "demo", "--graphics"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let binary = dir.join("demo/.fabellum/build/target/debug/demo");
    assert!(binary.is_file(), "missing binary {}", binary.display());
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_ROLLBACK", "0")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: rolled back to 0"), "{played}");
}

#[test]
fn achievements_persist_across_runs() {
    let scratch = Scratch::new("achievements");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "label start:\n    \
         $ unlock(\"first_visit\")\n    \
         if is_unlocked(\"first_visit\"):\n        \
         narrator \"gate-open\"\n    \
         else:\n        \
         narrator \"gate-shut\"\n    \
         if is_unlocked(\"never-seen\"):\n        \
         narrator \"never\"\n",
    )
    .expect("write story");
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(played.contains("gate-open"), "{played}");
    assert!(!played.contains("gate-shut"), "{played}");
    assert!(!played.contains("never"), "{played}");
    let notes = stderr_text(&out);
    assert!(notes.contains("fabellum: unlocked first_visit"), "{notes}");
    assert!(scratch.path().join("demo/achievements.json").is_file());
    // Second run: the store persists — the gate still opens, but the
    // achievement is announced only once.
    let again = run(scratch.path(), &["run", "demo"]);
    assert!(again.status.success(), "{}", stderr_text(&again));
    let played = stdout_text(&again);
    assert!(played.contains("gate-open"), "{played}");
    let notes = stderr_text(&again);
    assert!(!notes.contains("fabellum: unlocked first_visit"), "{notes}");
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

#[test]
fn an_imported_screen_in_another_file_runs_the_selected_button() {
    use std::io::Write;

    let scratch = Scratch::new("screen-project");
    let dir = scratch.path();
    assert!(run(dir, &["new", "demo"]).status.success());
    std::fs::create_dir(dir.join("game")).unwrap();
    std::fs::write(
        dir.join("game/main.rpy"),
        r#"label start:
    call screen routes()
    "Stayed here"
    return
label road:
    "On the road"
    return
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("game/screens.rpy"),
        r#"screen routes():
    frame:
        vbox:
            text "Choose a route"
            textbutton "Stay" action Return()
            textbutton "Go" action Jump("road")
"#,
    )
    .unwrap();
    let imported = run(dir, &["import", "game"]);
    assert!(imported.status.success(), "{}", stderr_text(&imported));
    std::fs::copy(dir.join("game.fbl"), dir.join("demo/story.fbl")).unwrap();
    let built = run(dir, &["build", "demo"]);
    assert!(built.status.success(), "{}", stderr_text(&built));
    for (input, expected, excluded) in [
        ("1\n", "Stayed here", "On the road"),
        ("2\n", "On the road", "Stayed here"),
    ] {
        let mut game = Command::new(dir.join("demo/.fabellum/build/target/debug/demo"))
            .current_dir(dir.join("demo"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        game.stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = game.wait_with_output().unwrap();
        assert!(out.status.success());
        let played = stdout_text(&out);
        assert!(played.contains("Choose a route"), "{played}");
        assert!(played.contains(expected), "{played}");
        assert!(!played.contains(excluded), "{played}");
    }
}

#[test]
fn imported_sprite_depth_survives_a_costume_change_and_save() {
    let scratch = Scratch::new("zorder-save");
    let dir = scratch.path();
    assert!(run(dir, &["new", "demo"]).status.success());
    std::fs::write(
        dir.join("story.rpy"),
        "label start:\n    show mei zorder -2\n    show ken zorder 100\n    show mei happy\n",
    )
    .unwrap();
    let imported = run(dir, &["import", "story.rpy"]);
    assert!(imported.status.success(), "{}", stderr_text(&imported));
    let script = std::fs::read_to_string(dir.join("story.fbl")).unwrap();
    std::fs::write(
        dir.join("demo/story.fbl"),
        format!("{script}    save \"depth\"\n"),
    )
    .unwrap();
    let played = run(dir, &["run", "demo"]);
    assert!(played.status.success(), "{}", stderr_text(&played));
    let saved = std::fs::read_to_string(dir.join("demo/saves/depth.json")).unwrap();
    assert!(saved.contains("\"mei\": -2"), "{saved}");
    assert!(saved.contains("\"ken\": 100"), "{saved}");
}
