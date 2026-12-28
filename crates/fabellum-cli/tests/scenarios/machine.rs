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
fn machine_matches_terminal_and_restores_a_menu_without_replay() {
    let story = Story::build("machine", STORY);
    let expected = [story.play("1\n"), story.play("2\n")];
    let dir = story.0.path();
    let result = run(dir, &["build", "--fsm", "demo"]);
    assert!(result.status.success(), "{}", stderr_text(&result));
    for ((input, ending), reference) in [("1\n", "friend"), ("2\n", "bye")]
        .into_iter()
        .zip(expected)
    {
        let out = story.play(input);
        assert!(stdout_text(&out).contains(ending));
        assert_eq!(out.stdout, reference.stdout);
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
    assert_eq!(send(Event::Completed),Action::Show("alice",Some("happy"),None,None,None));
    assert_eq!(send(Event::Completed),Action::Say(Some("alice"),"Hello"));
    let menu = send(Event::Advance);
    assert_eq!(menu, Action::Menu(None,&["Greet","Leave"]));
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

fn check_protocol(dir: &std::path::Path, test: &str) {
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
fn machine_rejects_unsupported_commands_without_falling_back() {
    let dir = Scratch::new("machine-unsupported");
    std::fs::write(
        dir.path().join("story.fbl"),
        "label start:\n    let seen: bool = absent(\"slot\")\n",
    )
    .unwrap();
    let result = run(dir.path(), &["run", "--fsm"]);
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
    for example in [
        include_str!("../../../../examples/hello.fbl"),
        include_str!("../../../../examples/branching.fbl"),
    ] {
        std::fs::write(&script, example).unwrap();
        let play = |choice: &str| story.play(choice).stdout;
        let build = run(&game, &["build"]);
        assert!(build.status.success(), "{}", stderr_text(&build));
        let expected = [play("1\n"), play("2\n")];
        let fsm = run(&game, &["build", "--fsm"]);
        assert!(fsm.status.success(), "{}", stderr_text(&fsm));
        assert_eq!(expected, [play("1\n"), play("2\n")]);
    }
    let trace = "    narrator \"h\"\n    show e happy\n    scene street\n".repeat(128);
    let lines = "    narrator \"next\"\n".repeat(4097);
    std::fs::write(
        &script,
        format!("label start:\n{trace}    pause 0.0\n{lines}    e \"end\"\n"),
    )
    .unwrap();
    let result = run(&game, &["run", "--fsm"]);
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
    let result = run(&game, &["run", "--fsm"]);
    assert!(result.status.success(), "{}", stderr_text(&result));
    assert!(stdout_text(&result).ends_with("done\n"));
    std::fs::write(script, "label start:\n    return\n").unwrap();
    let result = run(&game, &["build", "--fsm"]);
    assert!(result.status.success(), "{}", stderr_text(&result));
    assert!(!stderr_text(&result).contains("unreachable expression"));
}

mod control;
mod effects;
mod saves;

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
    let reference = story.play("");
    assert_eq!(stdout_text(&reference), "equal\ncalled\nreturned\n");
    std::fs::remove_file(story.0.path().join("demo/achievements.json")).unwrap();
    let result = run(story.0.path(), &["build", "--fsm", "demo"]);
    assert!(result.status.success(), "{}", stderr_text(&result));
    assert_eq!(story.play("").stdout, reference.stdout);
    check_protocol(
        story.0.path(),
        r#"
include!("../src/main.rs");

#[test]
fn suspend_once_per_query() {
    use fabellum_runtime::machine::{Action, Event, Session};
    let mut game = Session::new(Story::default());
    let mut send = |event| game.step(game.ticket(),event).unwrap();
    let key = "absent";
    assert_eq!(send(Event::Start),Action::HasSave("missing".into()));
    assert_eq!(send(Event::Answer(false)),Action::IsUnlocked(key.into()));
    assert_eq!(send(Event::Answer(false)),Action::Say(None,"equal"));
    assert_eq!(send(Event::Advance),Action::Unlock(key.into()));
    assert_eq!(send(Event::Completed),Action::IsUnlocked(key.into()));
    assert_eq!(send(Event::Answer(true)),Action::HasSave(key.into()));
    assert_eq!(send(Event::Answer(false)),Action::IsUnlocked(key.into()));
    assert_eq!(send(Event::Answer(true)),Action::Say(None,"called"));
    assert_eq!(send(Event::Advance),Action::Say(None,"returned"));
    assert_eq!(send(Event::Advance),Action::Finished);
}
"#,
    );
}
