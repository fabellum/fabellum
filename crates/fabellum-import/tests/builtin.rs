// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Ren'Py's built-in off-screen placements (`offscreenleft`,
//! `offscreenright`) hoist as static transforms with off-edge geometry:
//! the sprite's screen-facing edge sits exactly on the screen edge, so
//! the sprite is fully hidden just outside the window, ready to slide
//! in. `offscreenleft` anchors the sprite's right edge (`xanchor 1`) at
//! `xpos 0`; `offscreenright` anchors the left edge (`xanchor 0`) at
//! `xpos 1`.

use fabellum_import::import;

#[test]
fn offscreenleft_hoists_the_right_edge_at_the_left_screen_edge() {
    let result = import("label start:\n    show mei at offscreenleft\n").expect("import");
    assert_eq!(
        result.script,
        "transform offscreenleft:\n    xanchor 1\n    xpos 0\n    yalign 0.5\n\
         label start:\n    show mei at offscreenleft\n"
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn offscreenright_hoists_the_left_edge_at_the_right_screen_edge() {
    let result = import("label start:\n    show mei at offscreenright\n").expect("import");
    assert_eq!(
        result.script,
        "transform offscreenright:\n    xanchor 0\n    xpos 1\n    yalign 0.5\n\
         label start:\n    show mei at offscreenright\n"
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn a_scene_at_an_offscreen_placement_maps_like_a_show() {
    let result = import("label start:\n    scene bg room at offscreenright\n").expect("import");
    assert_eq!(
        result.script,
        "transform offscreenright:\n    xanchor 0\n    xpos 1\n    yalign 0.5\n\
         label start:\n    scene room at offscreenright\n"
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn two_references_hoist_one_definition() {
    let result =
        import("label start:\n    show mei at offscreenleft\n    show ken at offscreenleft\n")
            .expect("import");
    assert_eq!(
        result.script,
        "transform offscreenleft:\n    xanchor 1\n    xpos 0\n    yalign 0.5\n\
         label start:\n    show mei at offscreenleft\n    show ken at offscreenleft zorder 8\n"
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}
