// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use fabellum_import::import;

#[test]
fn show_keeps_signed_depth_with_placement_and_transition() {
    let source =
        "label start:\n    show mei happy zorder -2 at left with fade\n    show ken zorder 100\n";
    let result = import(source).unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert!(
        result
            .script
            .ends_with("    show mei happy at left with fade zorder -2\n    show ken zorder 100\n"),
        "{}",
        result.script
    );
}

#[test]
fn unsupported_depth_still_warns_and_keeps_the_sprite() {
    for value in ["depth", "2147483648", "1 + 2", ""] {
        let source = format!("label start:\n    show mei zorder {value}\n");
        let result = import(&source).unwrap();
        assert_eq!(result.script, "label start:\n    show mei\n");
        assert!(result.warnings.iter().any(|w| w.message.contains("zorder")));
    }
}
