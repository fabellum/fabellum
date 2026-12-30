// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Pixel checks on real save thumbnails, in 960 × 600 game coordinates.

use std::io::Cursor;
use std::path::Path;

pub(super) struct Frame {
    name: String,
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl Frame {
    pub(super) fn read(path: &Path) -> Self {
        let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut pixels).unwrap();
        assert_eq!(frame.color_type, png::ColorType::Rgba);
        assert_eq!(frame.bit_depth, png::BitDepth::Eight);
        assert_eq!(u64::from(frame.width) * 600, u64::from(frame.height) * 960);
        Self {
            name: path.display().to_string(),
            width: frame.width as usize,
            height: frame.height as usize,
            pixels,
        }
    }

    pub(super) fn rgb(&self, x: usize, y: usize) -> [u8; 3] {
        let column = x * self.width / 960;
        let row = y * self.height / 600;
        let offset = (row * self.width + column) * 4;
        self.pixels[offset..offset + 3].try_into().unwrap()
    }

    pub(super) fn expect_color(&self, x: usize, y: usize, expected: [u8; 3]) {
        let actual = self.rgb(x, y);
        assert!(
            actual
                .iter()
                .zip(expected)
                .all(|(&a, b)| a.abs_diff(b) <= 8),
            "{} at ({x}, {y}): expected {expected:?}, got {actual:?}",
            self.name
        );
    }

    pub(super) fn menu_ink(&self) -> [usize; 2] {
        [240, 300].map(|top| {
            (top..top + 60)
                .map(|y| {
                    (40..400)
                        .filter(|&x| {
                            let [r, g, _] = self.rgb(x, y);
                            r > 210 && g > 210
                        })
                        .count()
                })
                .sum()
        })
    }

    pub(super) fn has_menu_text(&self) -> bool {
        self.menu_ink() != [0, 0]
    }

    pub(super) fn has_light_text(&self) -> bool {
        self.has_ink(40..400, 450..600)
    }

    pub(super) fn has_ink(
        &self,
        xs: std::ops::Range<usize>,
        mut ys: std::ops::Range<usize>,
    ) -> bool {
        ys.any(|y| {
            xs.clone()
                .any(|x| self.rgb(x, y).iter().all(|&channel| channel > 210))
        })
    }
}

#[test]
fn pixel_probe_reads_rgba_in_top_down_game_coordinates() {
    let scratch = super::Scratch::new("frame-probe");
    let path = scratch.path().join("test.png");
    let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), 16, 10);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut image = [0; 640];
    image[..4].copy_from_slice(&[200, 30, 50, 255]);
    image[636..].copy_from_slice(&[10, 40, 220, 255]);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&image).unwrap();
    writer.finish().unwrap();
    let frame = Frame::read(&path);
    frame.expect_color(0, 0, [200, 30, 50]);
    frame.expect_color(959, 599, [10, 40, 220]);
    assert!(!frame.has_light_text());
}

#[test]
fn distinguishes_two_choice_rows_from_dialogue_and_hover() {
    let mut frame = Frame {
        name: String::new(),
        width: 960,
        height: 600,
        pixels: vec![0; 960 * 600 * 4],
    };
    for (y, color, expected) in [
        (480, [255, 255, 255], [0, 0]),
        (270, [253, 249, 0], [1, 0]),
        (330, [255, 255, 255], [1, 1]),
    ] {
        let start = (y * 960 + 55) * 4;
        frame.pixels[start..start + 3].copy_from_slice(&color);
        assert_eq!(frame.menu_ink(), expected);
    }
}
