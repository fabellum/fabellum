// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Small pure helpers for splitting and inspecting Ren'Py source lines.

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

/// If `text` (everything after a `$`) is a plain `name = rhs` assignment — not
/// a comparison (`==`) or a compound operator (`+=`, `-=`, …) — returns the
/// variable name and the right-hand side.
pub(super) fn simple_assign(text: &str) -> Option<(String, String)> {
    let mut chars = text.char_indices().peekable();
    let (start, first) = chars.next()?;
    if !first.is_alphabetic() && first != '_' {
        return None;
    }
    let mut end = start + first.len_utf8();
    while let Some(&(index, c)) = chars.peek() {
        if c.is_alphanumeric() || c == '_' {
            end = index + c.len_utf8();
            chars.next();
        } else {
            break;
        }
    }
    let name = &text[..end];
    let rest = text[end..].trim_start();
    if !rest.starts_with('=') || rest.starts_with("==") || rest.starts_with("=>") {
        return None;
    }
    let rhs = rest[1..].trim();
    if rhs.is_empty() {
        return None;
    }
    Some((name.to_string(), rhs.to_string()))
}

/// Drops a Ren'Py init priority (`-2`, `100`) from the start of a
/// `define`/`default` tail. Fabellum Script has no init priorities — `let`s
/// run in source order — and only literal values map, so the priority only
/// loses ordering and the definition still maps.
pub(super) fn strip_priority(tail: &str) -> &str {
    let mut rest = tail.trim_start();
    if let Some(after_sign) = rest.strip_prefix('-') {
        rest = after_sign;
    }
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return tail;
    }
    let after = &rest[digits..];
    match after.chars().next() {
        Some(c) if c.is_whitespace() => after.trim_start(),
        _ => tail,
    }
}

/// Normalizes a `define`/`default` value to a Fabellum Script literal:
/// `True`/`False` become `true`/`false`, and number and string literals
/// pass through when Fabellum can lex them — the same number grammar
/// (`_` digit separators, fraction, `e`/`E` exponent) and string escapes
/// limited to `\n`, `\"`, `\'`, `\\`. Returns `None` for values a `let`
/// cannot carry — lists, dicts, calls, `None`, variable references,
/// arithmetic — which the importer skips with a warning rather than emits
/// verbatim (the output would not compile).
pub(super) fn map_literal_value(rhs: &str) -> Option<String> {
    let rhs = rhs.trim();
    match rhs {
        "True" => return Some("true".to_string()),
        "False" => return Some("false".to_string()),
        _ => {}
    }
    (is_fbl_string(rhs) || is_fbl_number(rhs)).then(|| rhs.to_string())
}

/// True when the whole text is one string literal whose escapes Fabellum
/// knows.
fn is_fbl_string(text: &str) -> bool {
    let Some((span, start, end)) = find_string_span(text) else {
        return false;
    };
    start == 0 && end == text.len() && escapes_known(span)
}

/// True when every `\X` in a closed string literal is one of `\n`, `\"`,
/// `\'`, `\\` — the escapes the Fabellum lexer decodes.
fn escapes_known(literal: &str) -> bool {
    let mut chars = literal.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' && !matches!(chars.next(), Some('n' | '"' | '\'' | '\\')) {
            return false;
        }
    }
    true
}

/// True when the whole text is a number Fabellum lexes: an optional `-`,
/// digits with `_` separators, an optional fraction and `e`/`E` exponent,
/// and a value in the literal's range.
fn is_fbl_number(text: &str) -> bool {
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
        delim_balance, is_character_call, is_definition_name, map_literal_value, quote_open,
        split_image_assign, strip_priority, strip_translation_wrapper,
    };

    #[test]
    fn priorities_are_dropped_from_the_front_of_a_tail() {
        assert_eq!(strip_priority("-2 x = 1"), "x = 1");
        assert_eq!(strip_priority("100 x = 1"), "x = 1");
        assert_eq!(strip_priority("x = 1"), "x = 1");
        assert_eq!(strip_priority("-2x = 1"), "-2x = 1");
        assert_eq!(strip_priority("-"), "-");
    }

    #[test]
    fn literal_values_map_to_themselves_and_booleans_lower_case() {
        assert_eq!(map_literal_value("42").as_deref(), Some("42"));
        assert_eq!(map_literal_value("-3.5").as_deref(), Some("-3.5"));
        assert_eq!(map_literal_value("1e5").as_deref(), Some("1e5"));
        assert_eq!(map_literal_value("1_000").as_deref(), Some("1_000"));
        assert_eq!(map_literal_value("\"a\"").as_deref(), Some("\"a\""));
        assert_eq!(map_literal_value("'a'").as_deref(), Some("'a'"));
        assert_eq!(map_literal_value("True").as_deref(), Some("true"));
        assert_eq!(map_literal_value("False").as_deref(), Some("false"));
    }

    #[test]
    fn values_a_let_cannot_carry_do_not_map() {
        assert_eq!(map_literal_value("[1, 2]"), None);
        assert_eq!(map_literal_value("{\"a\": 1}"), None);
        assert_eq!(map_literal_value("fn(1)"), None);
        assert_eq!(map_literal_value("None"), None);
        assert_eq!(map_literal_value("other"), None);
        assert_eq!(map_literal_value(".5"), None);
        assert_eq!(map_literal_value("0x10"), None);
        assert_eq!(map_literal_value("1."), None);
        assert_eq!(map_literal_value("1e"), None);
        assert_eq!(map_literal_value("+5"), None);
        assert_eq!(map_literal_value("99999999999999999999"), None);
    }

    #[test]
    fn only_the_escapes_fbl_decodes_pass_the_string_check() {
        assert_eq!(map_literal_value("\"a\\nb\"").as_deref(), Some("\"a\\nb\""));
        assert_eq!(
            map_literal_value("\"a\\\"b\\\\c\\'d\"").as_deref(),
            Some("\"a\\\"b\\\\c\\'d\"")
        );
        assert_eq!(map_literal_value("\"tab\\there\""), None);
        assert_eq!(map_literal_value("\"uni\\u0436\""), None);
    }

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
}
