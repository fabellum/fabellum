// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

#[cfg(feature = "e2e")]
pub(crate) mod dialogue;
mod imported;
mod layers;
mod stories;

use super::{Scratch, run, slot_path, stderr_text, test_cli};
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
        "Run cargo test --features e2e to start a virtual display"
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

pub(crate) fn build(dir: &Path) -> PathBuf {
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
pub(crate) fn write_png(path: &Path, width: u32, height: u32, rgb: [u8; 3]) {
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
#[ignore = "virtual display: cargo test --features e2e"]
fn a_story_with_styles_builds_in_graphics_mode() {
    let project = graphics_project("graphics-style");
    let dir = project.path();
    std::fs::write(dir.join("demo/story.fbl"), stories::STYLE).expect("write story");
    play(dir);
}

#[test]
#[ignore = "virtual display: cargo test --features e2e"]
fn graphics_build_produces_a_playable_game() {
    let project = graphics_project("graphics");
    let dir = project.path();
    std::fs::write(dir.join("demo/story.fbl"), stories::STREET).expect("write story");
    play(dir);
}

#[test]
#[ignore = "virtual display: cargo test --features e2e"]
fn a_graphics_game_loads_real_assets() {
    let project = graphics_project("graphics-assets");
    let dir = project.path();
    std::fs::write(dir.join("demo/story.fbl"), stories::STREET).expect("write story");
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
#[ignore = "virtual display: cargo test --features e2e"]
fn a_graphics_game_preloads_assets_in_the_background() {
    let project = graphics_project("graphics-preload");
    let dir = project.path();
    std::fs::write(dir.join("demo/story.fbl"), stories::PRELOAD).expect("write story");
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
    let frames = dir.join("frames");
    std::fs::create_dir(&frames).unwrap();
    let output = Command::new(build(dir))
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_FRAMES", &frames)
        .output()
        .unwrap();
    let played = stderr_text(&output);
    assert!(output.status.success(), "{played}");
    for path in [
        "assets/scenes/street.png",
        "assets/characters/mei_happy.png",
    ] {
        let messages: Vec<_> = played.lines().filter(|line| line.ends_with(path)).collect();
        assert_eq!(
            messages,
            [format!("fabellum: preloaded {path}")],
            "{played}"
        );
    }
    let first = Frame::read(&frames.join("1.png"));
    first.expect_color(120, 300, [30, 34, 66]);
    first.expect_color(480, 300, [200, 120, 120]);
}

#[test]
#[ignore = "virtual display: cargo test --features e2e"]
fn a_graphics_game_loads_real_audio() {
    let project = graphics_project("graphics-audio");
    let dir = project.path();
    std::fs::write(dir.join("demo/story.fbl"), stories::AUDIO).expect("write story");
    write_wav(&dir.join("demo/assets/audio/theme.wav"), 11_025);
    write_wav(&dir.join("demo/assets/audio/empty.wav"), 0);
    write_wav(&dir.join("demo/assets/audio/click.wav"), 2_205);
    write_wav(&dir.join("demo/assets/audio/voice.wav"), 4_410);
    write_wav(&dir.join("demo/assets/audio/long.wav"), 11 * 22_050);
    let play = play(dir);
    let played = stderr_text(&play);
    assert!(play.status.success(), "{played}");
    assert!(
        played.contains("could not load asset assets/audio/empty.wav"),
        "{played}"
    );
    assert!(played.contains("loaded assets/audio/voice.wav"), "{played}");
    assert!(
        played.contains("streaming assets/audio/long.wav"),
        "{played}"
    );
    assert!(!played.contains("could not play"), "{played}");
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
#[ignore = "virtual display: cargo test --features e2e"]
fn a_graphics_game_plays_transitions() {
    let project = graphics_project("graphics-transitions");
    let dir = project.path();
    std::fs::write(dir.join("demo/story.fbl"), stories::TRANSITIONS).expect("write story");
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
#[ignore = "virtual display: cargo test --features e2e"]
fn run_plays_a_graphics_game_from_its_own_directory() {
    // `fabellum run` must start the game inside the game directory so the
    // `assets/` convention resolves; smoke mode announces every loaded asset.
    let project = graphics_project("graphics-run");
    let dir = project.path();
    std::fs::write(dir.join("demo/story.fbl"), stories::WORKING_DIRECTORY).expect("write story");
    write_png(
        &dir.join("demo/assets/scenes/street.png"),
        64,
        64,
        [30, 34, 66],
    );
    let out = test_cli(&["run", "demo", "--graphics"])
        .current_dir(dir)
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
#[ignore = "virtual display: cargo test --features e2e"]
fn a_graphics_game_loads_defined_images() {
    let project = graphics_project("graphics-defined");
    let dir = project.path();
    std::fs::write(dir.join("demo/story.fbl"), stories::IMAGES).expect("write story");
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
#[ignore = "virtual display: cargo test --features e2e"]
fn a_graphics_game_applies_transforms() {
    let project = graphics_project("graphics-transforms");
    let dir = project.path();
    std::fs::write(dir.join("demo/story.fbl"), stories::TRANSFORMS).expect("write story");
    write_png(&dir.join("demo/art/mei_happy.png"), 64, 64, [199, 60, 90]);
    let play = play(dir);
    let played = stderr_text(&play);
    assert!(
        played.contains("loaded art/mei_happy.png"),
        "the sprite was not picked up: {played}"
    );
}

pub(super) fn overlay_story(wait: &str) -> String {
    format!(
        r#"label start:
    if not has_save("1"):
        jump two
    {wait}
    save "past"
    return
label two:
    if not has_save("1"):
        save "1"
    sound "assets/audio/click.wav"
    narrator "Two."
"#
    )
}

fn check_overlay(dir: &Path, wait: &str) {
    std::fs::write(dir.join("demo/story.fbl"), overlay_story(wait)).unwrap();
    write_wav(&dir.join("demo/assets/audio/click.wav"), 2_205);
    let binary = build(dir);
    let launch = || {
        let mut game = Command::new(&binary);
        game.current_dir(dir.join("demo")).env("FBL_AUTOCLOSE", "1");
        game
    };
    // A real first run creates a checkpoint tied to this exact game.
    let first = launch().output().unwrap();
    assert!(first.status.success(), "{}", stderr_text(&first));
    assert!(stderr_text(&first).contains("fabellum: saved 1"));
    assert!(slot_path(dir, "1").is_file());

    let load = |name| {
        let out = launch().env("FBL_SMOKE_LOAD", name).output().unwrap();
        assert!(out.status.success(), "{}", stderr_text(&out));
        stderr_text(&out)
    };
    let loaded = load("1");
    assert!(loaded.contains("fabellum: loaded 1"), "{loaded}");
    assert!(loaded.contains("loaded assets/audio/click.wav"), "{loaded}");
    assert!(!slot_path(dir, "past").exists());

    // Keep slot 1 so the entry guard takes the same path on this run.
    let missing = load("2");
    let warning = "cannot load 2";
    assert!(missing.contains(warning), "{missing}");
    assert!(!missing.contains("click.wav"), "{missing}");
    assert!(slot_path(dir, "past").is_file(), "{missing}");
}

#[test]
#[ignore = "virtual display: cargo test --features e2e"]
fn the_save_overlay_loads_a_slot_and_warns_when_missing() {
    let project = graphics_project("graphics-saveload");
    check_overlay(project.path(), r#"narrator "One.""#);
}

#[test]
#[ignore = "virtual display: cargo test --features e2e"]
fn the_overlay_statement_opens_the_save_overlay() {
    let project = graphics_project("graphics-overlay");
    check_overlay(project.path(), "overlay");
}

#[test]
#[ignore = "virtual display: cargo test --features e2e"]
fn the_gallery_statement_views_unlocked_cg_tiles() {
    let project = graphics_project("graphics-gallery");
    let dir = project.path();
    std::fs::write(dir.join("demo/story.fbl"), stories::GALLERY).expect("write story");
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
#[ignore = "virtual display: cargo test --features e2e"]
fn a_smoke_save_writes_the_slot_and_its_thumbnail() {
    let project = graphics_project("graphics-savesmoke");
    let dir = project.path();
    std::fs::create_dir_all(dir.join("demo/saves")).expect("create demo dir");
    std::fs::write(dir.join("demo/story.fbl"), stories::SAVE).expect("write story");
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
    let json = std::fs::read_to_string(slot_path(dir, "1")).expect("read save");
    assert!(json.contains("\"saved_at\""), "{json}");
    let png = std::fs::read(preview_path(&slot_path(dir, "1"))).expect("read thumbnail");
    assert!(
        png.starts_with(&[0x89, b'P', b'N', b'G']),
        "the thumbnail is not a PNG: {png:?}"
    );
    assert_thumbnail_has_pixels(&png);
}

#[test]
#[ignore = "virtual display: cargo test --features e2e"]
fn a_save_thumbnail_is_upright_not_mirrored() {
    let project = graphics_project("graphics-thumbupright");
    let dir = project.path();
    std::fs::create_dir_all(dir.join("demo/saves")).expect("create demo dir");
    std::fs::write(dir.join("demo/story.fbl"), stories::THUMBNAIL).expect("write story");
    // Red on top, blue on bottom: a vertically mirrored capture swaps halves.
    write_two_tone_png(
        &dir.join("demo/assets/scenes/street.png"),
        64,
        64,
        [220, 40, 40],
        [40, 60, 220],
    );
    let binary = build(dir);
    let play = Command::new(&binary)
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_SAVE", "1")
        .output()
        .expect("run the game");
    assert!(play.status.success(), "{}", stderr_text(&play));
    let png = std::fs::read(preview_path(&slot_path(dir, "1"))).expect("read thumbnail");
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
#[ignore = "virtual display: cargo test --features e2e"]
fn an_explicit_save_statement_captures_the_scene_thumbnail() {
    let project = graphics_project("graphics-explicitsave");
    let dir = project.path();
    std::fs::create_dir_all(dir.join("demo/saves")).expect("create demo dir");
    std::fs::write(dir.join("demo/story.fbl"), stories::EXPLICIT).expect("write story");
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
        slot_path(dir, "auto").is_file(),
        "the save slot was not written"
    );
    let png = std::fs::read(preview_path(&slot_path(dir, "auto"))).expect("read thumbnail");
    assert_thumbnail_has_pixels(&png);
}

#[test]
#[ignore = "virtual display: cargo test --features e2e"]
fn a_save_requested_mid_dialogue_is_written_without_advancing() {
    let project = graphics_project("graphics-saveduring");
    let dir = project.path();
    std::fs::create_dir_all(dir.join("demo/saves")).expect("create demo dir");
    std::fs::write(dir.join("demo/story.fbl"), stories::ONE).expect("write story");
    let binary = build(dir);
    let frames = dir.join("frames");
    std::fs::create_dir(&frames).unwrap();
    let mut command = Command::new(&binary);
    // After saving, the machine waits on the same line again. Capture
    // that second wait before the simulated player advances.
    command
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_FRAMES", &frames);
    let play = command
        .current_dir(dir.join("demo"))
        .env("FBL_SMOKE_SAVE_AT", "1")
        .output()
        .unwrap();
    assert!(play.status.success(), "{}", stderr_text(&play));
    assert!(stderr_text(&play).contains("fabellum: saved 1"));
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(slot_path(dir, "1")).unwrap()).unwrap();
    assert_eq!(json["wait"], "Dialogue");
    assert!(Frame::read(&frames.join("1.png")).has_light_text());
    assert!(!frames.join("2.png").exists());
}

#[test]
#[ignore = "virtual display: cargo test --features e2e"]
fn the_main_menu_statement_routes_esc_to_a_quit_confirmation() {
    // Bug #1B-4 end to end: `main_menu on` switches the renderer to
    // main-menu mode, where Esc opens a confirm-quit dialog instead of the
    // in-game overlay. `FBL_SMOKE_QUIT` injects a quit request into the
    // first wait, but only in main-menu mode — so the hook proves the whole
    // chain: statement → codegen → renderer flag → wait loop. Without the
    // wiring the wait would spin to the smoke frame cap and exit 1.
    let project = graphics_project("graphics-mainmenu");
    let dir = project.path();
    std::fs::write(dir.join("demo/story.fbl"), stories::MAIN_MENU).expect("write story");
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
    std::fs::write(dir.join("demo/story.fbl"), stories::ONE).expect("rewrite story");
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
#[ignore = "virtual display: cargo test --features e2e"]
fn a_smoke_rollback_rewinds_the_story() {
    let project = graphics_project("graphics-rollback");
    let dir = project.path();
    std::fs::write(dir.join("demo/story.fbl"), stories::ROLLBACK).expect("write story");
    let frames = dir.join("frames");
    std::fs::create_dir(&frames).unwrap();
    let play = Command::new(build(dir))
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_ROLLBACK", "0")
        .env("FBL_SMOKE_FRAMES", &frames)
        .output()
        .unwrap();
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: rolled back to 0"), "{played}");
    assert!(Frame::read(&frames.join("1.png")).has_light_text());
    assert!(Frame::read(&frames.join("4.png")).has_menu_text());
    assert!(Frame::read(&frames.join("6.png")).has_light_text());
    assert!(!frames.join("7.png").exists());
}

#[test]
#[ignore = "virtual display: cargo test --features e2e"]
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
    std::fs::write(dir.join("demo/story.fbl"), stories::CHOICE_ROLLBACK).expect("write story");
    let frames = dir.join("frames");
    std::fs::create_dir(&frames).unwrap();
    let play = Command::new(build(dir))
        .current_dir(dir.join("demo"))
        .env("FBL_AUTOCLOSE", "1")
        .env("FBL_SMOKE_ROLLBACK", "0")
        .env("FBL_SMOKE_FRAMES", &frames)
        .output()
        .unwrap();
    assert!(play.status.success(), "{}", stderr_text(&play));
    let played = stderr_text(&play);
    assert!(played.contains("fabellum: rolled back to 0"), "{played}");
    assert!(Frame::read(&frames.join("1.png")).has_menu_text());
    assert!(!frames.join("2.png").exists());
}

fn preview_path(json: &Path) -> PathBuf {
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(json).unwrap()).unwrap();
    let generation = saved["thumbnail"]
        .as_u64()
        .expect("missing thumbnail generation");
    json.with_extension(format!("{generation:x}.png"))
}

#[test]
fn preview_follows_the_generation_published_in_the_slot() {
    let scratch = Scratch::new("preview-generation");
    let path = scratch.path().join("31.json");
    for generation in [15, 16] {
        std::fs::write(&path, format!(r#"{{"thumbnail":{generation}}}"#)).unwrap();
        assert_eq!(
            preview_path(&path),
            scratch.path().join(format!("31.{generation:x}.png"))
        );
    }
}

#[cfg(feature = "e2e")]
pub(crate) mod runner;
