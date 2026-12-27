// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{Frame, graphics_project, play, write_png};

const STORY: &str = include_str!("layers.fbl");
const BACKDROP: [u8; 3] = [80, 120, 200];
const FRONT: [u8; 3] = [220, 40, 30];
const REAR: [u8; 3] = [20, 200, 80];

#[test]
fn layers_story_transpiles_without_a_display() {
    fabellum_cli::build::transpile(STORY, fabellum_compiler::codegen::Flavor::Graphics)
        .expect("transpile graphics fixture");
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn overlapping_sprites_and_dialogue_in_saved_frames() {
    let project = graphics_project("layers");
    let game = project.path().join("demo");
    std::fs::write(game.join("story.fbl"), STORY).unwrap();
    for (asset, color) in [
        ("scenes/studio.png", BACKDROP),
        ("characters/front.png", FRONT),
        ("characters/rear.png", REAR),
    ] {
        write_png(&game.join("assets").join(asset), 16, 16, color);
    }
    play(project.path());
    let frame = |name| Frame::read(&game.join(format!("saves/{name}.png")));
    let both = frame("both");
    both.expect_color(480, 300, FRONT);
    both.expect_color(120, 300, BACKDROP);
    frame("rear").expect_color(480, 300, REAR);
    let dialogue = frame("dialogue");
    dialogue.expect_color(480, 300, BACKDROP);
    dialogue.expect_color(900, 560, [20, 30, 50]);
    assert!(
        dialogue.has_light_text(),
        "no light glyphs in the dialogue band"
    );
    let cleared = frame("clear");
    cleared.expect_color(900, 560, BACKDROP);
    assert!(!cleared.has_light_text(), "stale text after scene change");
}
