// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{
    catalog::{CASES, Case},
    measure,
};
use fabellum_compiler::codegen::Flavor;
use std::{fs, path::Path, process::Command};

fn fragments(case: Case) -> (&'static str, &'static str) {
    match case {
        Case::Control => ("image ruby = \"red.png\"\n", "    show ruby at center\n"),
        Case::Composite => (
            "image mask = Composite((180, 380), (0, 0), \"red.png\", (60, 140), \"badge.png\")\n",
            "    show mask at left\n",
        ),
        Case::Depth => ("default level = 1\n", "    show ruby zorder 2 * level\n"),
        Case::Tags => ("", "    show ruby as double at right\n    hide double\n"),
        Case::Transforms => (
            "transform place(x):\n    xalign x\n",
            "    show ruby at place(0.75)\n",
        ),
        Case::Screens => (
            "screen stamp(x):\n    add \"badge.png\" xpos x ypos 40\n",
            "    show screen stamp(40)\n    hide screen stamp\n",
        ),
        Case::Atl => (
            "transform travel:\n    xalign 0.0\n    linear 1.0 xalign 1.0\n",
            "    show ruby at travel\n",
        ),
    }
}

pub(super) fn imported_game(game: &Path, binary: &Path, size: usize, large: bool) {
    let mut defs = String::new();
    let mut body = String::from("    scene studio\n");
    for case in CASES {
        if case.gaps().is_empty() {
            let (declaration, show) = fragments(case);
            defs.push_str(declaration);
            body.push_str(show);
        }
    }
    let import = |count| {
        let source = format!(
            "{defs}label start:\n{}    \"complete\"\n    return\n",
            body.repeat(count)
        );
        let result = fabellum_import::import(&source).unwrap();
        assert!(result.warnings.is_empty(), "{:?}", result.warnings.first());
        result.script
    };
    let small = import(size / 2);
    let script = import(size);
    for flavor in [Flavor::Terminal, Flavor::Graphics] {
        let bytes = |src| fabellum_cli::build::transpile(src, flavor).unwrap().len();
        let base = bytes(&small);
        let full = bytes(&script);
        eprintln!("import {flavor:?} half={base} full={full}");
        assert!(
            full <= base * 3 && full <= 16 * 1024 * 1024,
            "generated source growth {base} -> {full}"
        );
    }
    fs::write(game.join("story.fbl"), script).unwrap();
    measure(
        Command::new(env!("CARGO_BIN_EXE_fabellum"))
            .env_remove("CARGO_TARGET_DIR")
            .arg("build")
            .arg(game),
        large,
    );
    let output = Command::new(binary).current_dir(game).output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(text.lines().last(), Some("complete"));
    assert_eq!(
        text.lines()
            .filter(|l| l.starts_with("[scene: studio]"))
            .count(),
        size
    );
}
