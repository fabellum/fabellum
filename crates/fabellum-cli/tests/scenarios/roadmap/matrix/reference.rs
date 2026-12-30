// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Ren'Py reference probes. These intentionally distinguish bottom alignment
//! from truecenter. Legacy Fabellum fixture coordinates remain unchanged.
use super::{BLUE, Batch, GREEN, RED};

pub(crate) fn check_generation(name: &str) {
    batch(name).verify();
}

pub(crate) fn batch(name: &str) -> Batch {
    let mut b = Batch::new("reference_pixels");
    let middle = |color| vec![(480, 300, color)];
    match name {
        "alignment" => {
            for (at, x) in [
                ("left", 90),
                ("center", 480),
                ("right", 870),
                ("truecenter", 480),
            ] {
                b.still(
                    format!("show ruby at {at}"),
                    vec![
                        (x, 160, if at == "truecenter" { RED } else { BLUE }),
                        (x, 300, RED),
                    ],
                );
            }
        }
        "layered" => {
            b.declarations.push_str(
                r#"layeredimage actor:
    group outfit:
        attribute red default:
            "red.png"
        attribute green:
            "green.png"
"#,
            );
            b.add(
                "show actor at truecenter\n\"Default\"\nshow actor green\n\"Changed\"".into(),
                vec![middle(RED), middle(GREEN)],
            );
        }
        "behind" => {
            for (a, bottom, color, under) in
                [("ruby", "jade", RED, GREEN), ("jade", "ruby", GREEN, RED)]
            {
                b.add(format!("show {a} at truecenter\nshow {bottom} at truecenter behind {a}\n\"Both\"\nhide {a}\n\"Under\""),vec![middle(color),middle(under)]);
            }
        }
        "expression" => {
            b.declarations.push_str("default selected = \"red.png\"\n");
            b.add("show expression selected as actor at truecenter\n\"First\"\n$ selected = \"green.png\"\nshow expression selected as actor at truecenter\n\"Second\"\nhide actor\n\"Gone\"".into(),vec![middle(RED),middle(GREEN),middle(BLUE)]);
        }
        "attributes" => {
            b.declarations.push_str(
                "image actor coat happy = \"red.png\"\nimage actor coat sad = \"green.png\"\n",
            );
            b.add(
                "show actor coat happy at truecenter\n\"Happy\"\nshow actor sad\n\"Sad\"".into(),
                vec![middle(RED), middle(GREEN)],
            );
        }
        "screen_refresh" => {
            b.declarations.push_str("default lit = True\nscreen lamp():\n    if lit:\n        add \"badge.png\" xpos 40 ypos 40\n");
            b.add(
                "show screen lamp\n\"Lit\"\n$ lit = False\n\"Dark\"\n$ lit = True\n\"Again\""
                    .into(),
                vec![
                    vec![(70, 80, GREEN)],
                    vec![(70, 80, BLUE)],
                    vec![(70, 80, GREEN)],
                ],
            );
        }
        "screen_order" => {
            b.declarations.push_str("screen high():\n    zorder 10\n    add \"badge.png\"\nscreen low():\n    zorder 1\n    add \"red.png\"\n");
            b.add(
                "show screen high\nshow screen low\n\"Both\"\nhide screen high\n\"Lower\"".into(),
                vec![vec![(30, 40, GREEN), (100, 40, RED)], vec![(30, 40, RED)]],
            );
        }
        _ => return super::stage::batch(name),
    }
    b
}

/// Check sample coverage even for pending groups on hosts without Xvfb.
pub(crate) fn validate_samples(name: &str) -> usize {
    let mut total = 0;
    for row in batch(name).rows {
        let waits = row
            .body
            .lines()
            .filter(|line| line.starts_with('"') || line.starts_with("pause "))
            .count();
        assert_eq!(row.frames.len(), waits, "{name}: {}", row.name);
        for frame in row.frames {
            let mut seen = std::collections::HashSet::new();
            assert!(!frame.is_empty(), "{name}: {}", row.name);
            for (x, y, _) in frame {
                assert!(
                    x < 960 && y < 450 && seen.insert((x, y)),
                    "{name}: {} ({x},{y})",
                    row.name
                );
            }
        }
        total += waits;
    }
    assert!((1..=64).contains(&total), "{name}: {total}");
    total
}
