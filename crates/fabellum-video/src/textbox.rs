// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Dialogue text wrapping: split long lines so the textbox stays readable.

use num_traits::ToPrimitive;
use std::cell::{Ref, RefCell};
use std::ops::Range;

#[derive(Default)]
struct Layout {
    key: Option<(u32, u16, u32)>,
    lines: Vec<Range<usize>>,
}

/// The text owns its layout. Replacing the utterance invalidates all ranges.
#[derive(Default)]
pub(crate) struct Dialogue {
    text: String,
    layout: RefCell<Layout>,
}

impl From<&str> for Dialogue {
    fn from(text: &str) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
}

impl Dialogue {
    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn lines(&self, width: f32, size: u16, dpi: f32) -> Ref<'_, [Range<usize>]> {
        let key = (width.to_bits(), size, dpi.to_bits());
        if self.layout.borrow().key != Some(key) {
            let font = crate::font::raster_font();
            let px = (f32::from(size) * dpi)
                .ceil()
                .clamp(1., f32::from(u16::MAX));
            let lines = wrap(&self.text, width * dpi, |prev, ch| {
                let glyph = font.metrics(ch, px);
                let kern = prev
                    .and_then(|left| font.horizontal_kern(left, ch, px))
                    .unwrap_or_default();
                let right = glyph.xmin.to_f32().unwrap_or_default()
                    + glyph.width.to_f32().unwrap_or_default();
                (
                    kern + glyph.advance_width,
                    kern + right.max(glyph.advance_width),
                )
            });
            self.layout.replace(Layout {
                key: Some(key),
                lines,
            });
        }
        Ref::map(self.layout.borrow(), |layout| layout.lines.as_slice())
    }
}

/// Widths are the pen advance and the right edge of the ink, including kerning.
fn wrap(
    text: &str,
    width: f32,
    measure: impl Fn(Option<char>, char) -> (f32, f32),
) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut start = 0;
    for paragraph in text.split('\n') {
        let end = start + paragraph.len();
        if start == end {
            lines.push(start..end);
        }
        while start < end {
            let mut pen = 0.;
            let mut previous = None;
            let mut space = None;
            let mut cut = end;
            for (offset, ch) in text[start..end].char_indices() {
                if offset > 0 && ch == ' ' {
                    space = Some(start + offset);
                }
                let (advance, right) = measure(previous, ch);
                if offset > 0 && pen + right > width {
                    cut = space.unwrap_or(start + offset);
                    break;
                }
                pen += advance;
                previous = Some(ch);
            }
            lines.push(start..cut);
            start = end - text[cut..end].trim_start().len();
        }
        start = end + 1;
    }
    lines
}

#[cfg(test)]
fn wrap_text(text: &str, columns: usize) -> Vec<&str> {
    wrap(text, columns.to_f32().unwrap(), |_, _| (1., 1.))
        .into_iter()
        .map(|range| &text[range])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_stays_on_one_line() {
        assert_eq!(wrap_text("Hi.", 40), vec!["Hi."]);
    }

    #[test]
    fn long_text_wraps_at_whitespace() {
        let text = "The city hums after midnight and the neon signs reflect in the puddles.";
        let lines = wrap_text(text, 20);
        assert_eq!(lines.join(" "), text);
        assert!(lines.len() > 1);
    }

    #[test]
    fn words_longer_than_the_line_are_split() {
        assert_eq!(
            wrap_text("supercalifragilistic", 5),
            vec!["super", "calif", "ragil", "istic"]
        );
    }

    #[test]
    fn wrapping_counts_characters_not_bytes() {
        assert_eq!(wrap_text("привет мир", 7), vec!["привет", "мир"]);
    }

    #[test]
    fn tiny_viewports_and_zero_size_always_make_progress() {
        let line = Dialogue::from("ЖЖЖ");
        assert_eq!(line.lines(0., 24, 1.).len(), 3);
        assert_eq!(line.lines(0., 0, 1.).len(), 3);
    }

    #[test]
    fn width_font_size_and_forced_breaks_affect_layout() {
        let line = Dialogue::from("WWWW\nHi");
        assert_eq!(line.lines(100., 24, 1.).len(), 2);
        assert_eq!(line.lines(50., 24, 1.).len(), 3);
        assert_eq!(line.lines(100., 48, 2.).len(), 3);
        assert_eq!(line.lines(100., 24, 1.).len(), 2);
    }
}

#[test]
fn long_utf8_words_wrap_without_losing_text() {
    let text = "Ж🌳".repeat(25_000);
    let lines = wrap_text(&text, 79);
    assert_eq!(lines.concat(), text);
    assert_eq!(lines.len(), 50_000_usize.div_ceil(79));
    assert_eq!(wrap_text("😀 😀😀", 3), ["😀", "😀😀"]);
}

#[test]
fn wide_letters_need_more_lines_than_narrow_ones() {
    let lines = |text: &str| Dialogue::from(text).lines(100., 24, 1.).len();
    assert_eq!(lines("WWWWWWWW"), 2);
    assert_eq!(lines("iiiiiiii"), 1);
}
