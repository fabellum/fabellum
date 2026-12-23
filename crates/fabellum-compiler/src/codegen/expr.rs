// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Expression and literal emission: AST values → Rust source text.

use super::{CodegenError, error, rust_ident};
use crate::ast::{BinOp, Expr, UnaryOp};

/// Renders any expression as Rust source text.
///
/// # Errors
///
/// Returns a [`CodegenError`] for expressions v0.1 cannot emit (e.g. `null`).
pub(super) fn rust_expr(expr: &Expr) -> Result<String, CodegenError> {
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
            Ok(format!("({symbol}{})", rust_expr(expr)?))
        }
        Expr::Binary { op, left, right } => {
            let symbol = bin_op_symbol(*op);
            Ok(format!(
                "({} {symbol} {})",
                rust_expr(left)?,
                rust_expr(right)?
            ))
        }
        Expr::Call { name, args } => {
            let mut call = format!("{name}(");
            for (index, arg) in args.iter().enumerate() {
                if index > 0 {
                    call.push_str(", ");
                }
                call.push_str(&rust_expr(arg)?);
            }
            call.push(')');
            Ok(call)
        }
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
pub(super) fn rust_standalone(expr: &Expr) -> Result<String, CodegenError> {
    let rendered = rust_expr(expr)?;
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

fn rust_float(value: f64) -> String {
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
