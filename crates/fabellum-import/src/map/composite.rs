// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Ren'Py `Composite(...)` image values → Fabellum composite definitions
//! (spec §4.3a).

use crate::scan::Line;
use crate::text::{find_string_span, normalize_string};

use super::Mapper;

impl Mapper {
    /// `image NAME = Composite(...)` — maps a Ren'Py composite to a Fabellum
    /// composite definition. Failures warn with a message naming `Composite`
    /// and skip the definition, like every other unmapped `image`.
    pub(super) fn composite_image(&mut self, line: &Line, words: &[String], value: &str) {
        match composite_expression(value) {
            Ok(expr) => self
                .defines
                .push(format!("image {} = {expr}", words.join(" "))),
            Err(reason) => {
                self.warn(line, &format!("`image` skipped; Composite {reason}"));
            }
        }
    }
}

/// Parses the value of a Ren'Py `image NAME = Composite(...)` assignment into
/// the Fabellum composite expression. Every layer keeps an explicit position;
/// a Ren'Py layer without one defaults to the canvas origin. `im.Scale` maps
/// to Fabellum's bare `Scale` (Fabellum has no module syntax); `Transform`
/// keeps only `alpha`. Anything else — other `im.*` calls, expressions,
/// variables — is rejected with a message fragment naming the construct.
fn composite_expression(value: &str) -> Result<String, String> {
    let inner =
        call_body(value, "Composite").ok_or_else(|| "expression is malformed".to_string())?;
    let args = split_args(inner);
    let Some(canvas) = args.first() else {
        return Err("needs a canvas size".to_string());
    };
    let (width, height) = canvas_size(canvas)?;
    let mut layers: Vec<String> = Vec::new();
    let mut position: Option<String> = None;
    for &arg in &args[1..] {
        if arg.starts_with('(') {
            position = Some(position_tuple(arg)?);
            continue;
        }
        let layer = layer_image(arg)?;
        let at = position.take().unwrap_or_else(|| "(0, 0)".to_string());
        layers.push(format!("{at}, {layer}"));
    }
    if position.is_some() {
        return Err("a position is not followed by a layer".to_string());
    }
    if layers.is_empty() {
        return Err("needs at least one layer".to_string());
    }
    Ok(format!(
        "Composite(({width}, {height}), {})",
        layers.join(", ")
    ))
}

/// One layer image: a path, `Transform(path, alpha=…)`, `Scale(path, w, h)`,
/// or a nested `Composite(...)`.
fn layer_image(arg: &str) -> Result<String, String> {
    if arg.starts_with("Composite") {
        return composite_expression(arg);
    }
    if let Some(body) = call_body(arg, "Transform") {
        return faded_layer(body);
    }
    if let Some(body) = call_body(arg, "im.Scale") {
        return scaled_layer(body);
    }
    if arg.starts_with('"') || arg.starts_with('\'') {
        return string_literal(arg);
    }
    let name = arg.split(['(', ' ', ',']).next().unwrap_or(arg);
    Err(format!("layer `{name}` is not supported"))
}

/// `Transform("path", alpha=value)` — only `alpha` is supported.
fn faded_layer(body: &str) -> Result<String, String> {
    let args = split_args(body);
    let Some(first) = args.first() else {
        return Err("Transform needs a layer path".to_string());
    };
    let path = string_literal(first)?;
    let mut alpha: Option<String> = None;
    for &arg in &args[1..] {
        let Some((key, value)) = arg.split_once('=') else {
            return Err("a Transform property must be `alpha=value`".to_string());
        };
        if key.trim() != "alpha" {
            return Err(format!(
                "Transform property `{}` is not supported",
                key.trim()
            ));
        }
        alpha = Some(float(value.trim())?);
    }
    let Some(alpha) = alpha else {
        return Err("Transform needs `alpha`".to_string());
    };
    Ok(format!("Transform({path}, alpha={alpha})"))
}

/// `im.Scale("path", width, height)` → Fabellum `Scale("path", width, height)`.
fn scaled_layer(body: &str) -> Result<String, String> {
    let args = split_args(body);
    if args.len() != 3 {
        return Err("Scale needs a path and two sizes".to_string());
    }
    let path = string_literal(args[0])?;
    let width = positive_dimension(args[1], "Scale dimensions")?;
    let height = positive_dimension(args[2], "Scale dimensions")?;
    Ok(format!("Scale({path}, {width}, {height})"))
}

/// The balanced argument text of a whole-value call `name(...)`: `None` when
/// the call does not open at the start or does not span the entire text.
fn call_body<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(name)?.trim_start();
    let rest = rest.strip_prefix('(')?;
    let bytes = rest.as_bytes();
    let mut depth = 1usize;
    let mut quote: Option<u8> = None;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        match quote {
            Some(_) if byte == b'\\' => index += 1,
            Some(q) if byte == q => quote = None,
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'(' => depth += 1,
            None if byte == b')' => {
                depth -= 1;
                if depth == 0 {
                    let inner = &rest[..index];
                    return rest[index + 1..].trim().is_empty().then_some(inner);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

/// Splits argument text on top-level commas, ignoring commas inside strings
/// and nested calls; empty arguments (trailing comma) are dropped.
fn split_args(inner: &str) -> Vec<&str> {
    let bytes = inner.as_bytes();
    let mut args = Vec::new();
    let mut start = 0;
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        match quote {
            Some(_) if byte == b'\\' => index += 1,
            Some(q) if byte == q => quote = None,
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'(' || byte == b'[' => depth += 1,
            None if byte == b')' || byte == b']' => depth = depth.saturating_sub(1),
            None if byte == b',' && depth == 0 => {
                args.push(inner[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
        index += 1;
    }
    args.push(inner[start..].trim());
    args.retain(|arg| !arg.is_empty());
    args
}

/// The canvas size `(width, height)`: two positive integers up to u32.
fn canvas_size(text: &str) -> Result<(String, String), String> {
    let (width, height) = tuple_parts(text)?;
    Ok((
        positive_dimension(width, "canvas dimensions")?,
        positive_dimension(height, "canvas dimensions")?,
    ))
}

/// A layer position `(x, y)`: two integers within the signed 32-bit range.
fn position_tuple(text: &str) -> Result<String, String> {
    let (x, y) = tuple_parts(text)?;
    Ok(format!(
        "({}, {})",
        position_component(x)?,
        position_component(y)?
    ))
}

/// Splits `(a, b)` into its two trimmed parts.
fn tuple_parts(text: &str) -> Result<(&str, &str), String> {
    let Some(inner) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) else {
        return Err("expected a `(x, y)` tuple".to_string());
    };
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if parts.len() != 2 {
        return Err("expected a `(x, y)` tuple".to_string());
    }
    Ok((parts[0], parts[1]))
}

fn position_component(text: &str) -> Result<String, String> {
    let value: i64 = text
        .parse()
        .map_err(|_| "a position must be two integers".to_string())?;
    if !(i64::from(i32::MIN)..=i64::from(i32::MAX)).contains(&value) {
        return Err("a position must be two integers".to_string());
    }
    Ok(value.to_string())
}

fn positive_dimension(text: &str, subject: &str) -> Result<String, String> {
    let value: i64 = text
        .parse()
        .map_err(|_| format!("{subject} must be positive integers"))?;
    // Dimensions share the position bound so every pixel value fits a
    // signed 32-bit integer downstream (spec §4.3a).
    if !(1..=i64::from(i32::MAX)).contains(&value) {
        return Err(format!("{subject} must be positive integers"));
    }
    Ok(value.to_string())
}

fn float(text: &str) -> Result<String, String> {
    let value: f64 = text
        .parse()
        .map_err(|_| "`alpha` must be a number".to_string())?;
    if !value.is_finite() {
        return Err("`alpha` must be a number".to_string());
    }
    Ok(value.to_string())
}

/// A whole string literal, normalized to a Fabellum double-quoted string.
fn string_literal(text: &str) -> Result<String, String> {
    if !text.starts_with(['"', '\'']) {
        return Err("a layer must be a path string or a call".to_string());
    }
    let (span, _, end) =
        find_string_span(text).ok_or_else(|| "a layer string is not closed".to_string())?;
    if end != text.len() {
        return Err("trailing content after a layer path".to_string());
    }
    Ok(normalize_string(span))
}

#[cfg(test)]
mod tests {
    use super::composite_expression;

    #[test]
    fn a_position_defaults_to_the_canvas_origin() {
        assert_eq!(
            composite_expression("Composite((10, 20), \"a.png\")").unwrap(),
            "Composite((10, 20), (0, 0), \"a.png\")"
        );
    }

    #[test]
    fn a_call_must_span_the_whole_value() {
        assert!(composite_expression("Composite((1, 2), \"a.png\") junk").is_err());
        assert!(composite_expression("Composite((1, 2), \"a.png\"").is_err());
        assert!(composite_expression("Composite((1, 2)").is_err());
    }

    #[test]
    fn strings_hide_commas_and_parens() {
        assert_eq!(
            composite_expression("Composite((1, 2), \"a,(b.png\")").unwrap(),
            "Composite((1, 2), (0, 0), \"a,(b.png\")"
        );
    }

    #[test]
    fn canvas_and_position_bounds_are_enforced() {
        assert!(composite_expression("Composite((0, 2), \"a.png\")").is_err());
        assert!(composite_expression("Composite((1, -2), \"a.png\")").is_err());
        assert!(composite_expression("Composite((999999999999999999999, 2), \"a.png\")").is_err());
        assert!(composite_expression("Composite((1, 2), (2147483648, 0), \"a.png\")").is_err());
        assert!(composite_expression("Composite((1, 2), (-30, -50), \"a.png\")").is_ok());
    }
}
