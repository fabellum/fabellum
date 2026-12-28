// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Scene names: Ren'Py joins every word of a scene name into one image
//! key, so the importer joins them the same way `image` definitions are
//! joined — `scene bg kitchen night` resolves the definition
//! `image bg kitchen night = "…"`.

use fabellum_import::import;

#[test]
fn a_multi_word_scene_name_joins_into_one_image_key() {
    let result = import("label start:\n    scene bg kitchen night\n").expect("import");
    assert_eq!(result.script, "label start:\n    scene kitchen night\n");
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn scene_names_match_their_multi_word_definitions() {
    let result = import(
        "image bg kitchen night = \"bg/kitchen.png\"\nlabel start:\n    scene bg kitchen night\n",
    )
    .expect("import");
    assert_eq!(
        result.script,
        "image kitchen night = \"bg/kitchen.png\"\nlabel start:\n    scene kitchen night\n"
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn a_prefixed_multi_word_scene_keeps_its_clauses() {
    // `ev` is not a bg/cg prefix: the key keeps both words, and the
    // parameterized placement and transition still attach.
    let result =
        import("label start:\n    scene ev shizu_roof at Fullpan(1.0, 12.0) with dissolve\n")
            .expect("import");
    assert_eq!(
        result.script,
        "label start:\n    scene ev shizu_roof at Fullpan(1.0, 12.0) with dissolve\n"
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn a_digit_lead_scene_word_is_skipped_with_a_warning() {
    let result = import("label start:\n    scene bg 4p night\n").expect("import");
    // The skipped scene leaves the label empty, so the importer pads `pass`.
    assert_eq!(result.script, "label start:\n    pass\n");
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    assert!(result.warnings[0].message.contains("identifier"));
}

#[test]
fn a_bare_prefix_scene_is_an_error() {
    // `scene bg` alone names no image; the importer rejects it as before.
    let errors = import("label start:\n    scene bg\n").expect_err("scene needs an image");
    assert!(errors[0].message.contains("needs an image"));
}
