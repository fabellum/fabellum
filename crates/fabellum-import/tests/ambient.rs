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
fn play_ambient_with_a_variable_name_maps_as_a_computed_name() {
    let result = import("label start:\n    play ambient crowd_bg\n").expect("import");
    assert_eq!(
        result.script,
        "let crowd_bg = \"\"\nlabel start:\n    ambient crowd_bg\n"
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
fn looping_channels_keep_both_fades_in_either_order() {
    for channel in ["ambient", "music"] {
        for fades in ["fadein 0", "fadein 1.5 fadeout 2", "fadeout 3 fadein 1"] {
            let line = format!("{channel} \"rain.ogg\" {fades}");
            let result = import(&format!("label start:\n    play {line}\n")).unwrap();
            assert_eq!(result.script, format!("label start:\n    {line}\n"));
            assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        }
    }
}

#[test]
fn invalid_fadein_warns_and_preserves_a_valid_fadeout() {
    for bad in ["-1", "delay", "1e40"] {
        let result = import(&format!(
            "label start:\n    play music \"rain.ogg\" fadein {bad} fadeout 2\n"
        ))
        .unwrap();
        assert_eq!(
            result.script,
            "label start:\n    music \"rain.ogg\" fadeout 2\n"
        );
        assert_eq!(result.warnings.len(), 1);
        assert!(result.warnings[0].message.contains("fadein"));
    }
}
