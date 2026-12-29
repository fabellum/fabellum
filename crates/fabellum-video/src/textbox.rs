// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Dialogue text wrapping: split long lines so the textbox stays readable.

/// Splits `text` into lines of at most `max_chars` characters, preferring
/// whitespace boundaries; over-long words are split mid-word.
pub(crate) fn wrap_text(text: &str, max_chars: usize) -> Vec<&str> {
    if text.is_empty() || max_chars == 0 {
        return vec![text];
    }
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let Some((byte_cut, _)) = rest.char_indices().nth(max_chars) else {
            lines.push(rest);
            break;
        };
        let head = &rest[..byte_cut];
        let cut = head
            .rfind(' ')
            .filter(|space| *space > 0)
            .unwrap_or(byte_cut);
        lines.push(&rest[..cut]);
        rest = rest[cut..].trim_start();
    }
    lines
}

/// Number of whole character slots that fit across `usable` pixels when each
/// slot is `char_width` pixels wide — the `max_chars` handed to [`wrap_text`].
///
/// `draw_textbox` walks the usable width slot by slot (the workspace lints
/// forbid the float→int `as` cast that would divide instead), so a `style
/// size` of 0 or less makes `char_width` zero or negative and the walk spins
/// forever, while a degenerate sliver of a slot width runs it for millions of
/// rounds. Both are cut off here: a width that is not strictly positive holds
/// no characters, and the count is capped so the GPU draw path can never hang
/// on bad style input.
pub(crate) fn char_capacity(usable: f32, char_width: f32) -> usize {
    // Far beyond any readable textbox; only a degenerate slot width reaches
    // it, so capping never changes real wrapping while bounding the walk.
    const MAX_SLOTS: usize = 4096;
    // A slot must be strictly wider than zero to hold a whole character:
    // zero and negative widths never advance the walk, and NaN is
    // incomparable (every comparison false). None of them hold a character.
    if char_width <= 0.0 || char_width.is_nan() {
        return 0;
    }
    let mut count = 0usize;
    let mut used = 0.0;
    while used + char_width <= usable && count < MAX_SLOTS {
        used += char_width;
        count += 1;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::{char_capacity, wrap_text};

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
    fn a_non_positive_slot_width_holds_no_characters() {
        // A `style size` of 0 or less makes the slot width zero or negative;
        // the capacity walk must not spin on it (AUD-06).
        assert_eq!(char_capacity(1000.0, 0.0), 0);
        assert_eq!(char_capacity(1000.0, -12.0), 0);
        assert_eq!(char_capacity(1000.0, f32::NAN), 0);
    }

    #[test]
    fn the_slot_count_fits_the_usable_width() {
        assert_eq!(char_capacity(100.0, 10.0), 10);
        assert_eq!(char_capacity(95.0, 10.0), 9);
    }

    #[test]
    fn a_degenerate_slot_width_is_capped_not_spun() {
        // A sliver of a slot width would otherwise walk millions of rounds;
        // the count is capped so the draw path can never hang (AUD-06).
        let wide = char_capacity(1000.0, 1e-6);
        let wider = char_capacity(1000.0, 1e-9);
        assert!(wide > 0);
        assert_eq!(wide, wider);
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
