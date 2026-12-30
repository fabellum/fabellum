// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>


macro_rules! branch {
    ($(#[$attr:meta])* $name:ident, $defs:literal, $steps:literal, $condition:literal $(,)?) => {
        example!($(#[$attr])* $name,
            concat!("label start:\n", $steps, "    if ", $condition,
                ":\n        \"matched\"\n    else:\n        \"wrong\"\n    return\n"),
            $defs, "" => "matched\n");
    };
}
