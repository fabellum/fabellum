// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{Command, Scratch, Story, run, stderr_text, stdout_text};

const CONTROL: &str = r#"let name = "a"
let ready = false
let score: float = 1
let i = 0
label start:
    while i < 1500:
        i += 1
        if i < 1499:
            continue
        score += 1.5
        break
    name = name + "b"
    name += "c"
    ready = not false and name == "abc"
    if ready and score == 2.5 and i == 1499:
        narrator "loop ok"
    label again:
        i += 1
        if i < 1501:
            jump again
        narrator "nested"
    menu routes:
        "repeat":
            jump routes
        "finish":
            narrator "done"
    return
"#;

const CALLS: &str = r#"let total = 0
label start:
    call outer(7)
    if total == 2:
        narrator "after"
    return
label outer(x):
    call inner(42)
    if x == 7:
        total += 1
        narrator "outer"
label inner(x, text = "foo"):
    narrator "checkpoint"
    if x == 42 and text == "foo":
        total += 1
        narrator "inner"
    return
"#;

#[test]
fn native_control_flow_and_frames() {
    let story = Story(Scratch::new("fsm-control"));
    let dir = story.0.path().join("demo");
    std::fs::create_dir(&dir).unwrap();
    let build = |src: &str| {
        std::fs::write(dir.join("story.fbl"), src).unwrap();
        let out = run(&dir, &["build"]);
        assert!(out.status.success(), "{}", stderr_text(&out));
        assert!(
            !stderr_text(&out).contains("unnecessary parentheses"),
            "{}",
            stderr_text(&out)
        );
    };
    build(CONTROL);
    let output = stdout_text(&story.play("1\n2\n"));
    assert!(output.starts_with("loop ok\nnested\n"), "{output}");
    assert_eq!(output.matches("repeat").count(), 2);
    assert!(output.ends_with("done\n"), "{output}");
    build(
        r#"label start:
    call pair("a", "b", 1)
    return
label pair(a, b, step = 0):
    if step:
        call pair(b, a, 0)
    if a == "b" and b == "a":
        narrator "swapped"
    elif a == "a" and b == "b":
        narrator "original"
"#,
    );
    assert_eq!(stdout_text(&story.play("")), "swapped\noriginal\n");
    build(CALLS);
    assert_eq!(
        stdout_text(&story.play("")),
        "checkpoint\ninner\nouter\nafter\n"
    );
    let project = dir.join(".fabellum/build");
    std::fs::create_dir_all(project.join("tests")).unwrap();
    std::fs::write(
        project.join("tests/resume.rs"),
        r#"
include!("../src/main.rs");
#[test]
fn nested_resume(){
    use fabellum_runtime::machine::{Action,Event,Session};
    let mut game=Session::new(Story::default());
    assert_eq!(game.step(game.ticket(),Event::Start),Ok(Action::Say(None,"checkpoint")));
    let checkpoint=game.snapshot();
    for _ in 0..2 {
        for line in ["inner","outer","after"] {
            assert_eq!(game.step(game.ticket(),Event::Advance),Ok(Action::Say(None,line)));
        }
        assert_eq!(game.step(game.ticket(),Event::Advance),Ok(Action::Finished));
        game.restore(&checkpoint);
    }
}
"#,
    )
    .unwrap();
    let tests = Command::new("cargo")
        .current_dir(project)
        .args(["test", "--target-dir", "target", "--test", "resume"])
        .output()
        .unwrap();
    assert!(
        tests.status.success(),
        "{}{}",
        stderr_text(&tests),
        stdout_text(&tests)
    );
    build(
        "label start:\n    call count(3)\n    return\nlabel count(n = 0):\n    if n > 0:\n        call count(n - 1)\n    if n == 3:\n        narrator \"restored\"\n",
    );
    assert_eq!(stdout_text(&story.play("")), "restored\n");
    build("label start:\n    call start\n");
    let failure = Command::new(
        dir.join(".fabellum/build/target/debug/demo")
            .with_extension(std::env::consts::EXE_EXTENSION),
    )
    .output()
    .unwrap();
    assert!(!failure.status.success());
    assert!(
        stderr_text(&failure).contains("CallDepth"),
        "{}",
        stderr_text(&failure)
    );
}

#[test]
fn builtin_slot_query_cannot_be_shadowed() {
    let dir = Scratch::new("builtin-slot");
    let source = "label start:\n    if not has_save(\"missing\"):\n        narrator \"empty\"\n    return\nlabel has_save:\n    return\n";
    std::fs::write(dir.path().join("story.fbl"), source).unwrap();
    let out = run(dir.path(), &["run"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    assert!(stdout_text(&out).contains("empty"));
}

#[test]
fn diagnostics_keep_physical_lines_across_generated_pages() {
    let dir = Scratch::new("fsm-line");
    let file = dir.path().join("story.fbl");
    let before = "    count += 1\n".repeat(300);
    let after = "    count += 1\n".repeat(300);
    for command in ["count /= 0", "let seen: bool = absent(\"slot\")"] {
        std::fs::write(&file,format!("let count = 0\nlabel start:\n{before}\n    # skipped\n    if true:\n        {command}\n{after}")).unwrap();
        let out = run(dir.path(), &["run"]);
        assert!(!out.status.success());
        if command == "count /= 0" {
            assert!(
                stderr_text(&out).contains("DivisionByZero"),
                "{}",
                stderr_text(&out)
            );
        }
        assert!(
            stderr_text(&out).contains("story.fbl:306"),
            "{}",
            stderr_text(&out)
        );
    }
}

#[test]
fn null_comparisons_evaluate_operands_but_logical_operators_short_circuit() {
    let story = Story::build(
        "null-evaluation",
        r#"label start:
    let x: null = null
    if x or (1 / 0 == null):
        narrator "skipped"
    if null != has_save("missing") and null != (1 / 0):
        narrator "unreachable"
"#,
    );
    let result = story.play_raw("");
    assert!(!result.status.success());
    assert_eq!(stdout_text(&result), "skipped\n");
    assert!(stderr_text(&result).contains("DivisionByZero"));
}
