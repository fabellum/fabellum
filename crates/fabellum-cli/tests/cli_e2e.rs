// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! End-to-end: the real `fabellum` binary scaffolds, builds, and plays stories.

mod graphics;
mod scenarios;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn fabellum() -> Command {
    let mut cli = Command::new(env!("CARGO_BIN_EXE_fabellum"));
    // Each generated game must own its binary even when the outer
    // workspace is being tested with a custom Cargo target directory.
    cli.env_remove("CARGO_TARGET_DIR");
    cli
}

fn test_cli(args: &[&str]) -> Command {
    let mut cli = fabellum();
    cli.args(args);
    cli
}

fn slot_path(root: &Path, slot: &str) -> PathBuf {
    use std::fmt::Write;
    let mut name = String::new();
    for byte in slot.bytes() {
        write!(name, "{byte:02x}").unwrap();
    }
    root.join("demo/saves/fsm").join(format!("{name}.json"))
}

fn script_save(root: &Path, slot: &str) -> serde_json::Value {
    let path = slot_path(root, slot);
    let save: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(save["slot"], slot);
    assert_eq!(save["wait"], "AfterSave");
    assert!(save["story"]["pc"].is_u64(), "{save}");
    save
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
    test_cli(args)
        .current_dir(dir)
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
fn run_finds_the_binary_when_cargo_target_dir_is_set() {
    let scratch = Scratch::new("target-dir");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    // A user environment may point cargo at a shared target dir; the
    // generated game must still own its binary where the CLI looks (AUD-12).
    let shared = scratch.path().join("shared");
    std::fs::create_dir_all(&shared).expect("shared target dir");
    let out = test_cli(&["run", "demo"])
        .current_dir(scratch.path())
        .env("CARGO_TARGET_DIR", &shared)
        .output()
        .expect("run fabellum");
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(played.contains("Welcome to Fabellum."), "{played}");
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
fn paced_narration_runs_inline_when_short_and_hoisted_when_long() {
    let scratch = Scratch::new("paced-pairs");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    let mut story = String::from(
        "label start:\n    narrator \"Inline a.\"\n    pause 0.05\n    narrator \"Inline b.\"\n    pause 0.05\n    jump bulk\nlabel bulk:\n",
    );
    for _ in 0..64 {
        story.push_str("    narrator \"Question.\"\n    pause 0.05\n");
    }
    story.push_str("    narrator \"Finished.\"\n");
    std::fs::write(scratch.path().join("demo/story.fbl"), story).expect("write story");

    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    let lines: Vec<&str> = played.lines().collect();
    assert_eq!(lines.first().copied(), Some("Inline a."));
    assert_eq!(lines[1], "Inline b.");
    assert_eq!(
        lines.iter().filter(|line| **line == "Question.").count(),
        64,
        "{played}"
    );
    assert_eq!(lines.last().copied(), Some("Finished."));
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
    // The earlier variable check must never run visibly twice.
    assert_eq!(played.matches("opening").count(), 1, "{played}");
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
    let save = script_save(scratch.path(), "s1");
    assert_eq!(save["story"]["v0"], 0);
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
    // Second run: picking the slot loads it and returns to the overlay.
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
    // Loading returns to the overlay. EOF stops play there.
    assert_eq!(played.matches("opening").count(), 1, "{played}");
    assert!(!played.contains("after the overlay"), "{played}");
    assert!(!played.contains("the end"), "{played}");
    let notes = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(notes.contains("loaded s1"), "{notes}");
}

#[test]
fn a_load_resumes_at_the_saved_line_not_the_label_top() {
    let scratch = Scratch::new("resume");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "label start:\n    narrator \"The city hums after midnight.\"\n    narrator \"You are late for the meeting — but not by much.\"\n    save \"s1\"\n    menu:\n        \"continue\":\n            narrator \"She is already here.\"\n        \"reload\":\n            load \"s1\"\n",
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
        // Pick "reload" at the menu (the load), then "continue" on the menu
        // the game re-displays.
        child
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(b"2\n1\n")
            .expect("write choices");
    }
    let out = child.wait_with_output().expect("game output");
    assert!(out.status.success());
    let played = stdout_text(&out);
    assert_eq!(
        played.matches("The city hums after midnight.").count(),
        1,
        "{played}"
    );
    assert_eq!(
        played.matches("You are late for the meeting").count(),
        1,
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
    script_save(scratch.path(), "s1");
}

#[test]
fn a_load_resumes_after_the_saved_mutation() {
    let scratch = Scratch::new("label-entry");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "let score = 0\nlabel start:\n    score += 1\n    narrator \"line one\"\n    narrator \"line two\"\n    save \"s1\"\n    menu:\n        \"continue\":\n            narrator \"fresh run\"\n        \"reload\":\n            load \"s1\"\n    if score == 1:\n        narrator \"score is exactly one\"\n    else:\n        narrator \"score is broken\"\n",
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
        // Pick "reload" at the first menu (the load), then "continue" on the
        // menu the game re-displays.
        child
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(b"2\n1\n")
            .expect("write choices");
    }
    let out = child.wait_with_output().expect("game output");
    let played = stdout_text(&out);
    assert_eq!(played.matches("line one").count(), 1, "{played}");
    assert_eq!(played.matches("line two").count(), 1, "{played}");
    // The mutation must apply exactly once across save and load.
    assert!(played.contains("score is exactly one"), "{played}");
    assert!(!played.contains("score is broken"), "{played}");
    assert!(played.contains("fresh run"), "{played}");
    let save = script_save(scratch.path(), "s1");
    assert_eq!(save["story"]["v0"], 1);
}

#[test]
fn a_load_restores_the_call_frame() {
    let scratch = Scratch::new("call-resume");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    std::fs::write(
        scratch.path().join("demo/story.fbl"),
        "label start:\n    narrator \"line one\"\n    narrator \"line two\"\n    call inner\nlabel inner:\n    narrator \"line three\"\n    save \"s1\"\n    menu:\n        \"continue\":\n            narrator \"fresh run\"\n        \"reload\":\n            load \"s1\"\n",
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
        // Pick "reload" at the menu (the load), then "continue" on the menu
        // the game re-displays.
        child
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(b"2\n1\n")
            .expect("write choices");
    }
    let out = child.wait_with_output().expect("game output");
    let played = stdout_text(&out);
    // The caller must not run again when loading inside the callee.
    assert_eq!(played.matches("line one").count(), 1, "{played}");
    assert_eq!(played.matches("line two").count(), 1, "{played}");
    assert_eq!(played.matches("line three").count(), 1, "{played}");
    assert!(played.contains("fresh run"), "{played}");
    let notes = stderr_text(&out);
    assert!(notes.contains("saved s1"), "{notes}");
    assert!(notes.contains("loaded s1"), "{notes}");
    let save = script_save(scratch.path(), "s1");
    assert_eq!(save["story"]["stack"].as_array().unwrap().len(), 1);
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
    // The gallery must not restart the street scene.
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
    let save = script_save(scratch.path(), "auto");
    assert_eq!(save["story"]["v0"], 1);
    // A static track is stored as a cue site under the `Static` variant.
    assert!(save["view"]["music"]["Static"].is_array());
}

#[test]
fn demo_load_resumes_at_the_saved_line() {
    let scratch = Scratch::new("demo-resume");
    assert!(run(scratch.path(), &["new", "demo"]).status.success());
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo-vn/story.fbl");
    let story = std::fs::read_to_string(&example).expect("read example story");
    let line = "    narrator \"You are late for the meeting — but not by much.\"\n";
    let resumed = format!(
        "{line}    save \"1\"\n    menu:\n        \"continue\":\n            narrator \"She is already here.\"\n        \"reload\":\n            load \"1\"\n"
    );
    let story = story.replace(line, &resumed);
    assert!(story.contains("save \"1\""), "insertion missed");
    std::fs::write(scratch.path().join("demo/story.fbl"), story).expect("write story");
    assert!(run(scratch.path(), &["build", "demo"]).status.success());
    let binary = scratch
        .path()
        .join("demo/.fabellum/build/target/debug/demo");
    // Title → New Game; at the inserted menu pick "reload" (the load), then
    // "continue" on the menu the game re-displays. The story continues past
    // the saved line and the exhausted stdin ends it at the file menu.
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
            .write_all(b"1\n2\n1\n")
            .expect("write choices");
    }
    let out = child.wait_with_output().expect("game output");
    assert!(out.status.success());
    let played = stdout_text(&out);
    let notes = stderr_text(&out);
    assert!(notes.contains("saved 1"), "{notes}");
    assert!(notes.contains("loaded 1"), "{notes}");
    // The first line and the continuation must each appear exactly once.
    assert_eq!(
        played.matches("The city hums after midnight.").count(),
        1,
        "{played}"
    );
    assert_eq!(
        played.matches("You are late for the meeting").count(),
        1,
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
    script_save(scratch.path(), "1");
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
        "label start:\n    scene bg street\n    play music \"opening.ogg\" fadein 1.5\n    play ambient \"rain.ogg\" fadeout 2 fadein 1\n    narrator \"opening\"\n    $ trust = 0\n    jump finish\nlabel finish:\n    narrator \"the end\"\n    return\n",
    )
    .expect("write rpy");
    assert!(
        run(scratch.path(), &["import", "game.rpy"])
            .status
            .success()
    );
    let script = std::fs::read_to_string(scratch.path().join("game.fbl")).expect("read fbl");
    std::fs::write(scratch.path().join("demo/story.fbl"), &script).expect("write story");
    assert!(script.contains("music \"opening.ogg\" fadein 1.5"));
    assert!(script.contains("ambient \"rain.ogg\" fadeout 2 fadein 1"));
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(
        played.contains("[music: opening.ogg]\n[ambient: rain.ogg]\nopening"),
        "{played}"
    );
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
        r#"image bg street = "art/street.png"
image eileen happy = "art/happy.png"
image room = "bg\q.png"
image hero idle = 'арт\\new\q.png'
label start:
    scene bg street
    show eileen happy
    scene room
    show hero idle
    narrator "the end"
"#,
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
    assert!(played.contains(r"[scene: room = bg\q.png]"), "{played}");
    assert!(
        played.contains(r"[show hero = арт\new\q.png (idle)]"),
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
fn an_imported_fractional_comparison_uses_zero_until_assignment() {
    let scratch = Scratch::new("import-ratio");
    let dir = scratch.path();
    std::fs::write(
        dir.join("story.rpy"),
        r#"label start:
    if missing > 0.5:
        "wrong"
    if ratio == 0.0:
        "zero"
    $ ratio = 0.75
    if ratio > 0.5:
        "fraction"
"#,
    )
    .unwrap();
    let imported = run(dir, &["import", "story.rpy"]);
    assert!(imported.status.success(), "{}", stderr_text(&imported));
    let out = run(dir, &["run"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    assert_eq!(stdout_text(&out), "zero\nfraction\n");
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
    let store = scratch.path().join("demo/achievements.json");
    let previous = scratch.path().join("previous.json");
    std::fs::write(&store, r#"["prior"]"#).unwrap();
    std::fs::hard_link(&store, &previous).unwrap();
    let out = run(scratch.path(), &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stdout_text(&out);
    assert!(played.contains("gate-open"), "{played}");
    assert!(!played.contains("gate-shut"), "{played}");
    assert!(!played.contains("never"), "{played}");
    let notes = stderr_text(&out);
    assert!(notes.contains("fabellum: unlocked first_visit"), "{notes}");
    assert_eq!(std::fs::read_to_string(previous).unwrap(), r#"["prior"]"#);
    assert_eq!(
        std::fs::read_to_string(store).unwrap(),
        r#"["prior","first_visit"]"#
    );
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
    let saved = script_save(dir, "depth");
    let sprites = saved["view"]["sprites"].as_array().unwrap();
    assert_eq!(sprites.len(), 2);
    assert!(sprites[0][1].is_array() && sprites[1][1].is_array());
    assert_eq!(sprites[0][0], sprites[0][1]);
    assert_eq!(sprites[1][0], sprites[1][1]);
    assert_ne!(sprites[0][1], sprites[1][1]);
}

#[test]
fn copied_cli_builds_self_contained_projects_with_isolated_same_name_binaries() {
    let scratch = Scratch::new("relocated");
    let root = scratch.path();
    let cli = root.join(format!("copy{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(env!("CARGO_BIN_EXE_fabellum"), &cli).unwrap();
    let cache = root.join("shared");
    let mut builds = Vec::new();
    for name in ["first", "second"] {
        let project = root.join(name).join("demo");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(
            project.join("story.fbl"),
            format!("label start:\n    narrator \"{name}\"\n"),
        )
        .unwrap();
        let mut command = Command::new(&cli);
        command
            .current_dir(&project)
            .env("FBL_BUILD_CACHE", &cache)
            .env("CARGO_TARGET_DIR", root.join("wrong"))
            .arg("build");
        builds.push((project, std::thread::spawn(move || command.output())));
    }
    for (project, build_task) in builds {
        let out = build_task.join().unwrap().unwrap();
        assert!(out.status.success(), "{}", stderr_text(&out));
        let build = project.join(".fabellum/build");
        let manifest = std::fs::read_to_string(build.join("Cargo.toml")).unwrap();
        assert!(
            manifest.contains("sdk/crates/fabellum-runtime"),
            "{manifest}"
        );
        assert!(
            build
                .join("sdk/crates/fabellum-runtime/src/lib.rs")
                .is_file()
        );
    }
    assert!(std::fs::read_dir(&cache).unwrap().next().is_some());
    assert!(!root.join("wrong").exists());
    for name in ["first", "second"] {
        let binary = root
            .join(name)
            .join("demo/.fabellum/build/target/debug")
            .join(format!("demo{}", std::env::consts::EXE_SUFFIX));
        let out = Command::new(binary).current_dir(root).output().unwrap();
        assert!(out.status.success());
        assert_eq!(stdout_text(&out).trim(), name);
    }
}

#[cfg(unix)]
#[test]
fn the_embedded_sdk_refuses_a_redirected_source_directory() {
    let scratch = Scratch::new("redirected-sdk");
    let dir = scratch.path();
    assert!(run(dir, &["new", "demo"]).status.success());
    let build = dir.join("demo/.fabellum/build");
    std::fs::create_dir_all(&build).unwrap();
    let external = dir.join("external");
    std::fs::create_dir(&external).unwrap();
    std::os::unix::fs::symlink(&external, build.join("sdk")).unwrap();
    let out = run(dir, &["build", "demo"]);
    assert!(!out.status.success());
    assert!(stderr_text(&out).contains("invalid SDK directory"));
    assert!(std::fs::read_dir(external).unwrap().next().is_none());
}
