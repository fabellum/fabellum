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
    let out = story.play("");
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
    sound stop fadeout 0.25
    sound "next.wav"
    sound stop
    pause 0
    music stop fadeout 1
    ambient stop fadeout 2.5
    narrator "End"
"#;
    let dir = super::Scratch::new("fsm-audio");
    std::fs::write(dir.path().join("story.fbl"), source).unwrap();
    let result = run(dir.path(), &["run"]);
    assert!(result.status.success(), "{}", stderr_text(&result));
    assert!(stdout_text(&result).ends_with("[music: intro.ogg]\n[ambient: rain.ogg]\n[sound: bell.wav]\n[voice: voice.ogg]\n[sound: stop]\n[sound: next.wav]\n[sound: stop]\n[music: stop]\n[ambient: stop]\nEnd\n"));
}

#[test]
fn machine_computes_audio_names_from_variables_at_runtime() {
    let source = r#"label start:
    let theme = "hero.ogg"
    music theme
    let mood = "rain"
    ambient mood + ".ogg"
    let rank = "gold"
    sound "hits/" + rank + ".ogg"
    narrator "End"
"#;
    let story = Story::build("machine-dynamic-audio", source);
    let trace = stdout_text(&story.play(""));
    assert!(
        trace.contains("[music: hero.ogg]")
            && trace.contains("[ambient: rain.ogg]")
            && trace.contains("[sound: hits/gold.ogg]")
            && trace.ends_with("End\n"),
        "{trace}"
    );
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
    let failure = story.play_raw("");
    assert!(!failure.status.success());
    assert!(stderr_text(&failure).contains("AchievementWrite"));
    assert!(!stdout_text(&failure).contains("Back"));
}

#[test]
fn imported_menu_and_audio_keep_conditions_and_paths() {
    let source = r#"default flag = True
default theme = "day"
label start:
    play music theme + ".ogg" loop fadein 1
    play ambient "amb/" + theme fadeout 2
    play sound "hits/" + theme
    menu:
        "Never" if False:
            "wrong"
        "First" if flag==True:
            "first"
        "Other" if (not flag):
            "other"
    $ flag = False
    menu:
        "Never" if flag == True:
            "wrong"
        "Last" if (not flag):
            "last"
"#;
    let mapped = fabellum_import::import(source).unwrap();
    let story = Story::build("audio-import", &mapped.script);
    let output = stdout_text(&story.play("1\n1\n"));
    assert!(
        output.contains("[music: day.ogg]\n[ambient: amb/day]\n[sound: hits/day]"),
        "{output}"
    );
    assert!(
        output.contains("1. First") && output.contains("1. Last"),
        "{output}"
    );
    assert!(
        !output.contains("Never") && !output.contains("Other"),
        "{output}"
    );
    assert!(
        output.contains("first") && output.ends_with("last\n"),
        "{output}"
    );
}

#[test]
fn imported_paths_survive_a_restart_after_the_source_variable_changes() {
    let source = r#"default theme = "day"
label start:
    play music theme + ".ogg" loop
    play ambient "amb/" + theme
    play sound "hits/" + theme
    $ theme = "night"
"#;
    let mapped = fabellum_import::import(source).unwrap();
    // Insert native save/load hooks around the imported scene.
    let mut script = mapped.script.replace(
        "label start:",
        "label start:\n    if has_save(\"A\"):\n        load \"A\"",
    );
    script.push_str("    save \"A\"\n    narrator \"end\"\n");
    let story = Story::build("audio-import-save", &script);
    assert!(stdout_text(&story.play("")).contains("[sound: hits/day]"));
    assert_eq!(
        stdout_text(&story.play("")),
        "[music: day.ogg]\n[ambient: amb/day]\nend\n"
    );
}

#[test]
fn conditional_menu_queries_span_multiple_groups() {
    let hidden = "        \"hidden\" if false:\n            pass\n".repeat(128);
    let source = format!(
        "label start:\n    save \"A\"\n    menu:\n        \"missing\" if has_save(\"B\"):\n            pass\n{hidden}        \"present\" if has_save(\"A\"):\n            narrator \"selected\"\n"
    );
    let story = Story::build("wide-choices", &source);
    let trace = stdout_text(&story.play("1\n"));
    assert!(
        trace.contains("1. present") && trace.ends_with("selected\n"),
        "{trace}"
    );
}

#[test]
fn shown_screen_restores_bound_coordinates_and_visible_content() {
    let story = Story::build(
        "shown-screen",
        r#"let x = 70
screen stamp(x, y=40):
    if x == 70:
        add "badge.png" xpos x ypos y
    else:
        text "other"
label start:
    if has_save("stamp"):
        load "stamp"
        return
    show screen stamp(20)
    show screen stamp(x)
    x = 90
    save "stamp"
    hide screen stamp
    narrator "done"
"#,
    );
    let first = stdout_text(&story.play(""));
    let loaded = stdout_text(&story.play(""));
    for trace in [&first, &loaded] {
        assert!(
            trace.contains("[screen stamp: image badge.png at 70,40]"),
            "{trace}"
        );
        assert!(trace.contains("[hide screen stamp]"), "{trace}");
    }
    assert!(
        first.contains("[screen stamp: text other at 0,0]"),
        "{first}"
    );
    assert!(!loaded.contains("other"), "{loaded}");
}

#[test]
fn screen_arguments_survive_a_save_without_overwriting_globals() {
    let game = Story::build(
        "screen-vars",
        r#"let x = 70
screen test(x):
    textbutton "Choose" action Return(x)
label start:
    if has_save("pick"):
        load "pick"
        return
    call screen test(20)
    save "pick"
    if x == 70 and _return == 20:
        narrator "preserved"
    else:
        narrator "lost"
"#,
    );
    for input in ["1\n", ""] {
        let text = stdout_text(&game.play(input));
        assert!(
            text.contains("preserved") && (input.is_empty() != text.contains("Choose")),
            "{text}"
        );
    }
}

#[test]
fn empty_screen_result_is_distinct_from_zero() {
    let game = Story::build(
        "screen-null",
        r#"screen test():
    textbutton "Empty" action Return()
    textbutton "Zero" action Return(0)
label start:
    if _return == null:
        narrator "initial"
    call screen test()
    if _return == null:
        narrator "absent"
    if _return == 0:
        narrator "number"
"#,
    );
    for (input, yes, no) in [("1\n", "absent", "number"), ("2\n", "number", "absent")] {
        let text = stdout_text(&game.play(input));
        assert!(
            text.contains("initial") && text.contains(yes) && !text.contains(no),
            "{text}"
        );
    }
}

#[test]
fn screen_result_equality_is_typed_in_both_directions() {
    let game = Story::build(
        "screen-type",
        r#"screen test():
    textbutton "Number" action Return(42)
label start:
    call screen test()
    if _return == "exit" or "exit" == _return:
        narrator "wrong"
    if _return != "exit" and "exit" != _return and _return == 42:
        narrator "correct"
"#,
    );
    let text = stdout_text(&game.play("1\n"));
    assert!(
        text.contains("correct") && !text.contains("wrong"),
        "{text}"
    );
}

#[test]
fn screen_results_support_mixed_actions_but_reject_ordering_and_math() {
    let source = r#"screen result():
    textbutton "Number" action Return(42)
    textbutton "Text" action Return("exit")
    textbutton "Empty" action Return()
label start:
    call screen result()
    if _return == "exit":
        narrator "string"
    elif _return == 42:
        narrator "number"
    elif _return == null:
        narrator "empty"
"#;
    let game = Story::build("mixed-return", source);
    for (input, expected) in [("1\n", "number"), ("2\n", "string"), ("3\n", "empty")] {
        assert!(stdout_text(&game.play(input)).ends_with(&format!("{expected}\n")));
    }
    for op in ["<", ">=", "+", "*"] {
        let invalid = source.replace("_return == 42", &format!("_return {op} 42"));
        let err =
            fabellum_cli::build::transpile(&invalid, fabellum_compiler::codegen::Flavor::Terminal)
                .unwrap_err();
        assert!(err.to_string().contains("_return"), "{err}");
    }
}
