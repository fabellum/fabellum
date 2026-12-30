// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{Scratch, Story, run, stderr_text, stdout_text};
use std::process::Command;

const STORY: &str = r#"let trust = 0
label start:
    scene street
    show alice happy
    alice "Hello"
    menu:
        "Greet":
            trust += 1
            jump good
        "Leave":
            jump bad
label good:
    if trust == 1:
        narrator "friend"
    else:
        narrator "wrong"
label bad:
    narrator "bye"
"#;

#[test]
fn both_choices_and_menu_restoration() {
    let story = Story::build("machine", STORY);
    let dir = story.0.path();
    for (input, ending) in [("1\n", "friend"), ("2\n", "bye")] {
        assert!(stdout_text(&story.play(input)).ends_with(&format!("{ending}\n")));
    }

    // Exercise the generated story without the terminal or a window.
    check_protocol(
        dir,
        r#"
include!("../src/main.rs");

#[test]
fn restore() {
    use fabellum_runtime::machine::{Action, Event, Session};
    let mut game = Session::new(Story::default());
    let mut send = |event| game.step(game.ticket(),event).unwrap();
    assert_eq!(send(Event::Start),Action::Scene("street",None,None));
    assert_eq!(send(Event::Completed),Action::Show("alice",None,Some("happy"),None,None,None));
    assert_eq!(send(Event::Completed),Action::Say(Some("alice"),"Hello"));
    let menu = send(Event::Advance);
    assert_eq!(menu, Action::Menu(None,vec!["Greet","Leave"]));
    let saved = game.snapshot();
    let ticket = game.ticket();
    assert!(game.step(ticket,Event::Choice(2)).is_err());
    assert!(game.step(ticket,Event::Advance).is_err());
    let friend = Action::Say(None,"friend");
    assert_eq!(game.step(ticket,Event::Choice(0)),Ok(friend.clone()));
    game.restore(&saved);
    assert_eq!(game.pending(),Some(menu));
    assert!(game.step(ticket,Event::Choice(0)).is_err());
    assert_eq!(game.step(game.ticket(),Event::Choice(0)),Ok(friend.clone()));
    game.restore(&saved);
    assert_eq!(game.step(game.ticket(),Event::Choice(1)),Ok(Action::Say(None,"bye")));
    assert_eq!(game.step(game.ticket(),Event::Advance),Ok(Action::Finished));
    assert!(game.step(game.ticket(),Event::Advance).is_err());
}
"#,
    );
}

pub(super) fn check_protocol(dir: &std::path::Path, test: &str) {
    let project = dir.join("demo/.fabellum/build");
    std::fs::create_dir(project.join("tests")).unwrap();
    std::fs::write(project.join("tests/snapshot.rs"), test).unwrap();
    let tested = Command::new("cargo")
        .current_dir(project)
        .args(["test", "--target-dir", "target", "--test", "snapshot"])
        .output()
        .unwrap();
    assert!(
        tested.status.success(),
        "{}{}",
        stderr_text(&tested),
        stdout_text(&tested)
    );
}

#[test]
fn conditional_menu_choices_filter_and_reevaluate_on_redisplay() {
    let story = Story::build(
        "cond-menu",
        r#"let trust = 0
label start:
    menu ask:
        "Raise" if trust <= 5:
            trust += 10
            jump ask
        "Enough" if trust > 5:
            narrator "high"
            return
        "Stop":
            narrator "stopped"
            return
"#,
    );
    // trust=0 shows ["Raise","Stop"]; picking 1 raises trust to 10 and
    // re-displays, now ["Enough","Stop"], so index 0 is a different choice.
    let out = stdout_text(&story.play("1\n1\n"));
    assert!(out.ends_with("high\n"), "{out}");
    assert!(!out.contains("stopped"), "{out}");
    assert_eq!(out.matches("1. Raise").count(), 1, "{out}");
    assert_eq!(out.matches("1. Enough").count(), 1, "{out}");
}

#[test]
fn conditional_menu_is_skipped_when_no_choice_is_available() {
    let story = Story::build(
        "cond-skip",
        r#"label start:
    menu:
        "A" if false:
            narrator "a"
        "B" if false:
            narrator "b"
    narrator "skipped"
"#,
    );
    let out = stdout_text(&story.play(""));
    assert_eq!(out, "skipped\n", "{out}");
}

#[test]
fn conditional_menu_say_menuitem_shows_before_a_skipped_menu() {
    let story = Story::build(
        "cond-skip-say",
        r#"label start:
    menu:
        mei "consider"
        "A" if false:
            narrator "a"
        "B" if false:
            narrator "b"
    narrator "skipped"
"#,
    );
    // The say menuitem runs ahead of the availability check, so it is shown
    // even though every condition is false and the menu is skipped.
    let out = stdout_text(&story.play(""));
    assert!(out.contains("consider"), "{out}");
    assert!(out.ends_with("skipped\n"), "{out}");
    assert!(!out.contains("a\n") && !out.contains("b\n"), "{out}");
}

#[test]
fn conditional_menu_protocol_maps_filtered_choices_and_restores() {
    let story = Story::build(
        "cond-protocol",
        r#"label start:
    menu:
        "Yes" if has_save("yes"):
            narrator "yes"
        "No":
            narrator "no"
    narrator "end"
"#,
    );
    check_protocol(
        story.0.path(),
        r#"
include!("../src/main.rs");
use fabellum_runtime::machine::Session;

#[test]
fn invalid_menu_snapshots_are_rejected() {
    use fabellum_runtime::machine::Story as _;
    let mut story = Story::default();
    story.transition(Event::Start).unwrap();
    story.transition(Event::Answer(true)).unwrap();
    let site = story.site();
    for invalid in [vec![1,1], vec![1,0], vec![], vec![2]] {
        story.menu_avail = invalid;
        assert!(story.state_cue(site).is_none());
    }
}

#[test]
fn a_false_query_filters_the_choice_and_maps_indices() {
    use fabellum_runtime::machine::{Action,Event};
    let mut game = Session::new(Story::default());
    // The condition queries has_save("yes"); the session answers it.
    assert_eq!(
        game.step(game.ticket(),Event::Start),
        Ok(Action::HasSave(String::from("yes")))
    );
    let menu = game.step(game.ticket(),Event::Answer(false)).unwrap();
    // Only the unconditional choice remains; its index is 0 in the menu.
    assert_eq!(menu,Action::Menu(None,vec!["No"]));
    let ticket = game.ticket();
    // Index 1 is out of range for the filtered list.
    assert!(game.step(ticket,Event::Choice(1)).is_err());
    let saved = game.snapshot();
    game.restore(&saved);
    assert_eq!(game.pending(),Some(menu));
    assert_eq!(game.step(game.ticket(),Event::Choice(0)),Ok(Action::Say(None,"no")));
}

#[test]
fn a_true_query_keeps_both_choices_in_declaration_order() {
    use fabellum_runtime::machine::{Action,Event};
    let mut game = Session::new(Story::default());
    game.step(game.ticket(),Event::Start).unwrap();
    let menu = game.step(game.ticket(),Event::Answer(true)).unwrap();
    assert_eq!(menu,Action::Menu(None,vec!["Yes","No"]));
    assert_eq!(game.step(game.ticket(),Event::Choice(0)),Ok(Action::Say(None,"yes")));
}
"#,
    );
}

#[test]
fn unsupported_calls_report_a_build_error() {
    let dir = Scratch::new("machine-unsupported");
    std::fs::write(
        dir.path().join("story.fbl"),
        "label start:\n    let seen: bool = absent(\"slot\")\n",
    )
    .unwrap();
    let result = run(dir.path(), &["run"]);
    assert_eq!(result.status.code(), Some(1));
    assert!(
        stderr_text(&result).contains("unsupported"),
        "{}",
        stderr_text(&result)
    );
}

#[test]
fn machine_runs_examples_and_long_cross_page_traces() {
    let story = Story(Scratch::new("fsm-trace"));
    let dir = &story.0;
    let game = dir.path().join("demo");
    std::fs::create_dir(&game).unwrap();
    let script = game.join("story.fbl");
    for (example, endings) in [
        (
            include_str!("../../../../examples/hello.fbl"),
            ["She smiles but says nothing.", "The silence grows heavy."],
        ),
        (
            include_str!("../../../../examples/branching.fbl"),
            ["I trust you.", "Something feels off."],
        ),
    ] {
        std::fs::write(&script, example).unwrap();
        let build = run(&game, &["build"]);
        assert!(build.status.success(), "{}", stderr_text(&build));
        for (input, ending) in ["1\n", "2\n"].into_iter().zip(endings) {
            let output = stdout_text(&story.play(input));
            assert!(
                output.contains(ending) && output.ends_with("To be continued...\n"),
                "{output}"
            );
        }
    }
    let trace = "    narrator \"h\"\n    show e happy\n    scene street\n".repeat(128);
    let lines = "    narrator \"next\"\n".repeat(4097);
    std::fs::write(
        &script,
        format!("label start:\n{trace}    pause 0.0\n{lines}    e \"end\"\n"),
    )
    .unwrap();
    let result = run(&game, &["run"]);
    assert!(result.status.success(), "{}", stderr_text(&result));
    assert!(!stderr_text(&result).contains("unreachable expression"));
    let expected = "h\n[show e (happy)]\n[scene: street]\n".repeat(128)
        + "next\n".repeat(4097).as_str()
        + "e: end\n";
    assert!(stdout_text(&result).ends_with(&expected));
    let adds = "    count += 1\n".repeat(1030);
    std::fs::write(
        &script,
        format!(
            "let count = 0\nlabel start:\n{adds}    if count == 1030:\n        narrator \"done\"\n"
        ),
    )
    .unwrap();
    let result = run(&game, &["run"]);
    assert!(result.status.success(), "{}", stderr_text(&result));
    assert!(stdout_text(&result).ends_with("done\n"));
    std::fs::write(script, "label start:\n    return\n").unwrap();
    let result = run(&game, &["build"]);
    assert!(result.status.success(), "{}", stderr_text(&result));
    assert!(!stderr_text(&result).contains("unreachable expression"));
}

mod control;
mod effects;
pub(super) mod saves;

#[test]
fn machine_queries_are_boolean_values() {
    let source = r#"label start:
    let key = "absent"
    let seen: bool = has_save("missing")
    if seen == is_unlocked("absent"):
        narrator "equal"
    $ unlock(key)
    let unlocked = is_unlocked(key) or has_save("skip")
    call check(has_save(key), is_unlocked(key))
    if unlocked:
        narrator "returned"
    return
label check(saved, earned):
    if not saved and earned:
        narrator "called"
    return
"#;
    let story = Story::build("query-values", source);
    let output = story.play("");
    assert_eq!(stdout_text(&output), "equal\ncalled\nreturned\n");
}
