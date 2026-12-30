// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Compare glyphs within one run so the test needs no golden font raster.
use super::{Frame, layers};
use fabellum_import::{ProjectFile, import_project};

pub(crate) fn script(group: &str) -> String {
    let source = match group {
        "width" => {
            r#"label start:
    "IIIIIIII"
    "WWWWWWWW"
    "IIIIIIII"
    return
"#
        }
        "size" => {
            r#"label start:
    "MMMM"
    "{size=*2}MMMM{/size}"
    "MMMM"
    return
"#
        }
        "colours" => {
            r#"label start:
    "MMMM"
    "{color=#ff0000}MM{color=#00ff00}MM{/color}MM{/color}MM"
    "MMMM"
    return
"#
        }
        _ => panic!("unknown dialogue group {group}"),
    };
    let imported = import_project(&[ProjectFile {
        name: "script.rpy".into(),
        source: source.into(),
        translations_only: false,
    }])
    .unwrap();
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    imported.script
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Ink {
    Red,
    Green,
    White,
}

fn classify([r, g, b]: [u8; 3]) -> Option<Ink> {
    match (r, g, b) {
        (190.., 0..=75, 0..=75) => Some(Ink::Red),
        (0..=75, 190.., 0..=75) => Some(Ink::Green),
        (190.., 190.., 190..) => Some(Ink::White),
        _ => None,
    }
}

#[derive(Debug, PartialEq)]
struct Line {
    width: usize,
    height: usize,
    runs: Vec<Ink>,
}

fn measure(pixel: impl Fn(usize, usize) -> [u8; 3]) -> Line {
    let mut runs = Vec::new();
    let mut left = 960;
    let mut right = 0;
    let mut top = 600;
    let mut bottom = 0;
    for x in 40..760 {
        for y in 440..550 {
            if let Some(ink) = classify(pixel(x, y)) {
                if runs.last() != Some(&ink) {
                    runs.push(ink);
                }
                left = left.min(x);
                right = x;
                top = top.min(y);
                bottom = bottom.max(y);
            }
        }
    }
    assert!(left < right && top < bottom, "no visible glyphs");
    Line {
        width: right - left + 1,
        height: bottom - top + 1,
        runs,
    }
}

pub(super) fn render(group: &str) {
    let project = layers::capture(&format!("dialogue-{group}"), &script(group));
    let frames = project.path().join("demo/frames");
    let line = |n| {
        let frame = Frame::read(&frames.join(format!("{n}.png")));
        measure(|x, y| frame.rgb(x, y))
    };
    let before = line(1);
    let sample = line(2);
    assert_eq!(before.runs, [Ink::White]);
    assert_eq!(line(3), before, "formatting leaked to the following line");
    assert!(!frames.join("4.png").exists(), "unexpected fourth wait");
    assert!(
        matches_sample(group, &before, &sample),
        "{group}: {before:?} {sample:?}"
    );
}

fn matches_sample(group: &str, before: &Line, sample: &Line) -> bool {
    // Relative tolerances allow glyph hinting and rounding. Measuring both
    // axes rejects line wrapping masquerading as a larger font.
    let doubled = |a: usize, b: usize| (a * 17..=a * 23).contains(&(b * 10));
    match group {
        "width" => sample.runs == [Ink::White] && sample.width * 2 > before.width * 3,
        "size" => {
            sample.runs == [Ink::White]
                && doubled(before.height, sample.height)
                && doubled(before.width, sample.width)
        }
        "colours" => {
            sample.runs == [Ink::Red, Ink::Green, Ink::Red, Ink::White]
                && doubled(before.width, sample.width)
        }
        _ => unreachable!(),
    }
}

#[test]
fn glyph_bounds_and_nested_colours_ignore_dark_background_and_gaps() {
    let line = measure(|x, y| match (x, y) {
        (40..=45 | 60..=65, 455..=474) => [255, 0, 0],
        (50..=55, 457..=472) => [0, 255, 0],
        (70..=75, 455..=474) => [230, 230, 230],
        _ => [20, 30, 50],
    });
    assert_eq!(
        line,
        Line {
            width: 36,
            height: 20,
            runs: vec![Ink::Red, Ink::Green, Ink::Red, Ink::White]
        }
    );
}

#[test]
fn size_probe_rejects_repeated_or_wrapped_text() {
    let line = |width, height| Line {
        width,
        height,
        runs: vec![Ink::White],
    };
    let normal = line(80, 18);
    assert!(matches_sample("size", &normal, &line(161, 35)));
    assert!(!matches_sample("size", &normal, &line(80, 36)));
    assert!(!matches_sample("size", &normal, &line(160, 18)));
    assert!(!matches_sample("width", &normal, &normal));
}
