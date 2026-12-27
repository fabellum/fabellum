// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Mapping the value of a `$` statement: a Ren'Py expression to Fabellum
//! Script.

use std::collections::HashSet;

use super::{escapes_known, find_string_span, is_fbl_number};

/// Maps a Ren'Py expression to Fabellum Script.
///
/// Only the subset both languages share maps: arithmetic (`+ - * / %`),
/// comparisons (`== != < > <= >=`), `and`/`or`/`not`, parentheses, string
/// and number literals, and variables the program already declared. Python
/// booleans become Fabellum literals (`True` → `true`); every other token
/// keeps its original text, so spacing survives. Returns `None` for anything
/// Fabellum cannot express — calls, lists, dicts, dotted names, `None`,
/// f-strings, undeclared variables, operators outside the shared subset —
/// which the importer skips with a warning rather than emits verbatim,
/// because the output would not compile.
pub(crate) fn map_expression(expr: &str, declared: &HashSet<String>) -> Option<String> {
    let mut out = String::with_capacity(expr.len());
    let mut rest = expr;
    // A value token (identifier, literal, closing paren) cannot be followed
    // by `(` — that would be a call — or by another string, which Fabellum
    // does not parse as one expression.
    let mut after_value = false;
    while !rest.is_empty() {
        let byte = rest.as_bytes()[0];
        if byte.is_ascii_whitespace() {
            out.push(byte as char);
            rest = &rest[1..];
            continue;
        }
        if after_value && matches!(byte, b'(' | b'"' | b'\'') {
            return None;
        }
        let (used, text, is_value) = scan_token(rest, declared)?;
        out.push_str(text);
        rest = &rest[used..];
        after_value = is_value || byte == b')';
    }
    Some(out)
}

/// Scans the token at the start of `rest`, returning its byte length, mapped
/// text, and whether it is a value token (identifier, literal, boolean).
/// Returns `None` for anything outside the shared subset.
fn scan_token<'a>(rest: &'a str, declared: &HashSet<String>) -> Option<(usize, &'a str, bool)> {
    let first = rest.chars().next()?;
    if first.is_alphabetic() || first == '_' {
        return scan_word(rest, declared);
    }
    if first.is_ascii_digit() {
        return scan_number(rest);
    }
    if first == '"' || first == '\'' {
        return scan_string(rest);
    }
    scan_operator(rest)
}

/// Scans a leading identifier: `True`/`False` map to Fabellum booleans,
/// `and`/`or`/`not` pass through, and any other word must be a declared
/// variable.
fn scan_word<'a>(rest: &'a str, declared: &HashSet<String>) -> Option<(usize, &'a str, bool)> {
    let end = rest
        .char_indices()
        .take_while(|&(_, ch)| ch.is_alphanumeric() || ch == '_')
        .last()
        .map_or(0, |(index, ch)| index + ch.len_utf8());
    let word = &rest[..end];
    match word {
        "True" => Some((end, "true", true)),
        "False" => Some((end, "false", true)),
        "and" | "or" | "not" => Some((end, word, false)),
        _ if declared.contains(word) => Some((end, word, true)),
        _ => None,
    }
}

/// Scans a leading number in the Fabellum grammar — digit separators,
/// fraction, `e`/`E` exponent — and checks its range.
fn scan_number(rest: &str) -> Option<(usize, &str, bool)> {
    let digit_run = |from: usize, allow_separator: bool| {
        rest[from..]
            .bytes()
            .take_while(|b| b.is_ascii_digit() || (allow_separator && *b == b'_'))
            .count()
    };
    let mut end = digit_run(0, true);
    if rest[end..].starts_with('.') {
        let fraction = digit_run(end + 1, true);
        if fraction > 0 {
            end += 1 + fraction;
        }
    }
    let mut exponent = end;
    if rest[exponent..].starts_with(['e', 'E']) {
        exponent += 1;
        if rest[exponent..].starts_with(['+', '-']) {
            exponent += 1;
        }
        let digits = digit_run(exponent, false);
        if digits > 0 {
            end = exponent + digits;
        }
    }
    let text = &rest[..end];
    is_fbl_number(text).then_some((end, text, true))
}

/// Scans a leading string literal: it must use only escapes Fabellum
/// decodes, and not be triple-quoted (Fabellum has no triple-quoted
/// strings, and adjacent literals are not one expression).
fn scan_string(rest: &str) -> Option<(usize, &str, bool)> {
    let (span, _, end) = find_string_span(rest)?;
    if !escapes_known(span) {
        return None;
    }
    let quote = rest.chars().next()?;
    if rest[end..].starts_with(quote) {
        return None;
    }
    Some((end, span, true))
}

/// Scans a leading operator from the subset both languages share. Two-
/// character operators are checked first so `<=` wins over `<`; floor
/// division, power, and the shifts are valid Python but not in the subset.
fn scan_operator(rest: &str) -> Option<(usize, &str, bool)> {
    if matches!(rest.get(..2), Some("==" | "!=" | "<=" | ">=")) {
        return Some((2, &rest[..2], false));
    }
    if matches!(rest.get(..2), Some("//" | "**" | ">>" | "<<")) {
        return None;
    }
    for operator in ["+", "-", "*", "/", "%", "<", ">", "(", ")"] {
        if rest.starts_with(operator) {
            return Some((1, operator, false));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::map_expression;
    use std::collections::HashSet;

    fn declared(names: &[&str]) -> HashSet<String> {
        names.iter().map(|name| (*name).to_string()).collect()
    }

    #[test]
    fn the_shared_subset_maps_unchanged() {
        let declared = declared(&["base", "score", "ready", "power"]);
        assert_eq!(
            map_expression("base + 1", &declared).as_deref(),
            Some("base + 1")
        );
        assert_eq!(
            map_expression("score * 2", &declared).as_deref(),
            Some("score * 2")
        );
        assert_eq!(
            map_expression("ready and (power > 0)", &declared).as_deref(),
            Some("ready and (power > 0)")
        );
        assert_eq!(
            map_expression("not score", &declared).as_deref(),
            Some("not score")
        );
        assert_eq!(map_expression("-1", &declared).as_deref(), Some("-1"));
        assert_eq!(map_expression("1_000", &declared).as_deref(), Some("1_000"));
        assert_eq!(
            map_expression(
                "score >= 1 && score <= 10".replace("&&", "and").as_str(),
                &declared
            )
            .as_deref(),
            Some("score >= 1 and score <= 10")
        );
        assert_eq!(
            map_expression("\"a\" + 'b'", &declared).as_deref(),
            Some("\"a\" + 'b'")
        );
    }

    #[test]
    fn python_booleans_become_fbl_literals() {
        let declared = declared(&["ready"]);
        assert_eq!(map_expression("True", &declared).as_deref(), Some("true"));
        assert_eq!(map_expression("False", &declared).as_deref(), Some("false"));
        assert_eq!(
            map_expression("ready and True", &declared).as_deref(),
            Some("ready and true")
        );
    }

    #[test]
    fn anything_fabellum_cannot_express_does_not_map() {
        let declared = declared(&["x"]);
        assert_eq!(map_expression("y + 1", &declared), None);
        assert_eq!(map_expression("None", &declared), None);
        assert_eq!(map_expression("random()", &declared), None);
        assert_eq!(map_expression("x (1)", &declared), None);
        assert_eq!(map_expression("[1, 2]", &declared), None);
        assert_eq!(map_expression("{\"a\": 1}", &declared), None);
        assert_eq!(map_expression("persistent.x", &declared), None);
        assert_eq!(map_expression("x // 2", &declared), None);
        assert_eq!(map_expression("x ** 2", &declared), None);
        assert_eq!(map_expression("x >> 1", &declared), None);
        assert_eq!(map_expression("x if y else 1", &declared), None);
        assert_eq!(map_expression("\"\"\"a\"\"\"", &declared), None);
        assert_eq!(map_expression("\"a\" \"b\"", &declared), None);
        assert_eq!(map_expression("\"tab\\qhere\"", &declared), None);
        assert_eq!(
            map_expression("\"a\\tb\"", &declared).as_deref(),
            Some("\"a\\tb\"")
        );
    }
}
