// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Expression and literal emission: AST values → Rust source text.

use super::{CodegenError, error, rust_ident, ty};
use crate::ast::{BinOp, Expr, UnaryOp};

/// Renders any expression as Rust source text.
///
/// # Errors
///
/// Returns a [`CodegenError`] for expressions v0.1 cannot emit (e.g. `null`).
pub(super) fn rust_expr(
    expr: &Expr,
    vars: &[(String, ty::RustType)],
) -> Result<String, CodegenError> {
    match expr {
        Expr::Int(value) => Ok(format!("{value}")),
        Expr::Float(value) => Ok(rust_float(*value)),
        Expr::Bool(value) => Ok(format!("{value}")),
        Expr::Str(text) => Ok(rust_string(text)),
        Expr::Var(name) => Ok(format!("story.{}", rust_ident(name))),
        Expr::Null => Err(error("null is not supported in expressions")),
        Expr::Unary { op, expr } => {
            let symbol = match op {
                UnaryOp::Not => "!",
                UnaryOp::Neg => "-",
            };
            Ok(format!("({symbol}{})", rust_expr(expr, vars)?))
        }
        Expr::Binary { op, left, right } => {
            let symbol = bin_op_symbol(*op);
            let (left, right) = coerce_operands(*op, left, right, vars)?;
            Ok(format!("({left} {symbol} {right})"))
        }
        Expr::Call { name, args } => {
            let mut call = format!("{name}(");
            for (index, arg) in args.iter().enumerate() {
                if index > 0 {
                    call.push_str(", ");
                }
                call.push_str(&rust_expr(arg, vars)?);
            }
            call.push(')');
            Ok(call)
        }
    }
}

/// Renders the operands of a binary operator, promoting an `int` operand to
/// `f64` when the other is a `float` (spec §5): Rust has no mixed numeric
/// arithmetic, so `5 + 2.5` emits `5.0 + 2.5` and `score + 1` (score: f64)
/// emits `score + 1.0`. Logical operators and same-typed numeric operands
/// pass through unchanged.
fn coerce_operands(
    op: BinOp,
    left: &Expr,
    right: &Expr,
    vars: &[(String, ty::RustType)],
) -> Result<(String, String), CodegenError> {
    if matches!(op, BinOp::And | BinOp::Or) {
        return Ok((rust_expr(left, vars)?, rust_expr(right, vars)?));
    }
    let (left_ty, right_ty) = (ty::infer_expr(left, vars), ty::infer_expr(right, vars));
    let mixed = matches!(
        (left_ty, right_ty),
        (Some(ty::RustType::Int), Some(ty::RustType::Float))
            | (Some(ty::RustType::Float), Some(ty::RustType::Int))
    );
    if !mixed {
        return Ok((rust_expr(left, vars)?, rust_expr(right, vars)?));
    }
    if left_ty == Some(ty::RustType::Int) {
        Ok((promote_int(left, vars)?, rust_expr(right, vars)?))
    } else {
        Ok((rust_expr(left, vars)?, promote_int(right, vars)?))
    }
}

/// Promotes an `int`-typed operand to `f64`: an int literal becomes a float
/// literal (`5` → `5.0`); any other expression is cast (`x as f64` —
/// [`rust_expr`]'s precedence parens make the cast bind to the whole
/// expression).
fn promote_int(expr: &Expr, vars: &[(String, ty::RustType)]) -> Result<String, CodegenError> {
    match expr {
        Expr::Int(value) => Ok(format!("{value}.0")),
        _ => Ok(format!("{} as f64", rust_expr(expr, vars)?)),
    }
}

/// Renders the right-hand side of a write to variable `name` — a `let`
/// initializer, an assignment, or a top-level initialization — coerced to the
/// variable's declared type (spec §5): an `int` written into an `f64` field
/// becomes a float literal or an `as f64` cast; a `&str` literal written into
/// a `String` field gets `.to_string()` (Rust has no implicit `&str` →
/// `String` conversion, E0308); a read of another `String` field gets
/// `.clone()` — the field sits behind `&mut Story` and cannot be moved out
/// (E0507).
///
/// # Errors
///
/// Propagates [`rust_expr`] errors (e.g. `null`).
pub(super) fn rust_write(
    vars: &[(String, ty::RustType)],
    name: &str,
    value: &Expr,
) -> Result<String, CodegenError> {
    let rendered = rust_standalone(value, vars)?;
    if ty::var_type(vars, name) == Some(ty::RustType::Str) {
        if matches!(value, Expr::Str(_)) {
            return Ok(format!("{rendered}.to_string()"));
        }
        if matches!(value, Expr::Var(_)) && ty::infer_expr(value, vars) == Some(ty::RustType::Str) {
            return Ok(format!("{rendered}.clone()"));
        }
    }
    if ty::var_type(vars, name) != Some(ty::RustType::Float) {
        return Ok(rendered);
    }
    match ty::infer_expr(value, vars) {
        Some(ty::RustType::Float) => Ok(rendered),
        _ => promote_int(value, vars),
    }
}

/// Renders an expression in a standalone statement position (`if` condition,
/// assignment right-hand side, expression statement).
///
/// [`rust_expr`] parenthesizes unary and binary operators for precedence; at
/// the top level that pair is redundant and rustc's `unused_parens` lint
/// flags it in every generated game, so strip the outermost matched pair.
/// Inner precedence parens stay — the lint only fires on the redundant
/// outermost layer. Stripping is safe because only unary and binary
/// renderings start with `(`, and their wrapping pair always matches.
pub(super) fn rust_standalone(
    expr: &Expr,
    vars: &[(String, ty::RustType)],
) -> Result<String, CodegenError> {
    let rendered = rust_expr(expr, vars)?;
    if let Some(inner) = rendered
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return Ok(inner.to_string());
    }
    Ok(rendered)
}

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

pub(super) fn rust_float(value: f64) -> String {
    let rendered = format!("{value}");
    if rendered.contains('.') || rendered.contains('e') {
        rendered
    } else {
        format!("{rendered}.0")
    }
}

fn bin_op_symbol(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Mod => "%",
        BinOp::Eq => "==",
        BinOp::NotEq => "!=",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::And => "&&",
        BinOp::Or => "||",
    }
}
