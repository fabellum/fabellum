// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Relative `behind`/`before` placements map to simulated absolute depths:
//! the importer keeps a Ren'Py-like display list and emits the depth each
//! sprite would carry on screen.

use fabellum_import::import;

#[test]
fn plain_shows_stack_on_top_with_absolute_depths() {
    let result = import("label start:\n    show mei\n    show ken\n    show rain\n").unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        "label start:\n    show mei\n    show ken zorder 8\n    show rain zorder 16\n"
    );
}

#[test]
fn behind_places_the_sprite_below_its_target() {
    let result =
        import("label start:\n    show mei\n    show ken\n    show rain behind ken\n").unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        "label start:\n    show mei\n    show ken zorder 8\n    show rain zorder 4\n"
    );
}

#[test]
fn before_places_the_sprite_above_its_target() {
    let result =
        import("label start:\n    show mei\n    show ken\n    show rain before mei\n").unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        "label start:\n    show mei\n    show ken zorder 8\n    show rain zorder 4\n"
    );
}

#[test]
fn behind_an_absent_target_goes_to_the_bottom() {
    let result = import("label start:\n    show mei\n    show rain behind ken\n").unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        "label start:\n    show mei\n    show rain zorder -8\n"
    );
}

#[test]
fn before_an_absent_target_goes_on_top() {
    let result = import("label start:\n    show mei\n    show rain before ken\n").unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        "label start:\n    show mei\n    show rain zorder 8\n"
    );
}

#[test]
fn an_explicit_depth_anchors_later_shows_and_placements() {
    // An explicit depth can sit above the plain-show counter: the next
    // plain show still goes on top of it, and a relative placement lands
    // between the anchored sprite and its neighbour.
    let result =
        import("label start:\n    show mei zorder 100\n    show ken\n    show rain behind mei\n")
            .unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        "label start:\n    show mei zorder 100\n    show ken zorder 108\n    show rain zorder 96\n"
    );
}

#[test]
fn an_explicit_depth_wins_over_a_relative_target() {
    let result =
        import("label start:\n    show mei\n    show ken\n    show rain zorder 2 behind mei\n")
            .unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        "label start:\n    show mei\n    show ken zorder 8\n    show rain zorder 2\n"
    );
}

#[test]
fn a_zero_depth_is_omitted_like_the_runtime_default() {
    let result = import("label start:\n    show mei zorder 0\n    show ken\n").unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        "label start:\n    show mei\n    show ken zorder 8\n"
    );
}

#[test]
fn a_re_show_keeps_its_depth() {
    let result =
        import("label start:\n    show mei\n    show ken\n    show mei happy\n    show ken sad\n")
            .unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        "label start:\n    show mei\n    show ken zorder 8\n    show mei happy\n    show ken sad zorder 8\n"
    );
}

#[test]
fn scene_resets_the_stack() {
    let result =
        import("label start:\n    show mei\n    show ken\n    scene street\n    show mei happy\n")
            .unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        "label start:\n    show mei\n    show ken zorder 8\n    scene street\n    show mei happy\n"
    );
}

#[test]
fn hide_removes_a_sprite_from_the_stack() {
    let result = import(
        "label start:\n    show mei\n    show ken\n    hide mei\n    show rain behind ken\n",
    )
    .unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        "label start:\n    show mei\n    show ken zorder 8\n    hide mei\n    show rain zorder 4\n"
    );
}

#[test]
fn a_malformed_relative_target_is_dropped_with_a_warning() {
    for (keyword, message) in [
        ("behind", "`behind` dropped"),
        ("before", "`before` dropped"),
    ] {
        let source = format!("label start:\n    show mei {keyword}\n");
        let result = import(&source).unwrap();
        assert_eq!(result.script, "label start:\n    show mei\n");
        assert!(
            result.warnings.iter().any(|w| w.message.contains(message)),
            "{:?}",
            result.warnings
        );
    }
}

#[test]
fn a_standalone_with_still_attaches_after_a_depth_clause() {
    let result = import("label start:\n    show mei\n    show ken\n    with dissolve\n").unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        "label start:\n    show mei\n    show ken zorder 8 with dissolve\n"
    );
}
