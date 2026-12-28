// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{Story, run, stderr_text, stdout_text};

const VISUAL: &str = r##"image street = "street.jpg"
transform left:
    xalign 0.1
    yalign 0.5
table ru:
    "Hello" = "Привет"
label start:
    preload scene street
    preload character mei happy
    scene street with fade
    window hide
    show mei happy at left with dissolve zorder -2
    window show
    style dark:
        size 28
        color "#ff0000"
    language "ru"
    mei "Hello"
    hide mei with fade
    narrator "End"
"##;

#[test]
fn machine_renders_layers_and_translates_dialogue() {
    let story = Story::build("machine-visual", VISUAL);
    let reference = story.play("");
    let result = run(story.0.path(), &["build", "--fsm", "demo"]);
    assert!(result.status.success(), "{}", stderr_text(&result));
    let out = story.play("");
    assert_eq!(out.stdout, reference.stdout);
    let trace = stdout_text(&out);
    assert!(
        trace.contains("mei: Привет") && trace.contains("[hide mei") && trace.ends_with("End\n"),
        "{trace}"
    );
}
#[test]
fn machine_plays_audio_channels_in_order() {
    let source = r#"label start:
    music "intro.ogg" fadeout 0.5
    ambient "rain.ogg"
    sound "bell.wav"
    voice "voice.ogg"
    pause 0
    music stop fadeout 1
    ambient stop fadeout 2.5
    narrator "End"
"#;
    let dir = super::Scratch::new("fsm-audio");
    std::fs::write(dir.path().join("story.fbl"), source).unwrap();
    let result = run(dir.path(), &["run", "--fsm"]);
    assert!(result.status.success(), "{}", stderr_text(&result));
    assert!(stdout_text(&result).ends_with("[music: intro.ogg]\n[ambient: rain.ogg]\n[sound: bell.wav]\n[voice: voice.ogg]\n[music: stop]\n[ambient: stop]\nEnd\n"));
}

#[test]
fn machine_gallery_and_overlay_do_not_consume_a_choice() {
    let source = r#"image cg_beach = "beach.png"
label start:
    main_menu on
    gallery
    if not is_unlocked("cg_beach"):
        $ unlock("cg_beach")
    if is_unlocked("cg_beach"):
        gallery
    main_menu off
    overlay
    menu:
        "Left":
            narrator "wrong"
        "Right":
            narrator "chosen"
"#;
    let story = Story::build("machine-gallery", source);
    let game = story.0.path().join("demo");
    let result = run(&game, &["build", "--fsm"]);
    assert!(result.status.success(), "{}", stderr_text(&result));
    let out = story.play("1\n2\n");
    let trace = stdout_text(&out);
    assert!(
        trace.contains("[gallery: beach — locked]")
            && trace.contains("[gallery: beach]")
            && trace.ends_with("chosen\n"),
        "{trace}"
    );
    let out = story.play("1\n2\n");
    assert!(!stdout_text(&out).contains("locked"));
    let file = game.join("achievements.json");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(file).unwrap();
    let failure = std::process::Command::new(
        game.join(".fabellum/build/target/debug/demo")
            .with_extension(std::env::consts::EXE_EXTENSION),
    )
    .current_dir(game)
    .output()
    .unwrap();
    assert!(!failure.status.success());
    assert!(stderr_text(&failure).contains("AchievementWrite"));
    assert!(!stdout_text(&failure).contains("Back"));
}
