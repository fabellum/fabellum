// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Music fadeout: Ren'Py's `fadeout N` suffix on `stop music` and
//! `play music` maps onto the Fabellum `fadeout N` suffix (spec §8).

use fabellum_import::import;

#[test]
fn stop_music_fadeout_maps_with_its_duration() {
    let result = import("label start:\n    stop music fadeout 2.5\n").expect("import");
    assert_eq!(result.script, "label start:\n    music stop fadeout 2.5\n");
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn stop_music_fadeout_accepts_an_integer_duration() {
    let result = import("label start:\n    stop music fadeout 2\n").expect("import");
    assert_eq!(result.script, "label start:\n    music stop fadeout 2\n");
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn play_music_fadeout_crossfades_onto_the_new_track() {
    let result =
        import("label start:\n    play music \"theme.ogg\" fadeout 1.0\n").expect("import");
    assert_eq!(
        result.script,
        "label start:\n    music \"theme.ogg\" fadeout 1.0\n"
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn stop_music_without_fadeout_is_unchanged() {
    let result = import("label start:\n    stop music\n").expect("import");
    assert_eq!(result.script, "label start:\n    music stop\n");
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn a_non_literal_fadeout_duration_warns_and_stops_plainly() {
    let result = import("label start:\n    stop music fadeout fade_length\n").expect("import");
    assert_eq!(result.script, "label start:\n    music stop\n");
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    assert!(result.warnings[0].message.contains("fadeout"));
}

#[test]
fn a_malformed_play_fadeout_warns_and_keeps_the_track() {
    let result = import("label start:\n    play music \"theme.ogg\" fadeout\n").expect("import");
    assert_eq!(result.script, "label start:\n    music \"theme.ogg\"\n");
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    assert!(result.warnings[0].message.contains("fadeout"));
}

#[test]
fn stop_ambient_fadeout_still_warns_as_an_unmapped_channel() {
    let result = import("label start:\n    stop ambient fadeout 1.0\n").expect("import");
    assert_eq!(result.script, "label start:\n    pass\n");
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    assert!(result.warnings[0].message.contains("ambient"));
}
