// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{Case, file, import_project};

pub(super) fn reject(case: Case) {
    let invalid: &[(&str, &str)] = match case {
        Case::Control => return,
        Case::Composite => &[
            (
                "image broken = Composite((0, 10), (0, 0), \"red.png\")",
                "Composite",
            ),
            (
                "image broken = Composite((1, -1), (0, 0), \"red.png\")",
                "Composite",
            ),
            ("image broken = Composite((100, 100), (0, 0))", "Composite"),
            (
                "image broken = Composite((10, 10), (0,), \"a.png\")",
                "Composite",
            ),
            (
                "image broken = Composite((999999999999999999999, 100), (0, 0), \"a.png\")",
                "Composite",
            ),
        ],
        Case::Tags => &[
            ("    show ruby as", "show"),
            ("    show ruby as 123", "show"),
            ("    show ruby as one as two", "show"),
        ],
        Case::Depth => &[
            ("    show ruby zorder 2147483648", "zorder"),
            ("    show ruby zorder -2147483649", "zorder"),
            ("    show ruby zorder 2 *", "zorder"),
            ("    show ruby zorder f()", "zorder"),
        ],
        Case::Transforms => &[
            ("    show ruby at shift()", "shift"),
            ("    show ruby at shift(0.0, 1.0)", "shift"),
            ("    show ruby at shift(foo=0.0)", "shift"),
            ("    show ruby at shift(0.5, x=0.0)", "shift"),
        ],
        Case::Screens => &[
            ("    call screen choice()", "choice"),
            ("    show screen choice(1,2)", "choice"),
            ("    call screen choice(bad=1)", "choice"),
        ],
        Case::Atl => &[
            ("    linear -1.0 xalign 0.0", "linear"),
            ("    ease missing", "ease"),
            ("    function unknown_callback", "function"),
            ("    repeat -1", "repeat"),
        ],
    };
    for &(line, key) in invalid {
        let prefix = match case {
            Case::Composite => "# invalid canvas\n",
            Case::Atl => "transform test:\n",
            _ => "label start:\n    scene studio\n",
        };
        let art = match case {
            Case::Transforms => "image ruby = \"red.png\"\ntransform shift(x):\n    xalign x\n",
            Case::Screens => "screen choice(x):\n    textbutton \"A\" action Return(x)\n",
            _ => "image ruby = \"red.png\"\n",
        };
        let files = [
            file("story.rpy", format!("{prefix}{line}\n")),
            file("art.rpy", art.into()),
        ];
        let diagnostics = match import_project(&files) {
            Ok(result) => result.warnings,
            Err(errors) => errors,
        };
        assert!(
            diagnostics
                .iter()
                .any(|d| d.file.as_deref() == Some("story.rpy")
                    && d.line == prefix.lines().count() + 1
                    && d.message.contains(key)),
            "{line}: {diagnostics:?}"
        );
    }
}
