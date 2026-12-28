// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

/// Renders a Rust string literal, re-escaping content the lexer unescaped.
pub(super) fn rust_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Renders a float literal. Non-finite values (an overflowing literal such
/// as `1e999`) have no Rust literal form — `format!` gives `inf`, and
/// appending `.0` would yield `inf.0`, an unknown identifier (E0425) — so
/// they emit as the runtime constants. NaN is unreachable from source: the
/// lexer has no nan/inf keywords and only digit strings reach this function.
pub(super) fn rust_float(value: f64) -> String {
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "f64::NEG_INFINITY".to_string()
        } else {
            "f64::INFINITY".to_string()
        };
    }
    let rendered = format!("{value}");
    if rendered.contains('.') || rendered.contains('e') {
        rendered
    } else {
        format!("{rendered}.0")
    }
}
/// Wraps an optional detail as a `Some(..)`/`None` Rust literal argument.
pub(super) fn option_literal(value: Option<&str>) -> String {
    value.map_or_else(
        || "None".to_string(),
        |v| format!("Some({})", rust_string(v)),
    )
}
