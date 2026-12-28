// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Ambient channel: Ren'Py's looping `play ambient` / `stop ambient`
//! statements map onto the Fabellum ambient channel (spec §8).

use fabellum_import::import;

#[test]
fn stop_ambient_fadeout_maps_with_its_duration() {
    let result = import("label start:\n    stop ambient fadeout 2.5\n").expect("import");
    assert_eq!(
        result.script,
        "label start:\n    ambient stop fadeout 2.5\n"
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn stop_ambient_without_fadeout_is_unchanged() {
    let result = import("label start:\n    stop ambient\n").expect("import");
    assert_eq!(result.script, "label start:\n    ambient stop\n");
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn play_ambient_with_a_literal_path_maps() {
    let result = import("label start:\n    play ambient \"crowd.ogg\"\n").expect("import");
    assert_eq!(result.script, "label start:\n    ambient \"crowd.ogg\"\n");
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn play_ambient_fadeout_crossfades_onto_the_new_track() {
    let result =
        import("label start:\n    play ambient \"crowd.ogg\" fadeout 1.0\n").expect("import");
    assert_eq!(
        result.script,
        "label start:\n    ambient \"crowd.ogg\" fadeout 1.0\n"
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn play_ambient_with_a_dynamic_name_warns_and_maps_nothing() {
    let result = import("label start:\n    play ambient crowd_bg\n").expect("import");
    assert_eq!(result.script, "label start:\n    pass\n");
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    assert!(result.warnings[0].message.contains("dynamic"));
}

#[test]
fn play_ambient_fadein_drops_with_an_extra_details_warning() {
    let result =
        import("label start:\n    play ambient \"crowd.ogg\" fadein 1.0\n").expect("import");
    assert_eq!(result.script, "label start:\n    ambient \"crowd.ogg\"\n");
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    assert!(result.warnings[0].message.contains("extra"));
}
