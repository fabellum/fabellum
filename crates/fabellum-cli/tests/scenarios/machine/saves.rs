// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{Scratch, Story, run, stderr_text, stdout_text};
use serde_json::{Value, json};
use std::fs;

const SOURCE: &str = r#"let counter = 0
transform left:
    xalign 0.1
label start:
    menu:
        "New":
            scene room
            show mei happy at left zorder 7
            call inner(42)
            narrator "returned"
        "Read":
            counter = 5
            if has_save("A"):
                narrator "available"
            load "A"
            if counter == 5:
                narrator "unchanged"
        "List":
            overlay
            narrator "back"
        "Again":
            load "a"
label inner(n):
    counter += 1
    narrator "once"
    save "A"
    if n == 42 and counter == 1:
        narrator "inside"
    save "a"
    return
"#;

fn build(story: &Story, source: &str) {
    let dir = story.0.path().join("demo");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("story.fbl"), source).unwrap();
    let result = run(&dir, &["build"]);
    assert!(result.status.success(), "{}", stderr_text(&result));
}

#[test]
fn native_slots_validate_before_load_and_resume_nested_calls() {
    let story = Story(Scratch::new("fsm-saves"));
    build(&story, SOURCE);
    let first = stdout_text(&story.play("1\n"));
    assert!(first.ends_with("once\ninside\nreturned\n"), "{first}");
    let dir = story.0.path().join("demo/saves/fsm");
    let file = dir.join("41.json");
    let bytes = fs::read(&file).unwrap();
    let valid: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(dir.join("61.json").exists());
    // Simulate interruption before the next rename. Only the published
    // slot may appear in the overlay or supply a thumbnail on restart.
    fs::write(dir.join("41.dead.tmp"), b"{").unwrap();
    fs::write(dir.join("41.dead.png"), b"unpublished").unwrap();
    for _ in 0..2 {
        let out = stdout_text(&story.play("2\n"));
        assert!(
            out.contains("available")
                && out.contains("at left")
                && out.ends_with("inside\nreturned\n")
                && !out.contains("once"),
            "{out}"
        );
        assert_eq!(fs::read(&file).unwrap(), bytes);
        let again = stdout_text(&story.play("4\n"));
        assert!(
            again.ends_with("returned\n") && !again.contains("inside"),
            "{again}"
        );
    }
    let list = stdout_text(&story.play("3\n1\n"));
    assert!(
        list.contains("Load slot A") && list.contains("Load slot a"),
        "{list}"
    );
    assert_eq!(list.matches("Load slot A").count(), 1);
    for (field, bad) in [
        ("/story/stack", json!([])),
        ("/version", json!(0)),
        ("/game", json!("other")),
        ("/revision", json!(0)),
        ("/slot", json!("a")),
        ("/story/pc", json!(99999)),
        ("/story/offset", json!(1)),
        ("/story/v0", json!(true)),
        ("/story/stack/0/F0/0", json!(9999)),
        ("/wait", json!("Menu")),
        ("/view/scene", json!([99999, 0])),
    ] {
        let mut edited = valid.clone();
        *edited
            .pointer_mut(field)
            .unwrap_or_else(|| panic!("{field}")) = bad;
        fs::write(&file, edited.to_string()).unwrap();
        let out = story.play("2\n");
        let text = stdout_text(&out);
        assert!(
            text.ends_with("unchanged\n") && !text.contains("available"),
            "{field}: {text}"
        );
        assert!(stderr_text(&out).contains("cannot load"));
        assert!(!stdout_text(&story.play("3\n1\n")).contains("Load slot A"));
    }
    for damaged in [
        br#"{"label":"start"}"#.as_slice(),
        &bytes[..bytes.len() / 2],
    ] {
        fs::write(&file, damaged).unwrap();
        assert!(stdout_text(&story.play("2\n")).ends_with("unchanged\n"));
        assert_eq!(fs::read(&file).unwrap(), damaged);
    }
    fs::write(&file, &bytes).unwrap();
    build(&story, &SOURCE.replace("inside", "changed"));
    assert!(stdout_text(&story.play("2\n")).ends_with("unchanged\n"));
    assert_eq!(fs::read(file).unwrap(), bytes);
}

#[test]
fn interface_saves_restore_each_wait_without_replaying_the_prefix() {
    let story = Story(Scratch::new("fsm-interface"));
    build(
        &story,
        r#"let score = 0
label start:
    overlay
    score += 1
    music "first" fadein 0.5 fadeout 2
    ambient "rain" fadeout 3 fadein 1
    sound "once"
    narrator "before"
    narrator "hello"
    menu:
        "A":
            narrator "wrong"
        "B":
            pause 10
            music "second"
            ambient "wind"
            if score == 1:
                narrator "done"
"#,
    );
    run_ui(&story, include_str!("interface.rs.txt"), 2);
}

#[test]
fn rollback_uses_the_first_retained_wait_after_journal_eviction() {
    let story = Story(Scratch::new("fsm-window"));
    build(
        &story,
        r#"label start:
    let i = 0
    while i < 4096:
        pause
        i += 1
    narrator "done"
"#,
    );
    run_ui(&story, include_str!("window.rs.txt"), 2048);
}

#[test]
fn conditional_menu_choices_survive_saves_and_rollback() {
    let story = Story(Scratch::new("fsm-condmenu"));
    build(
        &story,
        r#"let trust = 0
label start:
    narrator "before"
    menu:
        "Low" if trust < 5:
            trust += 10
            narrator "raised"
        "High" if trust >= 5:
            narrator "high"
        "Any":
            narrator "any"
    narrator "done"
"#,
    );
    run_ui(&story, include_str!("condmenu.rs.txt"), 1);
}

pub(in crate::scenarios) fn run_ui(story: &Story, source: &str, index: usize) {
    let project = story.0.path().join("demo/.fabellum/build");
    fs::create_dir(project.join("tests")).unwrap();
    fs::write(project.join("tests/ui.rs"), source).unwrap();
    let result = std::process::Command::new("cargo")
        .current_dir(project)
        .args([
            "test",
            "--target-dir",
            "target",
            "--test",
            "ui",
            "--",
            "--nocapture",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}{}",
        stderr_text(&result),
        stdout_text(&result)
    );
    assert!(
        stderr_text(&result).contains(&format!("fabellum: rolled back to {index}\n")),
        "{}",
        stderr_text(&result)
    );
}

#[test]
fn repeated_branch_saves_preserve_b_and_do_not_reissue_an_achievement() {
    let story = Story(Scratch::new("fsm-branch-save"));
    build(
        &story,
        r#"let score = 0
label start:
    menu:
        "A":
            narrator "alpha"
        "B":
            score += 1
            $ unlock("ending")
            narrator "beta"
            save "first"
            if score == 1:
                narrator "more"
            save "second"
            if score == 1:
                narrator "finished"
        "First":
            load "first"
        "Second":
            load "second"
"#,
    );
    let initial = story.play("2\n");
    assert!(stdout_text(&initial).ends_with("beta\nmore\nfinished\n"));
    let game = story.0.path().join("demo");
    for _ in 0..2 {
        fs::remove_file(game.join("achievements.json")).unwrap();
        for (input, tail) in [("3\n", "more\nfinished\n"), ("4\n", "finished\n")] {
            let loaded = story.play(input);
            assert!(stdout_text(&loaded).ends_with(tail));
            assert!(!stdout_text(&loaded).contains("beta"));
            assert!(!game.join("achievements.json").exists());
        }
        story.play("2\n");
    }
    fs::rename(game.join("saves"), game.join("previous")).unwrap();
    fs::write(game.join("saves"), "occupied").unwrap();
    let failure = story.play_raw("2\n");
    assert!(!failure.status.success());
    assert!(stderr_text(&failure).contains("SaveFailed"));
    assert!(!stdout_text(&failure).contains("more"));
    assert_eq!(fs::read_to_string(game.join("saves")).unwrap(), "occupied");
}

#[test]
fn loading_restores_both_loops_before_the_scene() {
    let source = r#"label start:
    menu:
        "New":
            music "theme.ogg"
            ambient "rain.ogg"
            sound "bell.wav"
            scene office
            show mei annoyed
            jump checkpoint
        "Load":
            ambient "wind.ogg"
            load "auto"
label checkpoint:
    save "auto"
    narrator "back"
"#;
    let story = Story::build("music-on-load", source);
    story.play("1\n");
    let loaded = story.play("2\n");
    assert!(!stdout_text(&loaded).contains("bell.wav"));
    assert!(stdout_text(&loaded).contains(
        "[music: theme.ogg]\n[ambient: rain.ogg]\n[scene: office]\n[show mei (annoyed)]"
    ));
}

#[test]
fn tagged_instances_coexist_and_replace_across_a_save() {
    let source = r#"label start:
    menu:
        "New":
            scene studio
            show ruby as a happy
            show ruby as b
            show ruby as a sad
            save "auto"
            narrator "saved"
        "Load":
            load "auto"
"#;
    let story = Story::build("tags-coexist", source);
    story.play("1\n");
    let loaded = stdout_text(&story.play("2\n"));
    // The snapshot holds two instances: `a`, whose expression was replaced,
    // and `b`. The load replays both; the superseded `happy` never returns.
    assert!(loaded.contains("[show ruby as a (sad)]"), "{loaded}");
    assert!(loaded.contains("[show ruby as b]"), "{loaded}");
    assert!(!loaded.contains("(happy)"), "{loaded}");
}

#[test]
fn hide_removes_only_the_tagged_instance_across_a_save() {
    let source = r#"label start:
    menu:
        "New":
            scene studio
            show ruby as a
            show ruby as b
            hide a
            save "auto"
            narrator "saved"
        "Load":
            load "auto"
"#;
    let story = Story::build("tags-hide", source);
    story.play("1\n");
    let loaded = stdout_text(&story.play("2\n"));
    assert!(!loaded.contains("[show ruby as a]"), "{loaded}");
    assert!(loaded.contains("[show ruby as b]"), "{loaded}");
}

#[test]
fn hide_by_character_name_leaves_tagged_instances_across_a_save() {
    let source = r#"label start:
    menu:
        "New":
            scene studio
            show ruby
            show ruby as a
            hide ruby
            save "auto"
            narrator "saved"
        "Load":
            load "auto"
"#;
    let story = Story::build("tags-untagged-hide", source);
    story.play("1\n");
    let loaded = stdout_text(&story.play("2\n"));
    // `hide ruby` removes the instance keyed `ruby` (the untagged show);
    // the tagged `a` instance has its own key and survives.
    assert!(!loaded.contains("[show ruby]"), "{loaded}");
    assert!(loaded.contains("[show ruby as a]"), "{loaded}");
}

#[test]
fn a_computed_track_survives_a_save_when_the_variable_drifts() {
    let story = Story::build(
        "dynamic-audio-drift",
        r#"label start:
    menu:
        "New":
            let theme = "hero.ogg"
            music theme
            theme = "villain.ogg"
            save "auto"
            narrator "saved"
        "Load":
            load "auto"
"#,
    );
    story.play("1\n");
    let loaded = stdout_text(&story.play("2\n"));
    // The snapshot captured the resolved path "hero.ogg" even though the
    // variable later drifted to "villain.ogg"; the load replays the captured
    // path, never the drifted variable.
    assert!(loaded.contains("[music: hero.ogg]"), "{loaded}");
    assert!(!loaded.contains("[music: villain.ogg]"), "{loaded}");
    assert!(loaded.ends_with("saved\n"), "{loaded}");
}

#[test]
fn null_survives_a_restart_inside_a_call() {
    let story = Story::build(
        "null-save",
        r#"let empty = null
label start:
    let x = null
    x = null
    if has_save("A"):
        load "A"
    call check(x)
    if x == null and empty != false:
        narrator "returned"
label check(arg):
    narrator "before"
    save "A"
    if arg and not (not null) and arg == empty and 0 != null and null != "":
        narrator "present"
    return
"#,
    );
    let first = stdout_text(&story.play(""));
    assert_eq!(first, "before\npresent\nreturned\n");
    let bytes = fs::read(story.0.path().join("demo/saves/fsm/41.json")).unwrap();
    let save: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(save.pointer("/story/v0"), Some(&Value::Null));
    let again = stdout_text(&story.play(""));
    assert_eq!(again, "present\nreturned\n");
}

#[test]
fn loading_matches_ambient_by_path_and_stops_it_for_a_silent_slot() {
    let story = Story::build(
        "ambient-load",
        r#"label start:
    menu:
        "New":
            save "silent"
            ambient "rain.ogg"
            save "wet"
            narrator "end"
        "Same":
            ambient "rain.ogg"
            load "wet"
        "Silent":
            ambient "wind.ogg"
            load "silent"
"#,
    );
    story.play("1\n");
    let same = stdout_text(&story.play("2\n"));
    assert_eq!(same.matches("[ambient: rain.ogg]").count(), 1, "{same}");
    assert!(same.ends_with("end\n"));
    let silent = stdout_text(&story.play("3\n"));
    assert!(
        silent.ends_with("[ambient: wind.ogg]\n[ambient: stop]\n[ambient: rain.ogg]\nend\n"),
        "{silent}"
    );
}
