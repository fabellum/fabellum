// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

mod layers;

use super::{Scratch, fabellum, run, stderr_text};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Mutex, MutexGuard};

mod frame;
use frame::Frame;

static DISPLAY: Mutex<()> = Mutex::new(());

struct GraphicsProject {
    scratch: Scratch,
    _display: MutexGuard<'static, ()>,
}

impl GraphicsProject {
    fn path(&self) -> &Path {
        self.scratch.path()
    }
}

fn graphics_project(tag: &str) -> GraphicsProject {
    assert_eq!(
        std::env::var("FBL_E2E_GRAPHICS").as_deref(),
        Ok("1"),
        "Run scripts/test-graphics.sh to start a virtual display"
    );
    let display = DISPLAY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let scratch = Scratch::new(tag);
    let game = scratch.path().join("demo");
    std::fs::create_dir_all(&game).expect("create isolated game");
    // The runner owns one temporary Cargo cache per suite. Every test
    // has fresh assets, saves and achievements, even when a test fails.
    #[cfg(unix)]
    if let Some(cache) = std::env::var_os("FBL_E2E_CACHE") {
        std::os::unix::fs::symlink(cache, game.join(".fabellum")).expect("link build cache");
    }
    GraphicsProject {
        scratch,
        _display: display,
    }
}

fn build(dir: &Path) -> PathBuf {
    let out = run(dir, &["build", "demo", "--graphics"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let binary = dir.join("demo/.fabellum/build/target/debug/demo");
    assert!(binary.is_file(), "missing binary {}", binary.display());
    binary
}

fn play(dir: &Path) -> Output {
    let output = Command::new(build(dir))
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .output()
        .expect("play graphics fixture");
    assert!(output.status.success(), "{}", stderr_text(&output));
    output
}

/// Writes a solid-color RGB PNG; e2e fixtures need real image files to prove
/// the game loads actual art instead of placeholders.
fn write_png(path: &Path, width: u32, height: u32, rgb: [u8; 3]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create asset dir");
    }
    let mut file = std::fs::File::create(path).expect("create png");
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("png header");
    let pixel = [rgb[0], rgb[1], rgb[2]];
    let pixels_in_image = usize::try_from(width * height).unwrap_or(0);
    let pixels: Vec<u8> = pixel
        .iter()
        .copied()
        .cycle()
        .take(pixel.len() * pixels_in_image)
        .collect();
    if let Err(err) = writer.write_image_data(&pixels) {
        panic!("png pixels: {err:?}");
    }
}

/// Writes a PNG whose top half is `top` and bottom half is `bottom` — an
/// orientation probe for save thumbnails: a vertically mirrored capture
/// swaps the two halves.
fn write_two_tone_png(path: &Path, width: u32, height: u32, top: [u8; 3], bottom: [u8; 3]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create asset dir");
    }
    let mut file = std::fs::File::create(path).expect("create png");
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("png header");
    let half = height / 2;
    let mut pixels = Vec::new();
    for y in 0..height {
        let row = if y < half { top } else { bottom };
        for _ in 0..width {
            pixels.extend_from_slice(&row);
        }
    }
    if let Err(err) = writer.write_image_data(&pixels) {
        panic!("png pixels: {err:?}");
    }
}

/// Writes a short square-wave WAV (mono, 16-bit, 22 050 Hz); e2e fixtures need
/// real audio files to prove the game picks up actual sound data.
fn write_wav(path: &Path, samples: u32) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create asset dir");
    }
    let amplitude = 8_000i16;
    let mut data = Vec::new();
    for index in 0..samples {
        let value = if index % 50 < 25 {
            amplitude
        } else {
            -amplitude
        };
        data.extend_from_slice(&value.to_le_bytes());
    }
    let data_len = u32::try_from(data.len()).expect("wav data fits in u32");
    let mut wav = Vec::with_capacity(44 + data.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&22_050u32.to_le_bytes()); // sample rate
    wav.extend_from_slice(&44_100u32.to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(&data);
    std::fs::write(path, &wav).expect("write wav");
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn a_story_with_styles_builds_in_graphics_mode() {
    let project = graphics_project("graphics-style");
    let dir = project.path();
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    style cozy:\n        size 30\n        alpha 0.6\n        yalign 0.5\n    narrator \"A softer textbox.\"\n",
    )
    .expect("write story");
    play(dir);
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn graphics_build_produces_a_playable_game() {
    let project = graphics_project("graphics");
    let dir = project.path();
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    scene street\n    narrator \"Hello, night.\"\n",
    )
    .expect("write story");
    play(dir);
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn a_graphics_game_loads_real_assets() {
    let project = graphics_project("graphics-assets");
    let dir = project.path();
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    scene street\n    narrator \"Hello, night.\"\n",
    )
    .expect("write story");
    write_png(
        &dir.join("demo/assets/scenes/street.png"),
        64,
        64,
        [30, 34, 66],
    );
    let play = play(dir);
    let played = stderr_text(&play);
    assert!(
        played.contains("loaded assets/scenes/street.png"),
        "the real backdrop was not picked up: {played}"
    );
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn a_graphics_game_preloads_assets_in_the_background() {
    let project = graphics_project("graphics-preload");
    let dir = project.path();
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n\
         \x20   preload scene street\n\
         \x20   preload character mei happy\n\
         \x20   scene street\n\
         \x20   show mei happy\n\
         \x20   narrator \"Hello, night.\"\n\
         \x20   narrator \"One more line.\"\n",
    )
    .expect("write story");
    write_png(
        &dir.join("demo/assets/scenes/street.png"),
        64,
        64,
        [30, 34, 66],
    );
    write_png(
        &dir.join("demo/assets/characters/mei_happy.png"),
        32,
        32,
        [200, 120, 120],
    );
    let play = play(dir);
    let played = stderr_text(&play);
    assert!(
        played.contains("preloaded assets/scenes/street.png"),
        "the preloaded backdrop was not picked up: {played}"
    );
    assert!(
        played.contains("preloaded assets/characters/mei_happy.png"),
        "the preloaded sprite was not picked up: {played}"
    );
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn a_graphics_game_loads_real_audio() {
    let project = graphics_project("graphics-audio");
    let dir = project.path();
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    music \"assets/audio/theme.wav\"\n    sound \"assets/audio/click.wav\"\n    narrator \"Hello, night.\"\n",
    )
    .expect("write story");
    write_wav(&dir.join("demo/assets/audio/theme.wav"), 11_025);
    write_wav(&dir.join("demo/assets/audio/click.wav"), 2_205);
    let play = play(dir);
    let played = stderr_text(&play);
    assert!(
        played.contains("loaded assets/audio/theme.wav"),
        "the music track was not picked up: {played}"
    );
    assert!(
        played.contains("loaded assets/audio/click.wav"),
        "the sound effect was not picked up: {played}"
    );
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn a_graphics_game_plays_transitions() {
    let project = graphics_project("graphics-transitions");
    let dir = project.path();
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    scene street\n    narrator \"One.\"\n    scene office with wipe\n    narrator \"Two.\"\n    scene rooftop with dissolve\n    narrator \"Three.\"\n",
    )
    .expect("write story");
    write_png(
        &dir.join("demo/assets/scenes/street.png"),
        64,
        64,
        [30, 34, 66],
    );
    write_png(
        &dir.join("demo/assets/scenes/office.png"),
        64,
        64,
        [66, 40, 30],
    );
    write_png(
        &dir.join("demo/assets/scenes/rooftop.png"),
        64,
        64,
        [40, 66, 30],
    );
    let play = play(dir);
    let played = stderr_text(&play);
    assert!(played.contains("transition wipe"), "{played}");
    assert!(played.contains("transition dissolve"), "{played}");
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn run_plays_a_graphics_game_from_its_own_directory() {
    // `fabellum run` must start the game inside the game directory so the
    // `assets/` convention resolves; smoke mode announces every loaded asset.
    let project = graphics_project("graphics-run");
    let dir = project.path();
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    scene street\n    narrator \"Hi.\"\n",
    )
    .expect("write story");
    write_png(
        &dir.join("demo/assets/scenes/street.png"),
        64,
        64,
        [30, 34, 66],
    );
    let out = fabellum()
        .current_dir(dir)
        .args(["run", "demo", "--graphics"])
        .env("FBL_AUTOCLOSE", "1")
        .output()
        .expect("run fabellum");
    assert!(out.status.success(), "{}", stderr_text(&out));
    let played = stderr_text(&out);
    assert!(
        played.contains("loaded assets/scenes/street.png"),
        "the game did not run from its own directory: {played}"
    );
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn a_graphics_game_loads_defined_images() {
    let project = graphics_project("graphics-defined");
    let dir = project.path();
    std::fs::write(
        dir.join("demo/story.fbl"),
        "image street = \"art/street.png\"\n\
         image mei happy = \"art/mei_happy.png\"\n\
         label start:\n    \
         scene street\n    \
         show mei happy\n    \
         narrator \"Hello.\"\n",
    )
    .expect("write story");
    write_png(&dir.join("demo/art/street.png"), 64, 64, [30, 34, 66]);
    write_png(&dir.join("demo/art/mei_happy.png"), 64, 64, [199, 60, 90]);
    let play = play(dir);
    let played = stderr_text(&play);
    assert!(
        played.contains("loaded art/street.png"),
        "the defined backdrop was not picked up: {played}"
    );
    assert!(
        played.contains("loaded art/mei_happy.png"),
        "the defined sprite was not picked up: {played}"
    );
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn a_graphics_game_applies_transforms() {
    let project = graphics_project("graphics-transforms");
    let dir = project.path();
    std::fs::write(
        dir.join("demo/story.fbl"),
        "image mei happy = \"art/mei_happy.png\"\n\
         transform tilted:\n    \
         xalign 0.0\n    \
         yalign 1.0\n    \
         zoom 1.2\n    \
         rotate 5\n    \
         alpha 0.8\n\
         label start:\n    \
         show mei happy at tilted\n    \
         show eileen sad\n    \
         narrator \"Hello.\"\n",
    )
    .expect("write story");
    write_png(&dir.join("demo/art/mei_happy.png"), 64, 64, [199, 60, 90]);
    let play = play(dir);
    let played = stderr_text(&play);
    assert!(
        played.contains("loaded art/mei_happy.png"),
        "the sprite was not picked up: {played}"
    );
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn the_save_overlay_loads_a_slot_and_warns_when_missing() {
    let project = graphics_project("graphics-saveload");
    let dir = project.path();
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         let trust = 0\n    \
         narrator \"One.\"\n    \
         return\n\
         label two:\n    \
         sound \"assets/audio/click.wav\"\n    \
         narrator \"Two.\"\n",
    )
    .expect("write story");
    write_wav(&dir.join("demo/assets/audio/click.wav"), 2_205);
    std::fs::create_dir_all(dir.join("demo/saves")).expect("create saves dir");
    std::fs::write(
        dir.join("demo/saves/1.json"),
        "{\"label\": \"two\", \"variables\": {\"trust\": 5}}",
    )
    .expect("write save slot");
    let binary = build(dir);
    // `FBL_SMOKE_LOAD` draws the overlay's screens on the first wait, then
    // requests slot 1: the story must jump to the slot's label.
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_LOAD", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: loaded 1"), "{played}");
    // The click.wav sound only exists in label `two`: its marker proves the
    // jump happened instead of the story finishing at `start`.
    assert!(
        played.contains("loaded assets/audio/click.wav"),
        "the story did not jump to the save's label: {played}"
    );
    // Remove the slot: the same run must warn and carry on without jumping.
    std::fs::remove_file(dir.join("demo/saves/1.json")).expect("remove slot");
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_LOAD", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: no save 1"), "{played}");
    assert!(
        !played.contains("click.wav"),
        "the story jumped without a save: {played}"
    );
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn the_overlay_statement_opens_the_save_overlay() {
    let project = graphics_project("graphics-overlay");
    let dir = project.path();
    std::fs::create_dir_all(dir.join("demo/saves")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         overlay\n    \
         narrator \"Not reached.\"\n\
         label two:\n    \
         sound \"assets/audio/click.wav\"\n    \
         narrator \"Two.\"\n",
    )
    .expect("write story");
    write_wav(&dir.join("demo/assets/audio/click.wav"), 2_205);
    std::fs::write(
        dir.join("demo/saves/1.json"),
        "{\"label\": \"two\", \"variables\": {}}",
    )
    .expect("write save slot");
    let binary = build(dir);
    // `FBL_SMOKE_LOAD` click-throughs the overlay the `overlay` statement
    // opened, then requests slot 1: the story must jump to the slot's label.
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_LOAD", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: loaded 1"), "{played}");
    // The click.wav sound only exists in label `two`: its marker proves the
    // overlay's load request jumped to the save's label instead of the story
    // playing past the overlay at `start`.
    assert!(
        played.contains("loaded assets/audio/click.wav"),
        "the overlay did not hand its load request to the story: {played}"
    );
    let narrated = String::from_utf8_lossy(&play.stdout).into_owned();
    assert!(
        !narrated.contains("Not reached."),
        "the story played past the overlay: {narrated}"
    );
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn the_gallery_statement_views_unlocked_cg_tiles() {
    let project = graphics_project("graphics-gallery");
    let dir = project.path();
    std::fs::write(
        dir.join("demo/story.fbl"),
        "image cg_street = \"assets/scenes/street.png\"\n\
         image cg_cafe = \"assets/scenes/cafe.png\"\n\
         label start:\n    \
         gallery\n    \
         sound \"assets/audio/click.wav\"\n    \
         narrator \"Done.\"\n",
    )
    .expect("write story");
    write_png(
        &dir.join("demo/assets/scenes/street.png"),
        64,
        64,
        [30, 34, 66],
    );
    write_png(
        &dir.join("demo/assets/scenes/cafe.png"),
        64,
        64,
        [80, 60, 40],
    );
    write_wav(&dir.join("demo/assets/audio/click.wav"), 2_205);
    // The achievement store unlocks the street, not the cafe: the gallery
    // tiles follow it.
    std::fs::write(dir.join("demo/achievements.json"), "[\"cg_street\"]")
        .expect("write achievement store");
    let binary = build(dir);
    // `FBL_SMOKE_GALLERY=0` clicks the first tile — the unlocked street: the
    // CG must be viewed full-screen, and the story must carry on past the
    // reopened-and-closed gallery.
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_GALLERY", "0")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(
        played.contains("fabellum: viewed assets/scenes/street.png"),
        "the unlocked tile was not viewed: {played}"
    );
    assert!(
        played.contains("loaded assets/audio/click.wav"),
        "the story did not carry on past the gallery: {played}"
    );
    // `FBL_SMOKE_GALLERY=1` clicks the locked cafe: inert — no viewing, the
    // gallery just closes and the story carries on.
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_GALLERY", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(
        !played.contains("fabellum: viewed"),
        "the locked tile was viewed: {played}"
    );
    assert!(
        played.contains("loaded assets/audio/click.wav"),
        "the story did not carry on past the gallery: {played}"
    );
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn a_smoke_save_writes_the_slot_and_its_thumbnail() {
    let project = graphics_project("graphics-savesmoke");
    let dir = project.path();
    std::fs::create_dir_all(dir.join("demo/saves")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         let trust = 0\n    \
         narrator \"One.\"\n    \
         return\n",
    )
    .expect("write story");
    for stale in ["1.json", "1.png"] {
        let _ = std::fs::remove_file(dir.join("demo/saves").join(stale));
    }
    let binary = build(dir);
    // `FBL_SMOKE_SAVE` requests slot 1 on the first wait: the generated
    // overlay check must write the checkpoint, its timestamp, and the
    // thumbnail of the saved frame.
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_SAVE", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: saved 1"), "{played}");
    let json = std::fs::read_to_string(dir.join("demo/saves/1.json")).expect("read save");
    assert!(json.contains("\"saved_at\""), "{json}");
    let png = std::fs::read(dir.join("demo/saves/1.png")).expect("read thumbnail");
    assert!(
        png.starts_with(&[0x89, b'P', b'N', b'G']),
        "the thumbnail is not a PNG: {png:?}"
    );
    assert_thumbnail_has_pixels(&png);
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn a_save_thumbnail_is_upright_not_mirrored() {
    let project = graphics_project("graphics-thumbupright");
    let dir = project.path();
    std::fs::create_dir_all(dir.join("demo/saves")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    scene street\n    narrator \"Hello.\"\n",
    )
    .expect("write story");
    // Red on top, blue on bottom: a vertically mirrored capture swaps halves.
    write_two_tone_png(
        &dir.join("demo/assets/scenes/street.png"),
        64,
        64,
        [220, 40, 40],
        [40, 60, 220],
    );
    for stale in ["1.json", "1.png"] {
        let _ = std::fs::remove_file(dir.join("demo/saves").join(stale));
    }
    let binary = build(dir);
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_SAVE", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let png = std::fs::read(dir.join("demo/saves/1.png")).expect("read thumbnail");
    let decoder = png::Decoder::new(std::io::Cursor::new(png));
    let mut reader = decoder.read_info().expect("png info");
    let (width, height) = (reader.info().width, reader.info().height);
    let mut pixels = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    reader.next_frame(&mut pixels).expect("png frame");
    // The 960×600 window is filled by the backdrop: the top eighth is red,
    // and the band above the textbox (y ≥ 450) is still the backdrop's blue
    // half. A mirrored thumbnail shows blue on top and red below.
    let pixel = |x: u32, y: u32| {
        let index = (y * width + x) as usize * 4;
        [pixels[index], pixels[index + 1], pixels[index + 2]]
    };
    let top = pixel(width / 2, height / 8);
    assert!(
        top[0] > 150 && top[2] < 120,
        "the thumbnail's top is not red (mirrored?): {top:?}"
    );
    let lower = pixel(width / 2, height * 5 / 8);
    assert!(
        lower[2] > 150 && lower[0] < 120,
        "the thumbnail's lower half is not blue (mirrored?): {lower:?}"
    );
}

/// A save thumbnail must show the frame the player saw — not a black
/// rectangle captured from an empty framebuffer after the swap.
fn assert_thumbnail_has_pixels(png: &[u8]) {
    let decoder = png::Decoder::new(std::io::Cursor::new(png.to_vec()));
    let mut reader = decoder.read_info().expect("png info");
    assert_eq!(
        reader.info().color_type,
        png::ColorType::Rgba,
        "thumbnail color type"
    );
    let mut pixels = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    reader.next_frame(&mut pixels).expect("png frame");
    let (width, height) = (reader.info().width, reader.info().height);
    assert!(
        pixels
            .chunks(4)
            .any(|px| px[0] != 0 || px[1] != 0 || px[2] != 0),
        "the thumbnail is a black rectangle: {width}x{height}"
    );
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn an_explicit_save_statement_captures_the_scene_thumbnail() {
    let project = graphics_project("graphics-explicitsave");
    let dir = project.path();
    std::fs::create_dir_all(dir.join("demo/saves")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         narrator \"One.\"\n    \
         save \"auto\"\n    \
         narrator \"Two.\"\n    \
         return\n",
    )
    .expect("write story");
    for stale in ["auto.json", "auto.png"] {
        let _ = std::fs::remove_file(dir.join("demo/saves").join(stale));
    }
    let binary = build(dir);
    // The `save "auto"` statement runs mid-story, outside any wait loop —
    // the demo-vn autosaves at branch points rely on this path. The capture
    // must redraw the current scene state and read it back, exactly like the
    // overlay-driven saves.
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: saved auto"), "{played}");
    assert!(
        dir.join("demo/saves/auto.json").is_file(),
        "the save slot was not written"
    );
    let png = std::fs::read(dir.join("demo/saves/auto.png")).expect("read thumbnail");
    assert_thumbnail_has_pixels(&png);
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn a_save_requested_mid_dialogue_is_written_without_advancing() {
    let project = graphics_project("graphics-saveduring");
    let dir = project.path();
    std::fs::create_dir_all(dir.join("demo/saves")).expect("create demo dir");
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         narrator \"One.\"\n    \
         return\n",
    )
    .expect("write story");
    for stale in ["1.json", "1.png"] {
        let _ = std::fs::remove_file(dir.join("demo/saves").join(stale));
    }
    let binary = build(dir);
    // `FBL_SMOKE_SAVE_AT` injects a save request into the first dialogue
    // wait, mid-line: with no further input the wait would otherwise spin
    // to the smoke frame cap and exit 1. The pending request must end the
    // wait so the generated overlay check writes the slot on the spot —
    // the bug-#1 scenario where a save died with the player quitting.
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_SMOKE_SAVE_AT", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: saved 1"), "{played}");
    let json = std::fs::read_to_string(dir.join("demo/saves/1.json")).expect("read save");
    assert!(json.contains("\"label\": \"start\""), "{json}");
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn the_main_menu_statement_routes_esc_to_a_quit_confirmation() {
    // Bug #1B-4 end to end: `main_menu on` switches the renderer to
    // main-menu mode, where Esc opens a confirm-quit dialog instead of the
    // in-game overlay. `FBL_SMOKE_QUIT` injects a quit request into the
    // first wait, but only in main-menu mode — so the hook proves the whole
    // chain: statement → codegen → renderer flag → wait loop. Without the
    // wiring the wait would spin to the smoke frame cap and exit 1.
    let project = graphics_project("graphics-mainmenu");
    let dir = project.path();
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         main_menu on\n    \
         narrator \"One.\"\n    \
         return\n",
    )
    .expect("write story");
    let binary = build(dir);
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_SMOKE_QUIT", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    assert!(stderr_text(&play).contains("fabellum: quit"));
    // Negative phase: without `main_menu on` the hook must stay inert.
    // `FBL_AUTOCLOSE` lets the story run to its end on its own (a real
    // wait would block on the player forever), so the run finishes with
    // exit 0 and no quit line — the hook alone must not quit the game.
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         narrator \"One.\"\n    \
         return\n",
    )
    .expect("rewrite story");
    let out = run(dir, &["build", "demo", "--graphics"]);
    assert!(out.status.success(), "{}", stderr_text(&out));
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_QUIT", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    assert!(!stderr_text(&play).contains("fabellum: quit"));
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn a_smoke_rollback_rewinds_the_story() {
    let project = graphics_project("graphics-rollback");
    let dir = project.path();
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         let trust = 0\n    \
         narrator \"One.\"\n    \
         mei \"Two.\"\n    \
         pause\n    \
         menu:\n        \
         \"Go.\":\n            \
         narrator \"Three.\"\n        \
         \"Stay.\":\n            \
         narrator \"Four.\"\n    \
         trust += 1\n    \
         narrator \"Five.\"\n    \
         return\n",
    )
    .expect("write story");
    let binary = build(dir);
    // `FBL_SMOKE_ROLLBACK=0` drives the overlay on the first wait: open it,
    // click through to the Rollback screen, pick entry 0. The generated overlay
    // check must then reset variables, truncate the journal, and silently replay
    // up to the first utterance; the story then finishes live. Replay is
    // deterministic, so the rewind's observable trace is the diagnostic line
    // `rollback_to` prints — the overlay's row list and keyboard navigation are
    // covered by fabellum-video unit tests, journal and replay mechanics by
    // fabellum-runtime unit tests.
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_ROLLBACK", "0")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: rolled back to 0"), "{played}");
}

#[test]
#[ignore = "virtual display: scripts/test-graphics.sh"]
fn a_smoke_rollback_from_a_choice_scene_rewinds() {
    // Bug #4's scenario end to end: the player opens the overlay while a
    // choice scene is on screen. The menu is the story's only utterance, so
    // the only interactive wait is the choice itself; `FBL_SMOKE_ROLLBACK=0`
    // drives the overlay on top of it (the scene menu must stay hidden
    // underneath — its hover highlight used to bleed through the dim sheet)
    // and rewinds to journal entry 0. `let` statements keep the branches
    // utterance-free, so a rollback can only come from the choice wait.
    let project = graphics_project("graphics-choice-rollback");
    let dir = project.path();
    std::fs::write(
        dir.join("demo/story.fbl"),
        "label start:\n    \
         let trust = 0\n    \
         menu:\n        \
         \"Go.\":\n            \
         trust += 1\n        \
         \"Stay.\":\n            \
         trust += 2\n    \
         return\n",
    )
    .expect("write story");
    let binary = build(dir);
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_ROLLBACK", "0")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: rolled back to 0"), "{played}");
}
