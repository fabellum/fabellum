// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! One compiled game per scenario, fresh process per playthrough.

mod conformance;
mod machine;
mod parity;
pub(super) mod roadmap;
#[cfg(feature = "e2e")]
mod sdk_suite;
use super::{Scratch, run, stderr_text, stdout_text};
use std::io::Write;
use std::process::{Command, Output, Stdio};

struct Story(Scratch);

impl Story {
    fn build(tag: &str, source: &str) -> Self {
        let project = Scratch::new(tag);
        let demo = project.path().join("demo");
        std::fs::create_dir_all(demo.join("saves")).unwrap();
        std::fs::write(demo.join("story.fbl"), source).unwrap();
        let built = run(project.path(), &["build", "demo"]);
        assert!(built.status.success(), "{}", stderr_text(&built));
        Self(project)
    }

    fn play_raw(&self, input: &str) -> Output {
        let game = self.0.path().join("demo");
        let binary = game
            .join(".fabellum/build/target/debug/demo")
            .with_extension(std::env::consts::EXE_EXTENSION);
        let mut child = Command::new(binary)
            .current_dir(game)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start terminal game");
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }

    fn play(&self, input: &str) -> Output {
        let result = self.play_raw(input);
        assert!(result.status.success(), "{}", stderr_text(&result));
        result
    }
}

#[test]
fn invalid_input_reprompts_and_eof_never_picks_a_branch() {
    let story = Story::build(
        "reprompt",
        r#"label start:
    menu:
        "Left":
            narrator "Went left"
        "Right":
            narrator "Went right"
    pause
    narrator "Finished"
"#,
    );
    let output = stdout_text(&story.play("garbage\n0\n3\n2\n\n"));
    assert_eq!(output.matches("Enter a number").count(), 3, "{output}");
    assert!(output.contains("Went right"), "{output}");
    assert!(!output.contains("Went left"), "{output}");
    assert!(output.ends_with("Finished\n"), "{output}");
    let eof = stdout_text(&story.play(""));
    assert!(!eof.contains("Went"), "{eof}");
    assert!(!eof.contains("Finished"), "{eof}");
    let paused = stdout_text(&story.play("1\n"));
    assert!(paused.contains("Went left"), "{paused}");
    assert!(!paused.contains("Finished"), "{paused}");
}

#[test]
fn missing_and_truncated_saves_keep_the_current_story_alive() {
    let story = Story::build(
        "bad-slots",
        r#"label start:
    let state = 17
    load "broken"
    if state == 17:
        narrator "Still playing"
"#,
    );
    let saves = story.0.path().join("demo/saves");
    std::fs::create_dir_all(saves.join("fsm")).unwrap();
    let slot = super::slot_path(story.0.path(), "broken");
    for content in [
        None,
        Some("{"),
        Some(r#"{"variables":{"state":0}}"#),
        // A slot whose label the story never dispatches: the load must be
        // refused before it touches the story state, not silently end the game.
        Some(r#"{"label":"nowhere","variables":{"state":99}}"#),
    ] {
        if let Some(text) = content {
            std::fs::write(&slot, text).unwrap();
        }
        let result = story.play("");
        assert_eq!(stdout_text(&result).trim(), "Still playing");
        assert!(
            stderr_text(&result).contains("broken"),
            "{}",
            stderr_text(&result)
        );
    }
}

#[test]
fn project_import_skips_duplicate_labels_and_preserves_output_on_failure() {
    let project = Scratch::new("translation-tree");
    let dir = project.path();
    let game = dir.join("story/game");
    std::fs::create_dir_all(game.join("tl/fr")).unwrap();
    std::fs::write(
        game.join("tl/fr/duplicate.rpy"),
        "label start:\n    \"translated\"\n",
    )
    .unwrap();
    std::fs::write(
        game.join("original.rpy"),
        "label start:\n    \"original\"\n",
    )
    .unwrap();
    let imported = run(dir, &["import", "story"]);
    assert!(imported.status.success(), "{}", stderr_text(&imported));
    let output = dir.join("story.fbl");
    let good = std::fs::read_to_string(&output).unwrap();
    assert_eq!(good, "label start:\n    narrator \"original\"\n");
    std::fs::write(game.join("broken.rpy"), "label broken\n").unwrap();
    let failed = run(dir, &["import", "story"]);
    assert!(!failed.status.success());
    assert!(
        stderr_text(&failed).contains("broken.rpy"),
        "{}",
        stderr_text(&failed)
    );
    assert_eq!(std::fs::read_to_string(&output).unwrap(), good);
    // With only tl/ left, importing must not overwrite a playable story.
    std::fs::remove_file(game.join("original.rpy")).unwrap();
    std::fs::remove_file(game.join("broken.rpy")).unwrap();
    assert!(!run(dir, &["import", "story"]).status.success());
    assert_eq!(std::fs::read_to_string(output).unwrap(), good);
}

#[test]
fn two_saved_choices_resume_without_reprompting() {
    let story = Story::build(
        "two-picks",
        r#"label start:
    if has_save("mid"):
        load "mid"
    jump chapter
label chapter:
    menu:
        "Left":
            return
        "Right":
            pass
    menu:
        "Stay":
            pass
        "Leave":
            return
    narrator "Just here"
    save "mid"
    narrator "The end"
"#,
    );
    let run = story.play("2\n1\n");
    assert!(stderr_text(&run).contains("saved mid"));
    let first = stdout_text(&run);
    assert!(first.ends_with("Just here\nThe end\n"), "{first}");
    let resumed = story.play("");
    assert!(stderr_text(&resumed).contains("loaded mid"));
    assert_eq!(stdout_text(&resumed), "The end\n");
}

#[test]
fn mixed_dialogue_keeps_quotes_unicode_and_literal_backslashes() {
    let story = Story::build(
        "escaped-lines",
        r#"label start:
    narrator "Он сказал: \"да\""
    mei "雪と🌙"
    narrator "C:\\novels\\night"
    narrator "a\tb\nc"
"#,
    );
    assert_eq!(
        stdout_text(&story.play("")),
        "Он сказал: \"да\"\nmei: 雪と🌙\nC:\\novels\\night\na\tb\nc\n"
    );
}

#[test]
fn a_failed_build_does_not_run_the_previous_binary() {
    let story = Story::build("stale-bin", "label start:\n    narrator \"OLD OUTPUT\"\n");
    std::fs::write(
        story.0.path().join("demo/story.fbl"),
        "label start:\n    jump missing\n",
    )
    .unwrap();
    let failure = run(story.0.path(), &["run", "demo"]);
    assert!(!failure.status.success());
    assert!(stderr_text(&failure).contains("missing"));
    assert!(!stdout_text(&failure).contains("OLD OUTPUT"));
}

#[test]
fn truncated_multilingual_input_returns_a_result_at_each_character_boundary() {
    use fabellum_cli::build::transpile;
    use fabellum_compiler::codegen::Flavor;

    let source = r#"screen route():
    vbox:
        text _("Куда?")
        textbutton _("Дальше") action Jump("end")
label start:
    "雪と🌙"
    call screen route()
label end:
    "Привет, \"мир\""
"#;
    let imported = fabellum_import::import(source).unwrap();
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    for flavor in [Flavor::Terminal, Flavor::Graphics] {
        transpile(&imported.script, flavor).expect("complete story");
        for (index, _) in imported.script.char_indices() {
            // An editor can hand the compiler any incomplete prefix. Both
            // diagnostics and successful compilation are valid outcomes.
            let _ = transpile(&imported.script[..index], flavor);
        }
    }
    for (index, _) in source.char_indices() {
        let _ = fabellum_import::import(&source[..index]);
    }
}

fn expect_build_error(tag: &str, source: &str, diagnostic: &str) {
    let project = Scratch::new(tag);
    std::fs::write(project.path().join("story.fbl"), source).unwrap();
    let result = run(project.path(), &["build"]);
    assert_eq!(result.status.code(), Some(1), "{}", stderr_text(&result));
    assert!(
        stderr_text(&result).contains(diagnostic),
        "{}",
        stderr_text(&result)
    );
}

#[test]
fn rejects_excessive_nesting_without_aborting() {
    for expr in [
        format!("{}1{}", "(".repeat(5000), ")".repeat(5000)),
        format!("{}1", "-".repeat(100_000)),
        format!("{}true", "not ".repeat(20_000)),
        format!("{}1", "1 + ".repeat(20_000)),
        format!("{}1{}", "f(".repeat(5000), ")".repeat(5000)),
    ] {
        expect_build_error(
            "deep-expression",
            &format!("label start:\n    let x = {expr}\n"),
            "nesting limit",
        );
    }
    let mut blocks = String::from("label start:\n");
    for i in 1..=512 {
        blocks.push_str(&"    ".repeat(i));
        blocks.push_str("if true:\n");
    }
    blocks.push_str(&"    ".repeat(513));
    blocks.push_str("return\n");
    expect_build_error("deep-blocks", &blocks, "nesting limit");
}

#[test]
fn rejects_unrepresentable_pause_before_cargo() {
    for value in ["1e999", "1e30"] {
        expect_build_error(
            "pause-overflow",
            &format!("label start:\n    pause {value}\n"),
            "pause duration",
        );
    }
}

#[test]
fn invalid_fadeins_are_rejected_before_codegen() {
    for channel in ["music", "ambient"] {
        for suffix in [
            "stop fadein 1",
            "\"x\" fadein",
            "\"x\" fadein -1",
            "\"x\" fadein 1e20",
            "\"x\" fadein 1 fadein 2",
        ] {
            expect_build_error(
                "bad-fadein",
                &format!("label start:\n    {channel} {suffix}\n"),
                "fadein",
            );
        }
    }
}

#[test]
fn oversized_fades_are_rejected_before_codegen() {
    for channel in ["music", "ambient"] {
        for duration in ["1e999", "1e40"] {
            expect_build_error(
                "fade-range",
                &format!("label start:\n    {channel} stop fadeout {duration}\n"),
                "fadeout duration",
            );
        }
    }
}

#[test]
fn default_build_uses_native_slots() {
    let story = Story::build("slot-format", "label start:\n    save \"a\"\n    return\n");
    story.play("");
    let saves = story.0.path().join("demo/saves");
    assert!(saves.join("fsm/61.json").is_file());
    assert!(!saves.join("a.json").exists());
}

#[test]
fn save_inside_selected_branch_resumes_without_repeating_the_menu() {
    let story = Story::build(
        "branch-save",
        r#"label start:
    menu:
        "New":
            music "theme.ogg"
            scene office
            show mei annoyed
            save "auto"
            narrator "back"
        "Load":
            load "auto"
"#,
    );
    let first = story.play("1\n");
    let loaded = story.play("2\n");
    assert_eq!(stdout_text(&loaded), stdout_text(&first));
    assert!(stdout_text(&loaded).contains("back"));
    assert!(!stderr_text(&loaded).contains("saved auto"));
}

#[test]
fn loading_before_a_menu_preserves_dialogue_and_accepts_a_new_choice() {
    let story = Story::build(
        "menu_save",
        r#"label start:
    if has_save("menu_save"):
        load "menu_save"
    jump question
label question:
    if not has_save("menu_save"):
        save "menu_save"
    narrator "Did you bring the package?"
    menu:
        "Hand it over":
            narrator "Thanks"
        "Deflect":
            narrator "Suit yourself"
    narrator "the end"
"#,
    );
    let first = story.play("1\n");
    assert!(stderr_text(&first).contains("saved menu_save"));
    assert!(stdout_text(&first).contains("Thanks"));
    let loaded = story.play("2\n");
    assert!(stderr_text(&loaded).contains("loaded menu_save"));
    assert!(!stderr_text(&loaded).contains("saved menu_save"));
    assert_eq!(
        stdout_text(&loaded),
        "Did you bring the package?\n1. Hand it over\n2. Deflect\n> Suit yourself\nthe end\n"
    );
}

#[test]
fn overlay_fixture_reaches_the_saved_label_only_after_an_actual_load() {
    let source = super::graphics::overlay_story("overlay");
    let story = Story::build("overlay-restart", &source);
    let first = story.play("");
    assert!(stderr_text(&first).contains("saved 1"));
    let loaded = story.play("2\n");
    assert!(stderr_text(&loaded).contains("loaded 1"));
    assert!(stdout_text(&loaded).contains("Two."));
    assert!(!stderr_text(&loaded).contains("saved past"));
    let back = story.play("1\n");
    assert!(!stdout_text(&back).contains("Two."));
    assert!(stderr_text(&back).contains("saved past"));
}

#[test]
fn project_plays_localized_strings_without_executing_translation_scripts() {
    let project = Scratch::new("tl-strings");
    let dir = project.path();
    let game = dir.join("source/game");
    std::fs::create_dir_all(game.join("tl/ru/nested")).unwrap();
    std::fs::create_dir_all(game.join("tl/fr")).unwrap();
    std::fs::create_dir(dir.join("demo")).unwrap();
    std::fs::write(
        game.join("script.rpy"),
        r#"label start:
    language ru
    "Hello"
    "Bye"
    language fr
    "Hello"
    return
"#,
    )
    .unwrap();
    std::fs::write(
        game.join("tl/ru/a.rpy"),
        r#"label start:
    "duplicate"
translate ru strings:
    old "Hello"
    new "Здравствуй"
    old "Bye"
    new "Пока"
translate ru start_deadbeef:
    "unmapped"
"#,
    )
    .unwrap();
    std::fs::write(
        game.join("tl/ru/nested/b.rpy"),
        r#"translate ru strings:
    old "Hello"
    new "Привет"
"#,
    )
    .unwrap();
    std::fs::write(
        game.join("tl/fr/strings.rpy"),
        r#"translate fr strings:
    old "Hello"
    new "Bonjour"
"#,
    )
    .unwrap();
    for source in ["source", "source/game"] {
        let out = run(dir, &["import", source, "demo/story.fbl"]);
        assert!(out.status.success(), "{}", stderr_text(&out));
        let script = std::fs::read_to_string(dir.join("demo/story.fbl")).unwrap();
        assert_eq!(script.matches("table ru:").count(), 1, "{script}");
        assert_eq!(script.matches("label start:").count(), 1, "{script}");
        assert!(!script.contains("duplicate") && !script.contains("unmapped"));
        let warnings = stderr_text(&out);
        assert!(
            warnings.contains("a.rpy:1:") && warnings.contains("a.rpy:9:"),
            "{warnings}"
        );
    }
    let out = run(dir, &["run", "demo"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    assert_eq!(stdout_text(&out), "Привет\nПока\nBonjour\n");
}

#[test]
fn an_unfinished_expression_cannot_overwrite_a_story_with_its_prefix() {
    let project = Scratch::new("unfinished-import");
    let dir = project.path();
    std::fs::create_dir(dir.join("game")).unwrap();
    let output = dir.join("story.fbl");
    std::fs::write(&output, "previous").unwrap();
    for broken in [
        "$ x = func(\"oops",
        "call screen confirm(",
        "mei \"oops",
        "\"\"\"oops",
    ] {
        let source = format!(
            "# first\nlabel start:\n    {broken}\n    \"after\"\nlabel end:\n    \"last\"\n"
        );
        std::fs::write(dir.join("game/source.rpy"), source).unwrap();
        for input in ["game/source.rpy", "game"] {
            let out = run(dir, &["import", input, "story.fbl"]);
            let error = stderr_text(&out);
            assert!(!out.status.success(), "{broken}: {error}");
            let location = if input == "game" {
                "source.rpy:3:"
            } else {
                "line 3:"
            };
            assert!(
                error.contains(location) && error.contains("unterminated"),
                "{error}"
            );
            assert_eq!(std::fs::read_to_string(&output).unwrap(), "previous");
        }
    }
}

#[test]
fn carriage_return_story_plays_and_reports_the_original_line() {
    let story = Story::build(
        "cr-story",
        "label start:\r    # comment\r    narrator \"first\"\r    narrator \"second\"\r\n    let n = 1\r    n /= 0\r",
    );
    let result = story.play_raw("");
    assert_eq!(stdout_text(&result), "first\nsecond\n");
    assert!(!result.status.success());
    assert!(
        stderr_text(&result).contains("story.fbl:6"),
        "{}",
        stderr_text(&result)
    );
}

#[test]
fn imported_continuations_keep_the_speaker_and_decode_text() {
    let dir = Scratch::new("extend");
    std::fs::write(
        dir.path().join("story.rpy"),
        r#"label start:
    mei "Hi"
    extend ' "friend"'
    extend "!"
    "Привет"
    extend "\N{SPACE}мир"
    "{b}[name]{/b}\b\f\v"
"#,
    )
    .unwrap();
    let imported = run(dir.path(), &["import", "story.rpy"]);
    assert!(imported.status.success(), "{}", stderr_text(&imported));
    let out = run(dir.path(), &["run"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    assert_eq!(
        stdout_text(&out),
        "mei: Hi \"friend\"!\nПривет мир\n{b}[name]{/b}\u{8}\u{c}\u{b}\n"
    );
    let notes = stderr_text(&imported);
    assert!(
        notes.contains("line 7:") && notes.contains("markup") && notes.contains("interpolation"),
        "{notes}"
    );
}
