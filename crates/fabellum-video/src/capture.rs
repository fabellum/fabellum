// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Frame capture: encodes raw RGBA8 pixels into PNG bytes so the GPU backend
//! can attach a thumbnail to every save.

use std::io::Cursor;

/// Redraw offscreen through the same backend that manages the glyph atlas.
/// Macroquad 0.4.16 `grab_screen` binds a texture behind miniquad's cache.
/// A glyph uploaded immediately afterwards can then land in the wrong texture.
pub(crate) fn render_png(draw: impl FnOnce()) -> Option<Vec<u8>> {
    use macroquad::{
        camera::{Camera2D, pop_camera_state, push_camera_state, set_camera},
        math::{Rect, vec2},
        texture::render_target,
        window::{screen_dpi_scale, screen_height, screen_width},
    };
    let size = vec2(screen_width(), screen_height());
    let pixels = (size * screen_dpi_scale()).round().as_uvec2();
    let width = u16::try_from(pixels.x).ok()?;
    let height = u16::try_from(pixels.y).ok()?;
    if width == 0 || height == 0 {
        return None;
    }
    let target = render_target(pixels.x, pixels.y);
    let mut camera = Camera2D::from_display_rect(Rect::new(0., 0., size.x, size.y));
    camera.render_target = Some(target.clone());
    push_camera_state();
    set_camera(&camera);
    draw();
    // Flush this pass before reading it and restore the caller's camera.
    pop_camera_state();
    let mut image = target.texture.get_texture_data();
    flip_rows(&mut image.bytes, usize::from(width));
    encode_png(&image.bytes, pixels.x, pixels.y)
}

/// Flips a row-major RGBA8 buffer vertically in place: the first row becomes
/// the last, the second the second-to-last, and so on. Pixels inside a row
/// keep their left-to-right order — only the row order changes.
///
/// `glReadPixels` hands frames back bottom-up while every other image in the
/// engine is top-down, so screen captures must be flipped before they meet
/// the top-down PNG encoder.
pub fn flip_rows(pixels: &mut [u8], width: usize) {
    let row_len = width.saturating_mul(4);
    if row_len == 0 {
        return;
    }
    let rows = pixels.len() / row_len;
    for pair in 0..rows / 2 {
        let top = pair * row_len;
        let bottom = (rows - 1 - pair) * row_len;
        for offset in 0..row_len {
            pixels.swap(top + offset, bottom + offset);
        }
    }
}

#[must_use]
pub fn encode_png(pixels: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let expected = usize::try_from(width)
        .ok()?
        .checked_mul(usize::try_from(height).ok()?)?
        .checked_mul(4)?;
    if pixels.len() != expected {
        return None;
    }
    let mut buffer = Cursor::new(Vec::new());
    let mut encoder = png::Encoder::new(&mut buffer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(pixels).ok()?;
    writer.finish().ok()?;
    Some(buffer.into_inner())
}

#[cfg(test)]
mod tests {
    use super::{encode_png, flip_rows};

    #[test]
    fn flips_a_single_column_frame_row_by_row() {
        let mut pixels = vec![
            255u8, 0, 0, 255, // row 0: red
            0, 255, 0, 255, // row 1: green (the middle row stays put)
            0, 0, 255, 255, // row 2: blue
        ];
        flip_rows(&mut pixels, 1);
        assert_eq!(
            pixels,
            vec![0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 255,]
        );
    }

    #[test]
    fn flips_a_wide_frame_without_mirroring_it_left_to_right() {
        // 2×2: top row [red, green], bottom row [blue, white].
        let mut pixels = vec![
            255u8, 0, 0, 255, 0, 255, 0, 255, //
            0, 0, 255, 255, 255, 255, 255, 255, //
        ];
        flip_rows(&mut pixels, 2);
        // Rows swap; pixels within a row keep their left-to-right order.
        assert_eq!(
            pixels,
            vec![
                0, 0, 255, 255, 255, 255, 255, 255, //
                255, 0, 0, 255, 0, 255, 0, 255, //
            ]
        );
    }

    #[test]
    fn an_odd_row_count_keeps_the_middle_row() {
        let mut pixels = vec![
            1u8, 1, 1, 1, // row 0
            2, 2, 2, 2, // row 1 (middle)
            3, 3, 3, 3, // row 2
            4, 4, 4, 4, // row 3
            5, 5, 5, 5, // row 4
        ];
        flip_rows(&mut pixels, 1);
        assert_eq!(
            pixels,
            vec![5, 5, 5, 5, 4, 4, 4, 4, 3, 3, 3, 3, 2, 2, 2, 2, 1, 1, 1, 1,]
        );
    }

    #[test]
    fn flipping_an_empty_or_zero_width_frame_changes_nothing() {
        let mut empty: Vec<u8> = Vec::new();
        flip_rows(&mut empty, 4);
        assert_eq!(empty.len(), 0);
        let mut zero_width = vec![9u8; 12];
        flip_rows(&mut zero_width, 0);
        assert_eq!(zero_width, vec![9u8; 12]);
    }

    #[test]
    fn encodes_a_round_trip_frame() {
        let pixels = vec![
            255u8, 0, 0, 255, 0, 255, 0, 255, //
            0, 0, 255, 255, 0, 0, 0, 255, //
        ];
        let encoded = encode_png(&pixels, 2, 2).expect("encodes");
        let mut reader = png::Decoder::new(std::io::Cursor::new(encoded))
            .read_info()
            .expect("valid png");
        let mut decoded = vec![0u8; reader.output_buffer_size().expect("buffer size")];
        let info = reader.next_frame(&mut decoded).expect("decodes frame");
        assert_eq!(info.width, 2);
        assert_eq!(info.height, 2);
        assert_eq!(&decoded[..info.buffer_size()], &pixels[..]);
    }

    #[test]
    fn rejects_pixels_that_do_not_match_the_size() {
        assert!(encode_png(&[0u8; 3], 1, 1).is_none());
        assert!(encode_png(&[0u8; 16], 2, 3).is_none());
    }

    #[test]
    fn rejects_a_zero_sized_frame() {
        assert!(encode_png(&[], 0, 0).is_none());
    }
}
