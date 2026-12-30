// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{Command, Frame, build, graphics_project, stderr_text, write_png};
use crate::scenarios::roadmap::{CASES, Case, matrix};

const RED: [u8; 3] = [220, 40, 30];
const GREEN: [u8; 3] = [20, 200, 80];
const BLUE: [u8; 3] = [80, 120, 200];

#[test]
#[ignore = "virtual display: cargo test --features e2e"]
fn imported_stories_render_as_authored() {
    // Each group starts a fresh game. Report all failures on the same display
    // so a broken composite cannot mask screen or sprite regressions.
    let mut failures = Vec::new();
    for case in CASES {
        if case.gaps().is_empty() && std::panic::catch_unwind(|| render_case(case)).is_err() {
            failures.push(format!("{case:?}"));
        }
    }
    if matrix::mixed_ready()
        && std::panic::catch_unwind(|| render_batch(&matrix::combined())).is_err()
    {
        failures.push("interactions".into());
    }
    assert!(failures.is_empty(), "failed pixel groups {failures:?}");
}

pub(super) fn render_case(case: Case) {
    render(case);
    for batch in matrix::batches(case) {
        render_batch(&batch);
    }
}

fn render(case: Case) {
    eprintln!("checking {case:?}");
    let project = graphics_project(&format!("import-{case:?}"));
    let game = project.path().join("demo");
    let frames = game.join("frames");
    std::fs::create_dir(&frames).unwrap();
    assets(&game);
    std::fs::write(game.join("story.fbl"), case.script()).unwrap();
    let output = Command::new(build(project.path()))
        .current_dir(game)
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_FRAMES", &frames)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_text(&output));
    eprintln!("{}", stderr_text(&output));
    let frame = |n| Frame::read(&frames.join(format!("{n}.png")));
    match case {
        Case::Control => {
            frame(1).expect_color(90, 300, RED);
            frame(1).expect_color(480, 300, BLUE);
            frame(2).expect_color(90, 300, BLUE);
        }
        Case::Composite => {
            for (n, upper, middle) in [(1, RED, GREEN), (2, GREEN, RED)] {
                let pose = frame(n);
                pose.expect_color(480, 190, upper);
                pose.expect_color(480, 300, middle);
                pose.expect_color(420, 300, RED);
            }
        }
        Case::Tags => {
            for (n, left, right) in [
                (1, RED, GREEN),
                (2, GREEN, GREEN),
                (3, BLUE, GREEN),
                (4, BLUE, BLUE),
            ] {
                let pair = frame(n);
                pair.expect_color(90, 300, left);
                pair.expect_color(870, 300, right);
                pair.expect_color(480, 300, BLUE);
            }
        }
        Case::Depth => {
            frame(1).expect_color(480, 300, RED);
            frame(2).expect_color(480, 300, GREEN);
        }
        Case::Transforms => {
            frame(1).expect_color(90, 300, [150, 80, 115]);
            frame(1).expect_color(870, 300, BLUE);
            frame(2).expect_color(90, 300, BLUE);
            frame(2).expect_color(870, 300, RED);
        }
        Case::Screens => {
            frame(1).expect_color(70, 80, GREEN);
            frame(1).expect_color(140, 80, BLUE);
            frame(2).expect_color(70, 80, BLUE);
            assert!(frame(5).menu_ink().into_iter().all(|ink| ink > 0));
        }
        Case::Atl => {
            // Smoke playback must advance by each scripted pause before
            // capture. No wall-clock sleeps or assumptions about GPU speed.
            for (n, x) in [(1, 480), (2, 870), (3, 90), (4, 480)] {
                let pose = frame(n);
                for sample in [90, 480, 870] {
                    pose.expect_color(sample, 300, if sample == x { RED } else { BLUE });
                }
            }
        }
    }
}

fn assets(game: &std::path::Path) {
    write_png(&game.join("assets/scenes/studio.png"), 16, 16, BLUE);
    write_png(&game.join("red.png"), 180, 380, RED);
    write_png(&game.join("green.png"), 180, 380, GREEN);
    write_png(&game.join("badge.png"), 60, 100, GREEN);
}

pub(super) fn render_batch(batch: &matrix::Batch) {
    let project = graphics_project(batch.name);
    let game = project.path().join("demo");
    assets(&game);
    std::fs::write(game.join("story.fbl"), batch.script()).unwrap();
    let binary = build(project.path());
    for event in ["saved", "loaded"] {
        let dir = game.join(event);
        std::fs::create_dir(&dir).unwrap();
        let mut cmd = Command::new(&binary);
        if event == "saved" {
            cmd.env("FBL_SMOKE_SAVE_AT", "matrix");
        }
        let out = cmd
            .current_dir(&game)
            .env("FBL_AUTOCLOSE", "1")
            .env("FBL_SMOKE_FRAMES", &dir)
            .output()
            .unwrap();
        let log = stderr_text(&out);
        assert!(
            out.status.success() && log.contains(&format!("fabellum: {event} matrix")),
            "{log}"
        );
        let mut n = 0;
        for row in &batch.rows {
            for pixels in &row.frames {
                n += 1;
                eprintln!("{} after {event}, frame {n}", row.name);
                let frame = Frame::read(&dir.join(format!("{n}.png")));
                for &(x, y, color) in pixels {
                    frame.expect_color(x, y, color);
                }
            }
        }
        assert!(
            !dir.join(format!("{}.png", n + 1)).exists(),
            "unexpected wait after {n}"
        );
    }
}
