// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Ren'Py string-escape normalization: rewriting Python string literals into
//! ones the Fabellum lexer accepts, keeping the text Python decodes.

use std::iter::Peekable;
use std::str::CharIndices;

use super::find_string_span;

/// A peekable cursor over a string's characters, with byte offsets.
type Chars<'a> = Peekable<CharIndices<'a>>;

/// Escapes shared by text and asset paths. Dialogue-only controls are
/// decoded separately so paths such as art\bg.png keep their backslash.
/// `\n`, `\t`, `\r`, `\"`, `\'`, `\\`.
fn is_fbl_escape(ch: char) -> bool {
    matches!(ch, 'n' | 't' | 'r' | '"' | '\'' | '\\')
}

/// True when every `\X` in a closed string literal is an escape the Fabellum
/// lexer decodes (see [`is_fbl_escape`]).
pub(crate) fn escapes_known(literal: &str) -> bool {
    let mut chars = literal.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' && !chars.next().is_some_and(is_fbl_escape) {
            return false;
        }
    }
    true
}

/// Rewrites a closed Ren'Py string literal (quotes included) into an
/// equivalent one the Fabellum lexer accepts, keeping the text Python
/// decodes:
///
/// - escapes Fabellum decodes identically (`\n`, `\t`, `\r`, `\"`, `\'`,
///   `\\`) pass through;
/// - numeric escapes (`\xNN`, `\uNNNN`, `\UNNNNNNNN`, octal `\NNN`) become
///   the character they name, re-escaped when Fabellum requires it;
/// - any other `\X` becomes `\\X` — Python keeps the backslash for unknown
///   escapes, and `\\X` is how Fabellum says "literal backslash".
///
/// A malformed numeric escape (too few digits, an invalid code point) falls
/// back to the unknown-escape rule, so the output is always lexable.
pub(crate) fn normalize_string(literal: &str) -> String {
    let mut out = String::with_capacity(literal.len());
    let mut chars = literal.char_indices().peekable();
    let Some((_, quote)) = chars.next() else {
        return String::new();
    };
    out.push(quote);
    while let Some(&(_, ch)) = chars.peek() {
        if ch == quote {
            out.push(ch);
            chars.next();
            break;
        }
        chars.next();
        if ch != '\\' {
            if ch.is_control() {
                push_decoded(&mut out, ch);
            } else {
                out.push(ch);
            }
            continue;
        }
        match chars.next() {
            Some((_, esc)) if is_fbl_escape(esc) => {
                out.push('\\');
                out.push(esc);
            }
            Some((_, 'u')) => push_numeric_escape(&mut out, &mut chars, 4, 'u'),
            Some((_, 'U')) => push_numeric_escape(&mut out, &mut chars, 8, 'U'),
            Some((_, 'x')) => push_numeric_escape(&mut out, &mut chars, 2, 'x'),
            Some((_, first @ '0'..='7')) => push_octal_escape(&mut out, &mut chars, first),
            // Python keeps the backslash for an unknown escape.
            Some((_, esc)) => {
                out.push_str("\\\\");
                out.push(esc);
            }
            None => out.push_str("\\\\"),
        }
    }
    out
}

/// Rewrites every closed string literal in `text` into its Fabellum-safe
/// form; text outside literals is untouched. Emitters run their output
/// through this, so a Ren'Py escape never reaches the Fabellum lexer raw.
/// An unterminated literal, if one reaches an emitter, passes through.
pub(crate) fn normalize_strings(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((span, start, end)) = find_string_span(rest) {
        out.push_str(&rest[..start]);
        out.push_str(&normalize_string(span));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Appends the character named by `count` hex digits after the escape
/// character (already consumed). The digits are probed on a clone: a
/// malformed escape (too few digits, an invalid code point) falls back to
/// the unknown-escape form with the digits left in the stream, so the main
/// loop emits them verbatim and the closing quote is never swallowed.
fn push_numeric_escape(out: &mut String, chars: &mut Chars, count: usize, esc: char) {
    let mut probe = chars.clone();
    let mut value: u32 = 0;
    let mut digits = 0;
    while digits < count {
        match probe.next().map(|(_, ch)| ch) {
            Some(ch) if ch.is_ascii_hexdigit() => {
                value = value * 16 + hex_value(ch);
                digits += 1;
            }
            _ => return push_unknown(out, esc),
        }
    }
    match char::from_u32(value) {
        Some(ch) => {
            *chars = probe;
            push_decoded(out, ch);
        }
        None => push_unknown(out, esc),
    }
}

/// Appends the character named by up to three octal digits (the first is
/// already consumed); Python caps octal escapes at `\377`. Digits are probed
/// on a clone, so a short escape (`\01"`) leaves the rest of the literal —
/// including the closing quote — in the stream.
fn push_octal_escape(out: &mut String, chars: &mut Chars, first: char) {
    let mut probe = chars.clone();
    let mut value: u32 = octal_value(first);
    for _ in 0..2 {
        match probe.peek().map(|&(_, ch)| ch) {
            Some(ch @ '0'..='7') => {
                value = value * 8 + octal_value(ch);
                probe.next();
            }
            _ => break,
        }
    }
    *chars = probe;
    match char::from_u32(value) {
        Some(ch) => push_decoded(out, ch),
        None => push_unknown(out, first),
    }
}

/// Appends the unknown-escape form `\\X` for an escape character `X`.
fn push_unknown(out: &mut String, esc: char) {
    out.push_str("\\\\");
    out.push(esc);
}

/// Appends a decoded character, escaping what the Fabellum lexer needs:
/// quotes, backslash, and newline/tab/carriage-return get their escape form.
fn push_decoded(out: &mut String, ch: char) {
    match ch {
        '\u{7}' => out.push_str("\\a"),
        '\u{8}' => out.push_str("\\b"),
        '\u{b}' => out.push_str("\\v"),
        '\u{c}' => out.push_str("\\f"),
        '"' => out.push_str("\\\""),
        '\'' => out.push_str("\\'"),
        '\\' => out.push_str("\\\\"),
        '\n' => out.push_str("\\n"),
        '\t' => out.push_str("\\t"),
        '\r' => out.push_str("\\r"),
        other => out.push(other),
    }
}

fn hex_value(ch: char) -> u32 {
    ch.to_digit(16).unwrap_or(0)
}

fn octal_value(ch: char) -> u32 {
    ch.to_digit(8).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::{escapes_known, normalize_string, normalize_strings};

    #[test]
    fn known_escapes_pass_through_unchanged() {
        assert_eq!(normalize_string("\"a\\nb\\tc\""), "\"a\\nb\\tc\"");
        assert_eq!(normalize_string("\"\\\"\\\\\""), "\"\\\"\\\\\"");
        assert_eq!(normalize_string("'it\\'s'"), "'it\\'s'");
    }

    #[test]
    fn an_unknown_escape_keeps_its_backslash() {
        assert_eq!(normalize_string("\"100\\%\""), "\"100\\\\%\"");
        assert_eq!(normalize_string("\"a\\qb\""), "\"a\\\\qb\"");
    }

    #[test]
    fn numeric_escapes_become_their_character() {
        assert_eq!(normalize_string("\"\\u0436\""), "\"ж\"");
        assert_eq!(normalize_string("\"\\x41\""), "\"A\"");
        assert_eq!(normalize_string("\"\\101\""), "\"A\"");
        assert_eq!(normalize_string("\"\\012\""), "\"\\n\"");
    }

    #[test]
    fn a_decoded_quote_or_backslash_is_re_escaped() {
        assert_eq!(normalize_string("\"\\x22\""), "\"\\\"\"");
        assert_eq!(normalize_string("'\\x27'"), "'\\''");
        assert_eq!(normalize_string("\"\\x5c\""), "\"\\\\\"");
    }

    #[test]
    fn a_malformed_numeric_escape_falls_back_to_the_unknown_form() {
        assert_eq!(normalize_string("\"\\u043\""), "\"\\\\u043\"");
        assert_eq!(normalize_string("\"\\uD800\""), "\"\\\\uD800\"");
        assert_eq!(normalize_string("\"\\x\""), "\"\\\\x\"");
    }

    #[test]
    fn a_fragment_normalizes_every_literal_and_leaves_the_rest_alone() {
        assert_eq!(
            normalize_strings("player \"It's not 100\\% perfect.\""),
            "player \"It's not 100\\\\% perfect.\""
        );
        assert_eq!(
            normalize_strings("if x == \"a\" or y == \"b\\%\":"),
            "if x == \"a\" or y == \"b\\\\%\":"
        );
        assert_eq!(normalize_strings("plain text"), "plain text");
        assert_eq!(
            normalize_strings("if x == \"a\" or y == \"b\\\":"),
            "if x == \"a\" or y == \"b\\\":"
        );
    }

    #[test]
    fn only_the_escapes_fbl_decodes_are_known() {
        assert!(escapes_known("\"a\\nb\\tc\""));
        assert!(escapes_known("'\\''"));
        assert!(!escapes_known("\"a\\qb\""));
        assert!(!escapes_known("\"100\\%\""));
    }
}
