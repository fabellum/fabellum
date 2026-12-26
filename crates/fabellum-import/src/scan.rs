// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Line scanning: significant lines with indentation and 1-based numbers.

/// One significant line of a Ren'Py script.
pub(super) struct Line {
    /// 1-based position in the source.
    pub number: usize,
    /// Indentation in columns; a tab counts as 4.
    pub indent: usize,
    /// The line without leading or trailing whitespace.
    pub text: String,
}

/// Splits `source` into significant lines: blank and comment-only lines are
/// dropped, inline comments are cut, and a tab in the indentation counts as
/// 4 columns.
pub(super) fn scan(source: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for (index, raw) in source.lines().enumerate() {
        // A UTF-8 BOM (U+FEFF) prefixes many Windows-authored `.rpy` files;
        // it is not whitespace, so without stripping it a leading comment or
        // statement is misread as an unsupported line.
        let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
        let trimmed = raw.trim_start();
        let indent = raw[..raw.len() - trimmed.len()]
            .chars()
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum();
        let text = strip_inline_comment(trimmed.trim_end());
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        lines.push(Line {
            number: index + 1,
            indent,
            text: text.to_string(),
        });
    }
    lines
}

/// Cuts an inline `#` comment from a line, ignoring `#` characters inside
/// single- or double-quoted strings (backslash escapes apply inside). A
/// line whose content is only a comment reduces to the empty string, so
/// the caller drops it like any other blank line.
fn strip_inline_comment(text: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (index, ch) in text.char_indices() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == open {
                quote = None;
            }
        } else if ch == '#' {
            return text[..index].trim_end();
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::scan;

    #[test]
    fn drops_blank_and_comment_lines() {
        let lines = scan("a\n\n  # hi\nb\n");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "a");
        assert_eq!(lines[1].text, "b");
    }

    #[test]
    fn counts_tab_indentation_as_four_columns() {
        let lines = scan("\t\tx\n    y\n");
        assert_eq!(lines[0].indent, 8);
        assert_eq!(lines[1].indent, 4);
    }

    #[test]
    fn numbers_are_one_based_and_text_is_trimmed() {
        let lines = scan("a\n  b  \n");
        assert_eq!(lines[0].number, 1);
        assert_eq!(lines[1].number, 2);
        assert_eq!(lines[1].indent, 2);
        assert_eq!(lines[1].text, "b");
    }

    #[test]
    fn strips_a_utf8_bom_from_the_first_line() {
        let lines = scan("\u{feff}label start:\n    mei \"hi\"\n");
        assert_eq!(lines[0].text, "label start:");
        assert_eq!(lines[0].indent, 0);
    }

    #[test]
    fn a_bom_prefixed_comment_line_is_dropped() {
        let lines = scan("\u{feff}# TODO: translation\nlabel start:\n");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "label start:");
    }

    #[test]
    fn strips_inline_comments_outside_strings() {
        let lines = scan("if x: # guard\n    return # done\n");
        assert_eq!(lines[0].text, "if x:");
        assert_eq!(lines[1].text, "return");
    }

    #[test]
    fn keeps_hash_characters_inside_strings() {
        let lines = scan("narrator \"a # b\"\nmei 'c # d'\n");
        assert_eq!(lines[0].text, "narrator \"a # b\"");
        assert_eq!(lines[1].text, "mei 'c # d'");
    }

    #[test]
    fn an_escaped_quote_does_not_end_the_string() {
        let lines = scan("mei \"say \\\"hi\\\" # x\"\n");
        assert_eq!(lines[0].text, "mei \"say \\\"hi\\\" # x\"");
    }

    #[test]
    fn a_line_reduced_to_only_a_comment_by_stripping_is_dropped() {
        let lines = scan("label start:\n    # whole line\n");
        assert_eq!(lines.len(), 1);
    }

    #[test]
    fn a_bom_prefixed_statement_is_mapped_not_dropped() {
        let lines = scan("label start:\n\u{feff}define e = Character(\"Eileen\")\n");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].text, "define e = Character(\"Eileen\")");
    }
}
