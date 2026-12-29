// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use fabellum_import::import;

#[test]
fn show_carries_the_tag_clause() {
    let source = "label start:\n    show ruby happy as first at left\n";
    let result = import(source).unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert!(
        result
            .script
            .ends_with("    show ruby happy as first at left\n"),
        "{}",
        result.script
    );
}

#[test]
fn tagged_instances_stack_by_tag() {
    let source = "label start:\n    show ruby as a\n    show ruby as b\n    show ruby as a\n";
    let result = import(source).unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    // Each tag is its own display list entry: `b` stacks above `a`, and the
    // re-show of `a` keeps its original depth instead of `b`'s.
    assert!(
        result
            .script
            .ends_with("    show ruby as a\n    show ruby as b zorder 8\n    show ruby as a\n"),
        "{}",
        result.script
    );
}

#[test]
fn hide_removes_the_tag() {
    let source = "label start:\n    show ruby as first\n    hide first\n";
    let result = import(source).unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert!(
        result
            .script
            .ends_with("    show ruby as first\n    hide first\n"),
        "{}",
        result.script
    );
}

#[test]
fn invalid_tag_forms_skip_the_statement() {
    for line in [
        "show ruby as",
        "show ruby as 123",
        "show ruby as one as two",
    ] {
        let source = format!("label start:\n    {line}\n");
        let result = import(&source).unwrap();
        // The skipped statement leaves the block empty, so the backfill
        // inserts `pass`; the `show` line itself must not survive.
        assert_eq!(
            result.script, "label start:\n    pass\n",
            "{line}: {}",
            result.script
        );
        assert!(
            result.warnings.iter().any(|w| w.message.contains("show")),
            "{line}: {:?}",
            result.warnings
        );
    }
}
