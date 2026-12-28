// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::super::native_slot_path;
use super::{Frame, graphics_project, play, preview_path, slot_path, write_png};

pub(super) const STORY: &str = include_str!("layers.fbl");
const BACKDROP: [u8; 3] = [80, 120, 200];
const FRONT: [u8; 3] = [220, 40, 30];
const REAR: [u8; 3] = [20, 200, 80];

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn overlapping_sprites_and_dialogue_in_saved_frames() {
    let project = graphics_project("layers");
    let game = project.path().join("demo");
    std::fs::write(game.join("story.fbl"), STORY).unwrap();
    assets(&game);
    play(project.path());
    let frame = |name| Frame::read(&preview_path(&slot_path(project.path(), name)));
    let both = frame("both");
    both.expect_color(480, 300, FRONT);
    both.expect_color(120, 300, BACKDROP);
    frame("rear").expect_color(480, 300, REAR);
    let dialogue = frame("dialogue");
    dialogue.expect_color(480, 300, BACKDROP);
    dialogue.expect_color(900, 560, [20, 30, 50]);
    assert!(
        dialogue.has_light_text(),
        "no light glyphs in the dialogue band"
    );
    let cleared = frame("clear");
    cleared.expect_color(900, 560, BACKDROP);
    assert!(!cleared.has_light_text(), "stale text after scene change");
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn machine_builds_and_plays_graphics() {
    let project = graphics_project("machine-gpu");
    let game = project.path().join("demo");
    assets(&game);
    std::fs::write(game.join("story.fbl"), MACHINE).unwrap();
    let frames = game.join("frames");
    std::fs::create_dir(&frames).unwrap();
    let result = super::run(project.path(), &["build", "demo", "--fsm", "--graphics"]);
    assert!(result.status.success(), "{}", super::stderr_text(&result));
    let out = std::process::Command::new(game.join(".fabellum/build/target/debug/demo"))
        .current_dir(game)
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_FRAMES", &frames)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", super::stderr_text(&out));

    let frame = |n| Frame::read(&frames.join(format!("{n}.png")));
    frame(1).expect_color(480, 300, FRONT);
    frame(1).expect_color(120, 300, BACKDROP);
    frame(2).expect_color(480, 300, REAR);
    assert!(frame(3).has_light_text());
    frame(3).expect_color(900, 560, [20, 30, 50]);
    frame(4).expect_color(900, 560, BACKDROP);
    assert!(!frame(4).has_light_text());
    assert!(frame(5).has_light_text());
    assert!(frame(6).has_menu_text());
    frame(7).expect_color(900, 560, BACKDROP);
    assert!(!frame(7).has_menu_text());
    assert!(!frames.join("8.png").exists());
}

fn assets(game: &std::path::Path) {
    for (asset, color) in [
        ("scenes/studio.png", BACKDROP),
        ("characters/front.png", FRONT),
        ("characters/rear.png", REAR),
    ] {
        write_png(&game.join("assets").join(asset), 16, 16, color);
    }
}

pub(super) const MACHINE: &str = r#"transform middle:
    xalign 0.5
    yalign 0.5
label start:
    scene studio
    show front at middle zorder 4
    show rear at middle zorder -2
    pause
    hide front
    pause
    hide rear
    narrator "Text on screen"
    window hide
    pause
    window show
    pause
    menu:
        "Clear scene":
            scene studio
            pause
        "Other":
            return
"#;

pub(super) const RESTORE: &str = r#"transform middle:
    xalign 0.5
    yalign 0.5
label start:
    if has_save("ui"):
        narrator "Loading"
        load "ui"
        return
    scene studio
    show front at middle zorder 4
    show rear at middle zorder -2
    menu:
        "Hide front":
            hide front
            pause
        "Other":
            return
"#;

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn machine_restores_a_menu_and_sprites_after_restart() {
    let project = graphics_project("fsm-restore");
    let game = project.path().join("demo");
    assets(&game);
    std::fs::write(game.join("story.fbl"), RESTORE).unwrap();
    let result = super::run(project.path(), &["build", "demo", "--graphics", "--fsm"]);
    assert!(result.status.success(), "{}", super::stderr_text(&result));
    for name in ["first", "restored"] {
        let dir = game.join(name);
        std::fs::create_dir(&dir).unwrap();
        let mut command =
            std::process::Command::new(game.join(".fabellum/build/target/debug/demo"));
        if name == "first" {
            command.env("FBL_SMOKE_SAVE_AT", "ui");
        }
        let result = command
            .current_dir(&game)
            .env("FBL_AUTOCLOSE", "1")
            .env("FBL_SMOKE_FRAMES", &dir)
            .output()
            .unwrap();
        assert!(result.status.success(), "{}", super::stderr_text(&result));
        let n = if name == "first" {
            1
        } else {
            assert!(Frame::read(&dir.join("1.png")).has_light_text());
            2
        };
        let menu = Frame::read(&dir.join(format!("{n}.png")));
        menu.expect_color(480, 300, FRONT);
        assert!(menu.has_menu_text());
        Frame::read(&dir.join(format!("{}.png", n + 1))).expect_color(480, 300, REAR);
        assert!(!dir.join(format!("{}.png", n + 2)).exists());
    }
    let preview = Frame::read(&preview_path(&native_slot_path(project.path(), "ui")));
    assert!(preview.has_menu_text());
    preview.expect_color(480, 300, FRONT);
}

pub(super) const TIMER: &str = r#"label start:
    if has_save("1"):
        load "1"
        return
    scene studio
    pause 60
    narrator "Finished"
"#;

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn machine_restores_timer_and_saves_the_remaining_pause_again() {
    let project = graphics_project("fsm-timer");
    let game = project.path().join("demo");
    assets(&game);
    std::fs::write(game.join("story.fbl"), TIMER).unwrap();
    let result = super::run(project.path(), &["build", "demo", "--graphics", "--fsm"]);
    assert!(result.status.success(), "{}", super::stderr_text(&result));

    let mut previous = std::time::Duration::from_secs(60);
    for slot in ["1", "2"] {
        let frames = game.join(slot);
        std::fs::create_dir(&frames).unwrap();
        let out = std::process::Command::new(game.join(".fabellum/build/target/debug/demo"))
            .current_dir(&game)
            .env("FBL_AUTOCLOSE", "1")
            .env("FBL_SMOKE_SAVE_AT", slot)
            .env("FBL_SMOKE_FRAMES", &frames)
            .output()
            .unwrap();
        let log = super::stderr_text(&out);
        assert!(out.status.success(), "{log}");
        assert_eq!(log.contains("fabellum: loaded 1"), slot == "2", "{log}");
        assert!(log.contains(&format!("fabellum: saved {slot}")), "{log}");
        let path = native_slot_path(project.path(), slot);
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let remaining: std::time::Duration =
            serde_json::from_value(saved["wait"]["Pause"].clone()).unwrap();
        assert!(
            !remaining.is_zero() && remaining < previous,
            "{remaining:?} after {previous:?}"
        );
        previous = remaining;
        let pause = Frame::read(&frames.join("1.png"));
        pause.expect_color(480, 300, BACKDROP);
        assert!(!pause.has_light_text());
        assert!(Frame::read(&frames.join("2.png")).has_light_text());
        assert!(!frames.join("3.png").exists());
    }
}
