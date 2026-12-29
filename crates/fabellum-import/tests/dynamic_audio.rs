// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Dynamic audio names: a Ren'Py variable set in a `python:` block maps
//! onto a Fabellum computed name (spec §4.11) and is declared as a
//! phantom `let`, the same way an undeclared condition read is.

use fabellum_import::import;

#[test]
fn play_music_with_a_variable_name_maps_with_a_phantom_declaration() {
    let result = import("label start:\n    play music theme\n").expect("import");
    assert_eq!(
        result.script,
        "let theme = \"\"\nlabel start:\n    music theme\n"
    );
    assert!(
        result
            .warnings
            .iter()
            .any(|w| w.message.contains("never introduced")),
        "{:?}",
        result.warnings
    );
}

#[test]
fn play_ambient_with_a_variable_name_and_fadeout_maps() {
    let result = import("label start:\n    play ambient crowd_bg fadeout 2.0\n").expect("import");
    assert_eq!(
        result.script,
        "let crowd_bg = \"\"\nlabel start:\n    ambient crowd_bg fadeout 2.0\n"
    );
}

#[test]
fn play_sound_with_a_variable_name_maps() {
    let result = import("label start:\n    play sound hit\n").expect("import");
    assert_eq!(
        result.script,
        "let hit = \"\"\nlabel start:\n    sound hit\n"
    );
}

#[test]
fn a_declared_track_variable_is_not_a_phantom() {
    let result =
        import("label start:\n    $ theme = \"a.ogg\"\n    play music theme\n").expect("import");
    assert_eq!(
        result.script,
        "label start:\n    let theme = \"a.ogg\"\n    music theme\n"
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn a_python_expression_audio_name_still_warns() {
    let result = import("label start:\n    play music audio.theme\n").expect("import");
    assert_eq!(result.script, "label start:\n    pass\n");
    assert!(
        result
            .warnings
            .iter()
            .any(|w| w.message.contains("Fabellum expression")),
        "{:?}",
        result.warnings
    );
}
