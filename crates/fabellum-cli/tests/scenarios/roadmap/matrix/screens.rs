// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{BLUE, Batch, GREEN, Story, project, stdout_text};
use std::fmt::Write as _;

pub(super) fn badges() -> Batch {
    let mut b = Batch::new("overlays");
    b.declarations
        .push_str("screen stamp(x, y=40):\n    add \"badge.png\" xpos x ypos y\n");
    for x in [0, 80, 440, 900] {
        for y in [40, 160, 300] {
            let args = if y == 40 {
                x.to_string()
            } else {
                format!("y={y}, x={x}")
            };
            let pixels = |c| {
                vec![
                    (x + 25, y + 40, c),
                    (x + 55, y + 95, c),
                    (x + 25, y - 15, BLUE),
                ]
            };
            b.add(
                format!("show screen stamp({args})\n\"Visible\"\nhide screen stamp\n\"Hidden\""),
                vec![pixels(GREEN), pixels(BLUE)],
            );
        }
    }
    b
}

// All eight visibility masks, every visible route and the unconditional
// fallback. One playthrough per value type rather than per selection.
fn routes(values: [&str; 4]) -> (String, String, Vec<(Vec<String>, String)>) {
    let mut story = String::from("label start:\n");
    let mut input = String::new();
    let mut checks = Vec::new();
    for mask in 0..8 {
        let flags = [1, 2, 4].map(|bit| if mask & bit == 0 { "False" } else { "True" });
        let visible: Vec<_> = (0..4).filter(|i| *i == 3 || mask & (1 << i) != 0).collect();
        for (index, &selected) in visible.iter().enumerate() {
            let marker = format!("ACCEPT_{mask}_{selected}!");
            writeln!(
                story,
                r#"    call screen routes({}, {})
    if _return == {}:
        "{marker}"
    else:
        "REJECT!""#,
                flags.join(", "),
                values.join(", "),
                values[selected]
            )
            .unwrap();
            writeln!(input, "{}", index + 1).unwrap();
            let labels = visible
                .iter()
                .enumerate()
                .map(|(i, id)| format!("{}. Route{id}", i + 1))
                .collect();
            checks.push((labels, marker));
        }
    }
    story.push_str("    return\n");
    (story, input, checks)
}

const ROUTES: &str = r#"screen routes(a, b, c, first, second, third, fallback):
    vbox:
        if a:
            textbutton "Route0" action Return(first)
        if b:
            textbutton "Route1" action Return(second)
        if c:
            textbutton "Route2" action Return(third)
        textbutton "Route3" action Return(fallback)
"#;

pub(super) fn branches() {
    for (tag, values) in [
        ("numbers", ["0", "-1", "42", "999"]),
        ("strings", ["\"\"", "\"二\"", "\"вход\"", "\"exit\""]),
        ("computed", ["2 + 3", "3 * 4", "8 - 1", "(2 + 7) * 2"]),
    ] {
        let (source, input, checks) = routes(values);
        let script = project(ROUTES.into(), source);
        let game = Story::build(tag, &script);
        let text = stdout_text(&game.play(&input));
        assert!(
            !text.contains("REJECT!") && !text.contains("Enter a number"),
            "{text}"
        );
        let mut rest = text.as_str();
        for (labels, marker) in checks {
            let (menu, tail) = rest
                .split_once(&marker)
                .unwrap_or_else(|| panic!("{marker} missing in {rest}"));
            let options: Vec<_> = menu
                .lines()
                .filter(|l| l.contains("Route"))
                .map(str::trim)
                .collect();
            assert_eq!(options, labels, "{marker}");
            rest = tail;
        }
        assert!(!rest.contains("Route") && !rest.contains("ACCEPT_"));
    }
}

#[test]
fn route_oracle_covers_all_visible_choices() {
    let (_, input, checks) = routes(["1", "2", "3", "4"]);
    assert_eq!(checks.len(), 20);
    assert_eq!(input.lines().count(), 20);
    assert_eq!(checks[0].0, ["1. Route3"]);
    assert_eq!(
        checks[19].0,
        ["1. Route0", "2. Route1", "3. Route2", "4. Route3"]
    );
}

// Exercise exactly the same renderer contract as a native conditional menu.
// A different branch after rollback must see the old parameter and state.
pub(super) fn restore() {
    let script = project(
        r#"screen options(low):
    vbox:
        if low:
            textbutton "Low" action Return(10)
        if not low:
            textbutton "High" action Return(20)
        textbutton "Any" action Return(0)
"#
        .into(),
        r#"default trust = 0
label start:
    "before"
    call screen options(trust < 5)
    $ trust += 10
    if _return == 10 and trust == 10:
        "raised"
    elif _return == 0:
        "any"
    else:
        "wrong"
    "done"
    return
"#
        .into(),
    );
    let story = Story::build("routes-restore", &script);
    crate::scenarios::machine::saves::run_ui(
        &story,
        include_str!("../../machine/condmenu.rs.txt"),
        1,
    );
}

fn navigation(declaration: &str, call: &str, tag: &str) {
    let source = format!(
        r#"label start:
    "Begin"
    {call}
    "Resumed"
    return
label visit:
    "Visited"
    return
label leave:
    "Departed"
    return
"#
    );
    let game = Story::build(tag, &project(declaration.into(), source));
    for (input, expected) in [
        ("1\n", "Visited\nResumed\n"),
        ("2\n", "Departed\n"),
        ("3\n", "Resumed\n"),
    ] {
        let text = stdout_text(&game.play(input));
        assert_eq!(
            text,
            format!("Begin\n1. Visit\n2. Leave\n3. Stay\n> {expected}")
        );
    }
}

#[test]
fn static_actions_cross_files() {
    navigation(
        r#"screen nav():
    textbutton "Visit" action Call("visit")
    textbutton "Leave" action Jump("leave")
    textbutton "Stay" action Return()
"#,
        "call screen nav()",
        "static-nav",
    );
}

pub(super) fn dynamic_actions() {
    navigation(
        r#"screen nav(target, exit_label="leave"):
    textbutton "Visit" action Call(target)
    textbutton "Leave" action Jump(exit_label)
    textbutton "Stay" action Return()
"#,
        "call screen nav(\"visit\")",
        "dynamic-nav",
    );
}
