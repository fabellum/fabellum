// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{BLUE, Batch, GREEN, HALF, RED, slots};
use std::fmt::Write as _;

pub(super) fn transforms() -> Batch {
    let mut b = Batch::new("parameters");
    b.declarations.push_str(
        r"transform slide(x, y=0.5):
    xalign x
    yalign y
transform tint(a=1.0):
    alpha a
",
    );
    for (arg, x) in [("0.0", 90), ("0.25", 285), ("0.75", 675), ("1.0", 870)] {
        for (opacity, color) in [("0.0", BLUE), ("0.5", HALF), ("1.0", RED), ("", RED)] {
            for keyword in [true, false] {
                let chain = if keyword {
                    format!("tint({opacity}), slide(y=0.0, x={arg})")
                } else {
                    format!("slide({arg}), tint({opacity})")
                };
                let mut pixels = vec![
                    (x, 250, color),
                    (480, 250, BLUE),
                    (x, 60, if keyword { color } else { BLUE }),
                    (x, 420, if keyword { BLUE } else { color }),
                ];
                if color == BLUE {
                    pixels.push((480, 300, BLUE));
                }
                b.still(format!("show ruby at {chain}"), pixels);
            }
        }
    }
    b
}

pub(super) fn travel() -> Batch {
    let mut b = Batch::new("interpolation");
    // Authored samples. Ease uses the cosine curve; the edge probes
    // distinguish quarter-time easing from linear motion even for wide art.
    for (warp, centers) in [
        ("linear", [90, 285, 480, 675, 870]),
        ("ease", [90, 204, 480, 756, 870]),
    ] {
        for reverse in [true, false] {
            let (start, end) = if reverse {
                ("1.0", "0.0")
            } else {
                ("0.0", "1.0")
            };
            for inline in [true, false] {
                for (time, center) in ["0.001", "0.25", "0.5", "0.75", "1.0"]
                    .into_iter()
                    .zip(centers)
                {
                    let id = b.rows.len();
                    let block = format!(
                        "    subpixel True\n    xalign {start}\n    {warp} 1.0 xalign {end}"
                    );
                    let show = if inline {
                        format!("show ruby:\n{block}")
                    } else {
                        writeln!(b.declarations, "transform move{id}:\n{block}").unwrap();
                        format!("show ruby at move{id}")
                    };
                    let x = if reverse { 960 - center } else { center };
                    let mut pixels = vec![(x, 250, RED), (x - 65, 250, RED), (x + 65, 250, RED)];
                    if x > 120 {
                        pixels.push((x - 115, 250, BLUE));
                    }
                    if x < 840 {
                        pixels.push((x + 115, 250, BLUE));
                    }
                    b.add(format!("{show}\npause {time}"), vec![pixels]);
                }
            }
        }
    }
    b
}

pub(super) fn events() -> Batch {
    let mut b = Batch::new("timelines");
    b.declarations.push_str(
        r"transform cycle:
    xalign 0.0
    linear 1.0 xalign 1.0
    linear 1.0 xalign 0.0
    repeat
transform together:
    parallel:
        xalign 0.0
        linear 1.0 xalign 1.0
    parallel:
        alpha 0.0
        linear 1.0 alpha 1.0
transform appear:
    on show:
        xalign 0.0
        linear 1.0 xalign 1.0
",
    );
    for (time, x) in [
        ("0.5", 480),
        ("1.0", 870),
        ("1.5", 480),
        ("2.0", 90),
        ("2.5", 480),
        ("3.0", 870),
        ("4.0", 90),
        ("6.5", 480),
    ] {
        b.add(
            format!("show ruby at cycle\npause {time}"),
            vec![slots(x, RED)],
        );
    }
    for (time, x, color) in [
        ("0.001", 90, BLUE),
        ("0.5", 480, HALF),
        ("1.0", 870, RED),
        ("2.0", 870, RED),
    ] {
        b.add(
            format!("show ruby at together\npause {time}"),
            vec![slots(x, color)],
        );
        b.add(
            format!("show jade at appear\npause {time}"),
            vec![slots(x, GREEN)],
        );
    }
    for (dx, dy, x, y) in [
        (-200, -100, 280, 200),
        (200, -100, 680, 200),
        (-200, 100, 280, 400),
        (200, 100, 680, 400),
    ] {
        b.add(
            format!(
                r"show ruby:
    xcenter 0.5
    ycenter 0.5
    xoffset {dx}
    yoffset {dy}
pause 0.5"
            ),
            vec![vec![
                (x, y, RED),
                (480, 300, BLUE),
                (x, if dy > 0 { 110 } else { 420 }, BLUE),
            ]],
        );
    }
    b
}
