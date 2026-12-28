// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Small pure helpers for splitting and inspecting Ren'Py source lines.

mod define;
mod escape;
mod expr;

pub(super) use define::{AssignOp, map_literal_value, simple_assign, split_assign, strip_priority};
pub(super) use escape::{escapes_known, normalize_string, normalize_strings};
pub(super) use expr::map_expression;

/// Splits a line into its first word (without a trailing colon) and the rest.
pub(super) fn split_first_word(text: &str) -> (&str, &str) {
    let (head, tail) = match text.find(char::is_whitespace) {
        Some(index) => (&text[..index], text[index..].trim()),
        None => (text, ""),
    };
    (head.strip_suffix(':').unwrap_or(head), tail)
}

/// Finds the first string literal, returning it with its quotes and the byte
/// range that follows it. Backslash escapes are skipped.
pub(super) fn find_string_span(text: &str) -> Option<(&str, usize, usize)> {
    let start = text.find(['"', '\''])?;
    let quote = text.as_bytes()[start];
    let bytes = text.as_bytes();
    let mut index = start + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 2,
            c if c == quote => return Some((&text[start..=index], start, index + 1)),
            _ => index += 1,
        }
    }
    None
}

/// True when `text` opens with an identifier character, i.e. it is dialogue
/// rather than a string literal or a reserved keyword.
pub(super) fn is_ident_start(text: &str) -> bool {
    text.chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
}

/// True when `name` is a plausible label or variable name.
pub(super) fn is_label_name(name: &str) -> bool {
    name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// True when `name` can introduce a definition: a non-empty identifier that
/// starts with a letter or underscore. Unlike [`is_label_name`] it rejects
/// numbers and empty strings, and unlike a bare `is_ident_start` it rejects
/// expressions such as `Move(1, 2)`.
pub(super) fn is_definition_name(name: &str) -> bool {
    is_ident_start(name) && is_label_name(name)
}

/// Maps a Ren'Py display name to a Fabellum identifier word. Hyphenated
/// tags (`splash-glitch2`) are common in glitch-style images, but a
/// Fabellum identifier cannot contain a hyphen, so each `-` becomes `_`;
/// the definition and every reference go through the same mapping, so
/// the lookup keys keep matching. Returns `None` when the result is not
/// a plain identifier (a digit-leading tag, an expression such as
/// `Move(1, 2)`).
pub(super) fn normalize_display_name(word: &str) -> Option<String> {
    let normalized = word.replace('-', "_");
    is_definition_name(&normalized).then_some(normalized)
}

/// Splits `text` (everything after `image`) at the first `=` outside string
/// literals, returning the trimmed name and value parts. Backslash escapes
/// inside strings are skipped. Returns `None` when there is no unquoted `=`.
pub(super) fn split_image_assign(text: &str) -> Option<(&str, &str)> {
    let bytes = text.as_bytes();
    let mut quote: Option<u8> = None;
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' if quote.is_some() => index += 2,
            c if quote.is_none() && (c == b'"' || c == b'\'') => quote = Some(c),
            c if Some(c) == quote => quote = None,
            b'=' if quote.is_none() => {
                return Some((text[..index].trim(), text[index + 1..].trim()));
            }
            _ => {}
        }
        index += 1;
    }
    None
}

/// True when `rhs` is a call to `Character(...)`, i.e. a Ren'Py character
/// definition rather than a plain value.
pub(super) fn is_character_call(rhs: &str) -> bool {
    rhs.trim_start()
        .strip_prefix("Character")
        .is_some_and(|rest| rest.trim_start().starts_with('('))
}

/// True when the whole text is one string literal whose escapes Fabellum
/// knows.
pub(super) fn is_fbl_string(text: &str) -> bool {
    let Some((span, start, end)) = find_string_span(text) else {
        return false;
    };
    start == 0 && end == text.len() && escapes_known(span)
}

/// True when the whole text is a number Fabellum lexes: an optional `-`,
/// digits with `_` separators, an optional fraction and `e`/`E` exponent,
/// and a value in the literal's range.
pub(super) fn is_fbl_number(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let int_part = digits
        .bytes()
        .take_while(|b| b.is_ascii_digit() || *b == b'_')
        .count();
    if int_part == 0 {
        return false;
    }
    let mut rest = &digits[int_part..];
    if let Some(fraction) = rest.strip_prefix('.') {
        let frac_part = fraction
            .bytes()
            .take_while(|b| b.is_ascii_digit() || *b == b'_')
            .count();
        if frac_part == 0 {
            return false;
        }
        rest = &fraction[frac_part..];
    }
    if let Some(after_e) = rest.strip_prefix(['e', 'E']) {
        let after_sign = after_e.strip_prefix(['+', '-']).unwrap_or(after_e);
        let exp_part = after_sign.bytes().take_while(u8::is_ascii_digit).count();
        if exp_part == 0 {
            return false;
        }
        rest = &after_sign[exp_part..];
    }
    if !rest.is_empty() {
        return false;
    }
    // `_` is a separator, not a digit: parse like the Fabellum lexer does.
    let cleaned: String = digits.chars().filter(|&c| c != '_').collect();
    if cleaned.contains(['.', 'e', 'E']) {
        cleaned.parse::<f64>().is_ok_and(f64::is_finite)
    } else {
        cleaned.parse::<i64>().is_ok()
    }
}

/// Characters a Fabellum transition parser accepts inside a parenthesised
/// argument list: name characters, numbers, separators, grouping, quoted
/// strings, and the `=`, `+`, `-` operators (spec §6).
fn is_transition_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'_' | b'.' | b',' | b'(' | b')' | b' ' | b'\t' | b'"' | b'\'' | b'=' | b'+' | b'-'
        )
}

/// Captures a Ren'Py transition expression at the start of `text`: a name
/// (identifier), optionally followed by a balanced parenthesised argument
/// list such as `Dissolve(0.5, color="#fff")`; whitespace between the name
/// and the list (`Dissolve (0.1)`) is allowed, as in Python. The source
/// slice is returned verbatim, so the caller emits the transition exactly
/// as written.
///
/// Returns `None` when `text` does not start with an identifier, when the
/// argument list never closes, or when it contains something Fabellum
/// cannot lex (a subscript, a comparison, a member-access dot, …); the
/// caller then reports the clause instead of emitting output Fabellum
/// would reject. Quotes are
/// tracked, so a parenthesis inside a string literal does not end the list.
pub(super) fn take_transition(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let first = *bytes.first()?;
    if !first.is_ascii_alphabetic() && first != b'_' {
        return None;
    }
    let mut end = 1;
    while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
        end += 1;
    }
    // Whitespace between the name and the argument list is fine — Ren'Py
    // (like Python) parses `Dissolve (0.1)` as a call, so katawashoujo's
    // `with Dissolve (0.1)` is one parameterised transition.
    let mut arg = end;
    while matches!(bytes.get(arg), Some(b' ' | b'\t')) {
        arg += 1;
    }
    if bytes.get(arg) != Some(&b'(') {
        // A bare name: the transition is the identifier itself, and it must
        // end the text or be followed by whitespace — `Foo[1]` is a dynamic
        // transition Fabellum cannot represent.
        if !matches!(bytes.get(end), None | Some(b' ' | b'\t')) {
            return None;
        }
        return Some(&text[..end]);
    }
    let mut depth = 1i32;
    let mut quote: Option<u8> = None;
    let mut escaped = false;
    end = arg + 1;
    while end < bytes.len() {
        let byte = bytes[end];
        if escaped {
            escaped = false;
        } else if byte == b'\\' && quote.is_some() {
            escaped = true;
        } else if let Some(open) = quote {
            if byte == open {
                quote = None;
            }
        } else if byte == b'"' || byte == b'\'' {
            quote = Some(byte);
        } else if byte == b'(' {
            depth += 1;
        } else if byte == b')' {
            depth -= 1;
            if depth == 0 {
                return Some(&text[..=end]);
            }
        } else if byte == b'.' && !bytes.get(end + 1).is_some_and(u8::is_ascii_digit) {
            // A dot is part of a transition only inside a number (`3.5`,
            // `.5`); member access (`datetime.datetime.now()`) is not
            // lexable in Fabellum.
            return None;
        } else if !is_transition_char(byte) {
            return None;
        }
        end += 1;
    }
    None
}

/// Scans one line of text in a single pass and returns the net balance of
/// all three delimiter kinds — `()`, `[]`, `{}` — plus whether the line ends
/// inside a string literal. Each open delimiter adds one to the balance, each
/// close removes one. Quotes, delimiters, and escapes inside string literals
/// are handled, so a multi-line expression (`= {` … `}`, `confirm(…`) or an
/// open string can be tracked line by line. Bytes are safe to scan directly:
/// quotes and delimiters are ASCII, and multi-byte UTF-8 sequences never
/// contain ASCII bytes.
fn scan_line(text: &str) -> (i32, bool) {
    let mut balance = 0i32;
    let mut quote: Option<u8> = None;
    let mut escaped = false;
    for &byte in text.as_bytes() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == open {
                quote = None;
            }
        } else if byte == b'"' || byte == b'\'' {
            quote = Some(byte);
        } else if matches!(byte, b'(' | b'[' | b'{') {
            balance += 1;
        } else if matches!(byte, b')' | b']' | b'}') {
            balance -= 1;
        }
    }
    (balance, quote.is_some())
}

/// Net balance of all three delimiter kinds of one line of text; see
/// [`scan_line`].
pub(super) fn delim_balance(text: &str) -> i32 {
    scan_line(text).0
}

/// True when the line ends inside a `'…'`/`"…"` string literal: the string
/// is left open, so this physical line is the first half of a string that
/// continues on the next line.
pub(super) fn quote_open(text: &str) -> bool {
    scan_line(text).1
}

/// Strips Ren'Py translation wrappers — `_(…)` and `_p(…)` — from a whole
/// expression, returning the inner expression and whether anything was
/// stripped. Wrappers may nest; every layer is removed. A wrapper only
/// counts when it spans the entire expression.
pub(super) fn strip_translation_wrapper(rhs: &str) -> (String, bool) {
    let mut current = rhs.trim();
    let mut stripped = false;
    while let Some(inner) = unwrap_wrapper(current) {
        current = inner.trim();
        stripped = true;
    }
    (current.to_string(), stripped)
}

/// If `text` is exactly a `_p(…)` or `_()` wrapper with balanced parens,
/// returns the inner expression. The parens must balance outside string
/// literals, and the closing paren must end the text.
fn unwrap_wrapper(text: &str) -> Option<&str> {
    let body = text
        .strip_prefix("_p(")
        .or_else(|| text.strip_prefix("_("))?;
    // `depth` counts the wrapper's own opening paren, already consumed.
    let mut depth = 1i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (index, ch) in body.char_indices() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == open {
                quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
            if depth == 0 {
                return (index == body.len() - 1).then_some(&body[..index]);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{
        delim_balance, is_character_call, is_definition_name, quote_open, split_image_assign,
        strip_translation_wrapper, take_transition,
    };

    #[test]
    fn definition_names_are_plain_identifiers() {
        assert!(is_definition_name("center"));
        assert!(is_definition_name("_x"));
        assert!(is_definition_name("Move2"));
        assert!(!is_definition_name(""));
        assert!(!is_definition_name("123"));
        assert!(!is_definition_name("Move(1, 2)"));
        assert!(!is_definition_name("left center"));
    }

    #[test]
    fn splits_image_assignments_at_the_first_top_level_equals() {
        assert_eq!(
            split_image_assign("bg street = \"a.png\""),
            Some(("bg street", "\"a.png\""))
        );
        assert_eq!(
            split_image_assign("x = \"a = b.png\""),
            Some(("x", "\"a = b.png\""))
        );
        assert_eq!(split_image_assign("x"), None);
    }

    #[test]
    fn detects_character_calls() {
        assert!(is_character_call("Character(\"Eileen\")"));
        assert!(is_character_call("Character (\"Eileen\")"));
        assert!(is_character_call("  Character()"));
    }

    #[test]
    fn plain_values_and_similar_names_are_not_character_calls() {
        assert!(!is_character_call("0"));
        assert!(!is_character_call("3.5"));
        assert!(!is_character_call("Character_count"));
        assert!(!is_character_call("character"));
        assert!(!is_character_call("(5 + 3)"));
    }

    #[test]
    fn strips_translation_wrappers() {
        assert_eq!(
            strip_translation_wrapper("_p(\"Hello.\")"),
            ("\"Hello.\"".to_string(), true)
        );
        assert_eq!(
            strip_translation_wrapper("_('x')"),
            ("'x'".to_string(), true)
        );
        assert_eq!(
            strip_translation_wrapper("plain"),
            ("plain".to_string(), false)
        );
    }

    #[test]
    fn strips_nested_translation_wrappers() {
        assert_eq!(
            strip_translation_wrapper("_( _(\"x\") )"),
            ("\"x\"".to_string(), true)
        );
    }

    #[test]
    fn a_wrapper_must_span_the_whole_expression() {
        assert_eq!(
            strip_translation_wrapper("f(_(\"x\"))"),
            ("f(_(\"x\"))".to_string(), false)
        );
        assert_eq!(
            strip_translation_wrapper("_p(\"a\") + _p(\"b\")"),
            ("_p(\"a\") + _p(\"b\")".to_string(), false)
        );
    }

    #[test]
    fn parens_and_escapes_inside_wrapped_strings_do_not_confuse_the_balance() {
        assert_eq!(
            strip_translation_wrapper("_(\"a(b\\\"c\")"),
            ("\"a(b\\\"c\"".to_string(), true)
        );
    }

    #[test]
    fn delim_balance_counts_brackets_braces_and_parens() {
        assert_eq!(delim_balance("{"), 1);
        assert_eq!(delim_balance("[1,"), 1);
        assert_eq!(delim_balance("(a)"), 0);
        assert_eq!(delim_balance("}"), -1);
        assert_eq!(delim_balance("[{()}]"), 0);
    }

    #[test]
    fn delim_balance_ignores_delims_inside_strings_and_escapes() {
        assert_eq!(delim_balance("confirm("), 1);
        assert_eq!(delim_balance("a(b)c"), 0);
        assert_eq!(delim_balance("f(\"(\")"), 0);
        assert_eq!(delim_balance("f(\"{\")"), 0);
        assert_eq!(delim_balance("f(\"a\\\"b\")"), 0);
    }

    #[test]
    fn a_string_open_at_the_end_of_a_line_is_reported() {
        assert!(quote_open("\"We walked to school and"));
        assert!(quote_open("mei \"Hello"));
        assert!(quote_open("'single"));
    }

    #[test]
    fn a_closed_string_leaves_the_line_without_an_open_quote() {
        assert!(!quote_open("\"done\""));
        assert!(!quote_open("'x' + 'y'"));
        assert!(!quote_open("f(\"a\\\"b\")"));
    }

    #[test]
    fn an_escaped_quote_does_not_close_the_string() {
        assert!(quote_open("f(\"a\\\""));
        assert!(!quote_open("f(\"a\\\"\")"));
    }

    #[test]
    fn transitions_are_a_name_or_a_name_with_a_parenthesised_list() {
        assert_eq!(take_transition("dissolve"), Some("dissolve"));
        assert_eq!(take_transition("Dissolve(0.1)"), Some("Dissolve(0.1)"));
        assert_eq!(
            take_transition("Fade(0.5, 0.2, 3.0, color=\"#fff\")"),
            Some("Fade(0.5, 0.2, 3.0, color=\"#fff\")")
        );
        assert_eq!(take_transition("Move((1, 2), 3)"), Some("Move((1, 2), 3)"));
    }

    #[test]
    fn a_transition_stops_at_the_first_word_after_it() {
        assert_eq!(take_transition("dissolve behind"), Some("dissolve"));
        assert_eq!(take_transition("Dissolve(0.1) x"), Some("Dissolve(0.1)"));
    }

    #[test]
    fn a_spaced_parenthesis_is_still_a_parameterised_transition() {
        // Ren'Py parses `Dissolve (0.1)` as a call — whitespace between
        // the name and the argument list does not split the transition.
        assert_eq!(take_transition("Dissolve (0.1)"), Some("Dissolve (0.1)"));
        assert_eq!(take_transition("Pause (1.0) x"), Some("Pause (1.0)"));
        assert_eq!(take_transition("Dissolve  (0.1)"), Some("Dissolve  (0.1)"));
    }

    #[test]
    fn an_unsupported_or_unterminated_transition_is_rejected() {
        assert_eq!(take_transition("Foo[1]"), None);
        assert_eq!(take_transition("Dissolve(0.1"), None);
        assert_eq!(take_transition("1abc"), None);
        assert_eq!(take_transition(""), None);
        assert_eq!(take_transition("\"dissolve\""), None);
    }

    #[test]
    fn a_dot_is_a_transition_only_as_part_of_a_number() {
        // DDLC's splash.rpy computes a duration at runtime; the member-access
        // dot (`datetime.datetime`) is not lexable in Fabellum, so the clause
        // is rejected instead of emitted as output that would not compile.
        assert_eq!(
            take_transition(
                "Dissolve(max(0, 3.5 - (datetime.datetime.now() - starttime).total_seconds()), alpha=True)"
            ),
            None
        );
        // Float dots still pass: between digits, and leading (`.5`).
        assert_eq!(take_transition("Dissolve(3.5)"), Some("Dissolve(3.5)"));
        assert_eq!(take_transition("Dissolve(.5)"), Some("Dissolve(.5)"));
    }

    #[test]
    fn a_parenthesis_inside_a_string_does_not_end_the_list() {
        assert_eq!(
            take_transition("Move(\"a)b\", 2)"),
            Some("Move(\"a)b\", 2)")
        );
    }
}
