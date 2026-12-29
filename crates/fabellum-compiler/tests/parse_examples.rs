// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! End-to-end tests: the example games parse into the expected programs.

use fabellum_compiler::ast::{AssignOp, BinOp, Branch, Choice, Expr, Statement};
use fabellum_compiler::lexer::tokenize;
use fabellum_compiler::parser::parse;
use std::path::Path;

/// Parses `relative` (a path under the repository root) into a program.
fn parse_example(relative: &str) -> Vec<Statement> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source = std::fs::read_to_string(root.join(relative))
        .unwrap_or_else(|e| panic!("cannot read {relative}: {e}"));
    let tokens = tokenize(&source).unwrap_or_else(|e| panic!("lex error in {relative}: {e}"));
    parse(&tokens).unwrap_or_else(|e| panic!("parse error in {relative}: {e}"))
}

/// Returns the body of the top-level `name` label.
fn label_body(program: &[Statement], name: &str) -> Vec<Statement> {
    program
        .iter()
        .find_map(|statement| match statement {
            Statement::Label {
                name: found, body, ..
            } if found == name => Some(body.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no label `{name}`"))
}

/// Returns the top-level label names, in order.
fn label_names(program: &[Statement]) -> Vec<&str> {
    program
        .iter()
        .map(|statement| match statement {
            Statement::Label { name, .. } => name.as_str(),
            other => panic!("unexpected top-level statement: {other:?}"),
        })
        .collect()
}

#[test]
fn hello_example_has_four_labels() {
    let program = parse_example("examples/hello.fbl");
    assert_eq!(label_names(&program), ["start", "ask", "silent", "end"]);
}

#[test]
fn show_with_zorder_parses() {
    let source = "
label test:
    show mei happy zorder 100
";
    let tokens = tokenize(source).expect("lex error");
    let program = parse(&tokens).expect("parse error");
    let body = label_body(&program, "test");
    assert_eq!(body.len(), 1);
    match &body[0] {
        Statement::Show {
            character,
            tag,
            expression,
            transform,
            with,
            zorder,
        } => {
            assert_eq!(character, "mei");
            assert_eq!(tag.as_deref(), None);
            assert_eq!(expression.as_deref(), Some("happy"));
            assert_eq!(transform.as_deref(), None);
            assert_eq!(with.as_deref(), None);
            assert_eq!(*zorder, Some(100));
        }
        other => panic!("expected Show, got {other:?}"),
    }
}

#[test]
fn show_with_tag_parses() {
    let source = "
label test:
    show ruby happy as first at left
";
    let tokens = tokenize(source).expect("lex error");
    let program = parse(&tokens).expect("parse error");
    let body = label_body(&program, "test");
    assert_eq!(body.len(), 1);
    match &body[0] {
        Statement::Show {
            character,
            tag,
            expression,
            transform,
            with,
            zorder,
        } => {
            assert_eq!(character, "ruby");
            assert_eq!(tag.as_deref(), Some("first"));
            assert_eq!(expression.as_deref(), Some("happy"));
            assert_eq!(transform.as_deref(), Some("left"));
            assert_eq!(*with, None);
            assert_eq!(*zorder, None);
        }
        other => panic!("expected Show, got {other:?}"),
    }
}

#[test]
fn tag_may_precede_the_expression() {
    let source = "
label test:
    show ruby as first happy
";
    let tokens = tokenize(source).expect("lex error");
    let program = parse(&tokens).expect("parse error");
    let body = label_body(&program, "test");
    assert_eq!(body.len(), 1);
    match &body[0] {
        Statement::Show {
            character,
            tag,
            expression,
            ..
        } => {
            assert_eq!(character, "ruby");
            assert_eq!(tag.as_deref(), Some("first"));
            assert_eq!(expression.as_deref(), Some("happy"));
        }
        other => panic!("expected Show, got {other:?}"),
    }
}

#[test]
fn show_takes_at_most_one_tag() {
    let source = "
label test:
    show ruby as one as two
";
    let tokens = tokenize(source).expect("lex error");
    let error = parse(&tokens).expect_err("a second `as` must be rejected");
    assert!(error.message.contains("at most one"), "{error}");
}

#[test]
fn show_rejects_a_missing_tag() {
    let source = "
label test:
    show ruby as
";
    let tokens = tokenize(source).expect("lex error");
    let error = parse(&tokens).expect_err("`as` needs a tag name");
    assert!(error.message.contains("tag"), "{error}");
}

#[test]
fn hello_start_label_is_complete() {
    let program = parse_example("examples/hello.fbl");
    assert_eq!(
        label_body(&program, "start"),
        vec![
            Statement::Scene {
                image: "room".into(),
                at: None,
                with: Some("fade".into()),
            },
            Statement::Narrator {
                text: "You wake up in a quiet room.".into(),
            },
            Statement::Show {
                character: "mei".into(),
                tag: None,
                expression: Some("neutral".into()),
                transform: None,
                with: None,
                zorder: None,
            },
            Statement::Say {
                speaker: "mei".into(),
                text: "You're awake.".into(),
            },
            Statement::Menu {
                label: None,
                caption: None,
                say: None,
                choices: vec![
                    Choice {
                        prompt: "Ask her name.".into(),
                        condition: None,
                        body: vec![Statement::Jump {
                            label: "ask".into(),
                        }],
                    },
                    Choice {
                        prompt: "Stay silent.".into(),
                        condition: None,
                        body: vec![Statement::Jump {
                            label: "silent".into(),
                        }],
                    },
                ],
            },
        ]
    );
}

#[test]
fn branching_example_has_four_labels() {
    let program = parse_example("examples/branching.fbl");
    assert_eq!(
        label_names(&program),
        ["start", "letter", "noise", "verdict"]
    );
}

#[test]
fn branching_menu_adjusts_trust() {
    let program = parse_example("examples/branching.fbl");
    let start = label_body(&program, "start");
    assert_eq!(
        start[0],
        Statement::Scene {
            image: "study".into(),
            at: Some("dusk".into()),
            with: Some("fade".into()),
        }
    );
    assert_eq!(
        start[2],
        Statement::Let {
            name: "trust".into(),
            ty: None,
            value: Expr::Int(0),
        }
    );
    let menu = match start.last() {
        Some(Statement::Menu { choices, .. }) => choices,
        other => panic!("expected a menu last, got {other:?}"),
    };
    assert_eq!(menu.len(), 2);
    assert_eq!(menu[0].prompt, "Open the letter.");
    assert_eq!(
        menu[0].body,
        vec![
            Statement::Assign {
                name: "trust".into(),
                op: AssignOp::Add,
                value: Expr::Int(1),
            },
            Statement::Jump {
                label: "letter".into(),
            },
        ]
    );
    assert_eq!(menu[1].prompt, "Ask about the noise.");
    assert_eq!(
        menu[1].body,
        vec![
            Statement::Assign {
                name: "trust".into(),
                op: AssignOp::Sub,
                value: Expr::Int(1),
            },
            Statement::Jump {
                label: "noise".into(),
            },
        ]
    );
}

#[test]
fn branching_verdict_uses_if_else() {
    let program = parse_example("examples/branching.fbl");
    assert_eq!(
        label_body(&program, "verdict"),
        vec![
            Statement::If {
                branches: vec![Branch {
                    condition: Expr::Binary {
                        op: BinOp::Gt,
                        left: Box::new(Expr::Var("trust".into())),
                        right: Box::new(Expr::Int(0)),
                    },
                    body: vec![Statement::Say {
                        speaker: "mei".into(),
                        text: "I trust you.".into(),
                    }],
                }],
                else_body: Some(vec![Statement::Say {
                    speaker: "mei".into(),
                    text: "Something feels off.".into(),
                }]),
            },
            Statement::Narrator {
                text: "To be continued...".into(),
            },
        ]
    );
}
