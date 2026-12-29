// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The bundled default font.
//!
//! macroquad's built-in font (`ProggyClean`) covers only 256 codepoints — no
//! em/en dashes, curly quotes, ellipsis, guillemets, and no Cyrillic at all —
//! so those characters rasterize as empty squares. Fabellum ships `DejaVu
//! Sans` Regular instead (Bitstream Vera license, see `assets/fonts/LICENSE`),
//! the same default font family Ren'Py uses, and renders every string with it.

use std::sync::OnceLock;

use fontdue::{Font as RasterFont, FontSettings};

/// `DejaVu Sans` Regular, embedded at compile time.
pub(crate) const FONT_BYTES: &[u8] = include_bytes!("../assets/fonts/DejaVuSans.ttf");

/// Parses the bundled font once and caches it for the process lifetime.
pub(crate) fn raster_font() -> &'static RasterFont {
    static FONT: OnceLock<RasterFont> = OnceLock::new();
    FONT.get_or_init(|| {
        RasterFont::from_bytes(FONT_BYTES, FontSettings::default())
            .expect("the bundled DejaVu Sans parses")
    })
}

/// The vertical ink band of text at `size` pixels: the ascent above the
/// baseline and the descent below it (positive — fontdue reports the descent
/// as a negative number).
#[must_use]
pub(crate) fn metrics(size: f32) -> (f32, f32) {
    let line = raster_font()
        .horizontal_line_metrics(size)
        .expect("the bundled font reports line metrics");
    (line.ascent, -line.descent)
}

#[cfg(test)]
mod tests {
    use super::raster_font;

    #[test]
    fn the_bundled_font_covers_punctuation_and_cyrillic() {
        // Regression: macroquad's built-in font lacks em/en dashes, curly
        // quotes, the ellipsis, guillemets, and all Cyrillic, which rendered
        // as empty squares — fatal for localized stories.
        let font = raster_font();
        for ch in [
            '-', '—', '–', '\'', '\'', '"', '"', '…', '«', '»', 'А', 'я', 'ё', 'Ё', 'ж', 'A', 'z',
            '0',
        ] {
            assert!(font.has_glyph(ch), "the bundled font lacks {ch:?}");
        }
    }

    #[test]
    fn metrics_report_a_positive_ascent_and_descent() {
        let (ascent, descent) = super::metrics(24.0);
        assert!(ascent > 0.0, "ascent must be positive, got {ascent}");
        assert!(descent > 0.0, "descent must be positive, got {descent}");
    }
}
