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
        if rest.chars().count() <= max_chars {
            lines.push(rest);
            break;
        }
        let byte_cut = rest
            .char_indices()
            .nth(max_chars)
            .map_or(rest.len(), |(byte_index, _)| byte_index);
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

#[cfg(test)]
mod tests {
    use super::wrap_text;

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
}
