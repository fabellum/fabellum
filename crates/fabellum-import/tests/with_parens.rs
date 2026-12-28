// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Parameterised transitions: whitespace between the transition name and
//! its argument list (`with Dissolve (0.1)`) is still one call — Ren'Py
//! parses it that way, and the importer must carry the whole transition
//! onto the display statement instead of dropping the arguments.

use fabellum_import::import;

#[test]
fn a_standalone_with_keeps_a_spaced_parameterised_transition() {
    let result =
        import("label start:\n    scene bg kitchen\n    with Dissolve (0.1)\n").expect("import");
    assert_eq!(
        result.script,
        "label start:\n    scene kitchen with Dissolve (0.1)\n"
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn an_inline_with_keeps_a_spaced_parameterised_transition() {
    let result =
        import("label start:\n    scene bg kitchen with Dissolve (0.1)\n").expect("import");
    assert_eq!(
        result.script,
        "label start:\n    scene kitchen with Dissolve (0.1)\n"
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn a_word_after_a_spaced_transition_still_warns() {
    let result =
        import("label start:\n    scene bg kitchen\n    with Pause (1.0) junk\n").expect("import");
    assert_eq!(
        result.script,
        "label start:\n    scene kitchen with Pause (1.0)\n"
    );
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    assert!(result.warnings[0].message.contains("extra `with` details"));
}
