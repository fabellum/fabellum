// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Frame capture: encodes raw RGBA8 pixels into PNG bytes so the GPU backend
//! can attach a thumbnail to every save.

use std::io::Cursor;

/// Encodes `pixels` (RGBA8, row-major, 4 bytes per pixel) as a PNG of
/// `width` × `height`.
///
/// Returns `None` when the buffer does not match the dimensions or the
/// encoder refuses the frame — a missing thumbnail is never fatal.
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
    use super::encode_png;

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
