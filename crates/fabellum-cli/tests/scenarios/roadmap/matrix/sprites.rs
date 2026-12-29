// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{BLUE, Batch, GREEN, HALF, POS, RED, slots};
use std::fmt::Write as _;

pub(super) fn control() -> Batch {
    let mut b = Batch::new("reference");
    for (at, x) in POS {
        b.still(format!("show ruby at {at}"), slots(x, RED));
    }
    b
}

pub(super) fn composites() -> Batch {
    let mut b = Batch::new("composite");
    // 180x380 canvas at (390,110). The 60x100 patch can cross either edge.
    for x in [-30, 0, 60, 120, 150] {
        for y in [-50, 0, 140, 280, 330] {
            let id = b.rows.len();
            writeln!(b.declarations,
                "image pose{id} = Composite((180, 380), (0, 0), \"red.png\", ({x}, {y}), \"badge.png\")").unwrap();
            let mut pixels = vec![(375, 300, BLUE), (585, 300, BLUE)];
            for dx in [15, 45, 90, 135, 165] {
                for dy in [20, 75, 180, 300, 335] {
                    let inside = (x..x + 60).contains(&dx) && (y..y + 100).contains(&dy);
                    pixels.push((
                        usize::try_from(390 + dx).unwrap(),
                        usize::try_from(110 + dy).unwrap(),
                        if inside { GREEN } else { RED },
                    ));
                }
            }
            b.still(format!("show pose{id} at center"), pixels);
        }
    }
    for (layers, center, edge) in [
        ("(60, 140), \"badge.png\"", GREEN, BLUE),
        ("(60, 140), \"badge.png\", (0, 0), \"red.png\"", RED, RED),
        (
            "(0, 0), \"green.png\", (0, 0), \"red.png\", (60, 140), \"badge.png\"",
            GREEN,
            RED,
        ),
        ("(0, 0), Transform(\"red.png\", alpha=0.5)", HALF, HALF),
        ("(0, 0), im.Scale(\"badge.png\", 180, 380)", GREEN, GREEN),
        ("(0, 0), \"red.png\", (200, 400), \"badge.png\"", RED, RED),
        (
            "(0, 0), Composite((180, 380), (0, 0), \"green.png\")",
            GREEN,
            GREEN,
        ),
    ] {
        let id = b.rows.len();
        writeln!(
            b.declarations,
            "image pose{id} = Composite((180, 380), {layers})"
        )
        .unwrap();
        b.still(
            format!("show pose{id} at center"),
            vec![(480, 300, center), (410, 200, edge)],
        );
    }
    b
}

pub(super) fn tags() -> Batch {
    let mut b = Batch::new("aliases");
    for (first, x) in POS {
        for (second, y) in POS {
            if x == y {
                continue;
            }
            for (replace, hide) in [("a", "a"), ("a", "b"), ("b", "a"), ("b", "b")] {
                let target = if replace == "a" { first } else { second };
                let mut first_frame = slots(x, RED);
                first_frame.iter_mut().find(|p| p.0 == y).unwrap().2 = RED;
                let mut last = slots(
                    if hide == "a" { y } else { x },
                    if replace == hide { RED } else { GREEN },
                );
                last.push((350, 200, BLUE));
                b.add(
                    format!(
                        r#"show ruby as a at {first}
show ruby as b at {second}
"Together"
show jade as {replace} at {target}
hide {hide}
"After""#
                    ),
                    vec![first_frame, last],
                );
            }
        }
    }
    b
}

pub(super) fn depth() -> Batch {
    let mut b = Batch::new("depth");
    b.declarations.push_str("default level = 0\n");
    for (expr, values) in [
        ("level", [-2, 0, 3]),
        ("2 * level", [-4, 0, 6]),
        ("level + 1", [-1, 1, 4]),
        ("3 - level", [5, 3, 0]),
        ("(level + 2) * 2", [0, 4, 10]),
        ("-level", [2, 0, -3]),
        ("level * level", [4, 0, 9]),
        ("level - 1", [-3, -1, 2]),
    ] {
        for (level, z) in [-2, 0, 3].into_iter().zip(values) {
            let mut shots = Vec::new();
            for behind in [false, true] {
                let red = if behind { z >= 1 } else { z > 1 };
                shots.push(vec![(480, 300, if red { RED } else { GREEN })]);
            }
            b.add(
                format!(
                    r#"$ level = {level}
show ruby at center zorder {expr}
show jade at center zorder 1
"Value"
scene studio
show jade at center zorder 1
show ruby at center zorder {expr}
"Reverse""#
                ),
                shots,
            );
        }
    }
    b
}

pub(super) fn combined() -> Batch {
    let mut b = Batch::new("interactions");
    b.declarations.push_str(
        r#"image actor = Composite((180, 380), (0, 0), "red.png", (60, 140), "badge.png")
transform place(side):
    xalign side
    yalign 0.5
default level = 0
"#,
    );
    for (side, x) in [("0.0", 90), ("1.0", 870)] {
        for level in [-2, -1, 1, 2] {
            for reverse in [true, false] {
                for hide in ["actor_tag", "other"] {
                    let a = format!("show actor as actor_tag at place({side}) zorder 2 * level");
                    let j = format!("show ruby as other at place({side}) zorder 0");
                    let (first, last) = if reverse { (j, a) } else { (a, j) };
                    let check = |visible| {
                        vec![
                            (x, 300, if visible { GREEN } else { RED }),
                            (x, 160, RED),
                            (480, 300, BLUE),
                        ]
                    };
                    b.add(
                        format!(
                            r#"$ level = {level}
{first}
{last}
$ level = -level
"Stack"
hide {hide}
"Survivor""#
                        ),
                        vec![check(level > 0), check(hide == "other")],
                    );
                }
            }
        }
    }
    b
}
