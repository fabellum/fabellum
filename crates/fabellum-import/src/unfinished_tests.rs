// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::import;

#[test]
fn unfinished_statements_point_to_their_opening_line() {
    for start in [
        "default data = [",
        "image bg = Composite(",
        "define x = {",
        "label start:\n    $ fn(",
        "label start:\n    call scene_a(",
        "label start:\n    call screen confirm(",
        "label start:\n    \"open",
        "label start:\n    mei \"open",
        "label start:\n    $ x = 1 + \\",
    ] {
        let source = format!("# comment\n{start}\n");
        let errors = import(&source).expect_err(start);
        assert!(
            errors
                .iter()
                .any(|e| e.line == source.lines().count() && e.message.contains("unterminated")),
            "{start} {errors:?}"
        );
    }
}

#[test]
fn a_later_label_cannot_close_a_broken_expression() {
    let errors = import("label start:\n    $ x = func(\nlabel end:\n    $ y = 1)\n").unwrap_err();
    assert_eq!(errors[0].line, 2);
}

#[test]
fn explicit_continuation_does_not_consume_a_label() {
    let errors = import("label start:\n    $ x = 1 + \\\nlabel end:\n    \"final\"\n").unwrap_err();
    assert_eq!(errors[0].line, 2);
}
