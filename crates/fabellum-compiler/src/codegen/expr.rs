// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Expression and literal emission: AST values → Rust source text.

use super::{CodegenError, error, rust_ident, ty};
use crate::ast::{BinOp, Expr, Param, UnaryOp};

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
        Expr::Unary { op, expr } => match op {
            UnaryOp::Not => Ok(negation(expr, vars)?),
            UnaryOp::Neg => Ok(format!("(-{})", rust_expr(expr, vars)?)),
        },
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
                if matches!(name.as_str(), "unlock" | "has_save" | "is_unlocked")
                    && !matches!(arg, Expr::Str(_))
                {
                    call.push('&');
                }
                call.push_str(&rust_expr(arg, vars)?);
            }
            call.push(')');
            Ok(call)
        }
    }
}

/// Renders `not expr` (spec §5, Ren'Py truthiness): a `bool` operand gets
/// Rust's `!`; a non-`bool` operand gets its falsy test — `!` does not apply
/// to Strings or numbers in Rust, and Ren'Py's `not` negates the truthiness
/// of any value. An expression of unknown type keeps `!` and lets rustc
/// judge.
fn negation(expr: &Expr, vars: &[(String, ty::RustType)]) -> Result<String, CodegenError> {
    match ty::infer_expr(expr, vars) {
        Some(ty::RustType::Str) => Ok(format!("{}.is_empty()", rust_expr(expr, vars)?)),
        Some(ty::RustType::Int) => Ok(format!("{} == 0", rust_expr(expr, vars)?)),
        Some(ty::RustType::Float) => Ok(format!("{} == 0.0", rust_expr(expr, vars)?)),
        _ => Ok(format!("(!{})", rust_expr(expr, vars)?)),
    }
}

/// Renders a boolean-position expression — an `if`/`while` condition or an
/// `and`/`or` operand (spec §5, Ren'Py truthiness): a `bool`-typed expression
/// passes through; a non-`bool` gets its truthiness test — emptiness for
/// Strings, `!= 0` for numbers. An expression of unknown type passes through
/// unchanged and lets rustc judge.
pub(super) fn rust_bool(
    expr: &Expr,
    vars: &[(String, ty::RustType)],
) -> Result<String, CodegenError> {
    match ty::infer_expr(expr, vars) {
        Some(ty::RustType::Str) => Ok(format!("!{}.is_empty()", rust_expr(expr, vars)?)),
        Some(ty::RustType::Int) => Ok(format!("{} != 0", rust_expr(expr, vars)?)),
        Some(ty::RustType::Float) => Ok(format!("{} != 0.0", rust_expr(expr, vars)?)),
        _ => rust_standalone(expr, vars),
    }
}

/// Renders the operands of a binary operator, promoting an `int` operand to
/// `f64` when the other is a `float` (spec §5): Rust has no mixed numeric
/// arithmetic, so `5 + 2.5` emits `5.0 + 2.5` and `score + 1` (score: f64)
/// emits `score + 1.0`. Logical operators coerce their operands through
/// [`rust_bool`] (Ren'Py truthiness); same-typed numeric operands pass
/// through unchanged.
fn coerce_operands(
    op: BinOp,
    left: &Expr,
    right: &Expr,
    vars: &[(String, ty::RustType)],
) -> Result<(String, String), CodegenError> {
    if matches!(op, BinOp::And | BinOp::Or) {
        return Ok((rust_bool(left, vars)?, rust_bool(right, vars)?));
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
/// (E0507). A value whose type can never land in the field is rejected by
/// [`check_write_type`] before any of that.
///
/// # Errors
///
/// Propagates [`rust_expr`] errors (e.g. `null`) and [`check_write_type`]
/// type mismatches.
pub(super) fn rust_write(
    vars: &[(String, ty::RustType)],
    name: &str,
    value: &Expr,
) -> Result<String, CodegenError> {
    check_write_type(vars, name, value)?;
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

/// Rejects a value whose type can never land in the declared field
/// (spec §5): int widens into float, and any other mismatch is E0308 in
/// generated Rust. Reporting it here names the variable and both types
/// before cargo runs (AUD-09). An unknown type on either side passes
/// through and lets rustc judge.
fn check_write_type(
    vars: &[(String, ty::RustType)],
    name: &str,
    value: &Expr,
) -> Result<(), CodegenError> {
    let (Some(declared), Some(found)) = (ty::var_type(vars, name), ty::infer_expr(value, vars))
    else {
        return Ok(());
    };
    if declared == found || (declared == ty::RustType::Float && found == ty::RustType::Int) {
        return Ok(());
    }
    Err(error(format!(
        "type mismatch: `{name}` is {}, assigned {}",
        declared.fbl_name(),
        found.fbl_name()
    )))
}

/// Renders the value passed for one label parameter: the call-site argument
/// when present, otherwise the parameter's default, and a zero placeholder
/// for a default-less parameter at an argument-less entry such as a dispatch
/// arm or a nested label's inline loop (spec §4.1 divergences).
pub(super) fn param_value(
    vars: &[(String, ty::RustType)],
    param: &Param,
    passed: Option<&Expr>,
) -> Result<String, CodegenError> {
    if let Some(value) = passed.or(param.default.as_ref()) {
        return rust_write(vars, &param.name, value);
    }
    let param_ty = ty::var_type(vars, &param.name)
        .ok_or_else(|| error(format!("parameter `{}` has no inferable type", param.name)))?;
    Ok(param_ty.zero().to_string())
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
