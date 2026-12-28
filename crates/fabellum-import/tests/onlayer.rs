// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! `onlayer` maps to depth bands: master stays on the base stack,
//! screens and transient rise by one band each, and an unknown layer
//! name rises above all known ones with a single warning per name.

use fabellum_import::import;

#[test]
fn an_onlayer_master_show_maps_without_a_band() {
    let result = import("label start:\n    show mei onlayer master\n").expect("import");
    assert_eq!(result.script, "label start:\n    show mei\n");
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn an_onlayer_screens_show_rises_above_the_master_stack() {
    let result =
        import("label start:\n    show mei\n    show ken onlayer screens\n    show rain\n")
            .expect("import");
    assert_eq!(
        result.script,
        "label start:\n    show mei\n    show ken zorder 1000008\n    show rain zorder 16\n"
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn an_onlayer_transient_show_rises_above_screens() {
    let result =
        import("label start:\n    show mei onlayer screens\n    show ken onlayer transient\n")
            .expect("import");
    assert_eq!(
        result.script,
        "label start:\n    show mei zorder 1000000\n    show ken zorder 2000008\n"
    );
}

#[test]
fn an_unknown_layer_warns_once_and_rises_above_transient() {
    let result = import("label start:\n    show mei onlayer front\n    show ken onlayer front\n")
        .expect("import");
    assert_eq!(
        result.script,
        "label start:\n    show mei zorder 3000000\n    show ken zorder 3000008\n"
    );
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    assert!(result.warnings[0].message.contains("front"));
}

#[test]
fn layers_keep_their_own_show_order() {
    let result = import(
        "label start:\n    show mei onlayer screens\n    show ken\n    show rain onlayer screens\n",
    )
    .expect("import");
    assert_eq!(
        result.script,
        "label start:\n    show mei zorder 1000000\n    show ken zorder 8\n    show rain zorder 1000016\n"
    );
}

#[test]
fn an_explicit_zorder_is_banded_with_its_layer() {
    let result = import("label start:\n    show mei zorder 5 onlayer screens\n").expect("import");
    assert_eq!(result.script, "label start:\n    show mei zorder 1000005\n");
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn behind_stays_within_the_banded_layer() {
    let result = import(
        "label start:\n    show mei onlayer screens\n    show ken onlayer screens behind mei\n",
    )
    .expect("import");
    assert_eq!(
        result.script,
        "label start:\n    show mei zorder 1000000\n    show ken zorder 999996\n"
    );
}

#[test]
fn a_hide_with_onlayer_removes_the_sprite_without_a_warning() {
    let result = import(
        "label start:\n    show mei onlayer screens\n    hide mei onlayer master\n    show ken\n",
    )
    .expect("import");
    assert_eq!(
        result.script,
        "label start:\n    show mei zorder 1000000\n    hide mei\n    show ken zorder 8\n"
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn a_malformed_onlayer_target_is_dropped_with_a_warning() {
    for clause in ["show mei onlayer", "show mei onlayer 5"] {
        let result = import(&format!("label start:\n    {clause}\n")).expect("import");
        assert_eq!(result.script, "label start:\n    show mei\n", "{clause}");
        assert_eq!(result.warnings.len(), 1, "{clause}: {:?}", result.warnings);
        assert!(result.warnings[0].message.contains("`onlayer` dropped"));
    }
}

#[test]
fn a_placed_show_keeps_its_layer_band() {
    let result = import("label start:\n    show mei at left onlayer screens\n").expect("import");
    assert_eq!(
        result.script,
        "transform left:\n    xalign 0\n    yalign 0.5\nlabel start:\n    show mei at left zorder 1000000\n"
    );
}

#[test]
fn a_transition_still_attaches_after_an_onlayer_show() {
    let result =
        import("label start:\n    show mei onlayer screens with dissolve\n").expect("import");
    assert_eq!(
        result.script,
        "label start:\n    show mei with dissolve zorder 1000000\n"
    );
}

#[test]
fn scene_resets_the_layer_bands() {
    let result = import(
        "label start:\n    show mei onlayer screens\n    scene street\n    show ken onlayer screens\n",
    )
    .expect("import");
    assert_eq!(
        result.script,
        "label start:\n    show mei zorder 1000000\n    scene street\n    show ken zorder 1000000\n"
    );
}
