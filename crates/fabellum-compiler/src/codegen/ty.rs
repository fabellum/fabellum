// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Variable type inference: `.fbl` variables → Rust field types (spec §4.9, §5).

use super::{CodegenError, error};
use crate::ast::{BinOp, Expr, Program, Statement, Type, UnaryOp};

/// The Rust type a `.fbl` variable maps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RustType {
    Int,
    Float,
    Bool,
    Str,
}

impl RustType {
    pub(super) fn name(self) -> &'static str {
        match self {
            RustType::Int => "i64",
            RustType::Float => "f64",
            RustType::Bool => "bool",
            RustType::Str => "String",
        }
    }
}

/// Infers the type of every `let` in declaration order, including top-level
/// `let` statements (game-wide initialization) and those nested in labels.
///
/// # Errors
///
/// Returns a [`CodegenError`] when a variable's type cannot be inferred.
pub(super) fn infer_variables(program: &Program) -> Result<Vec<(String, RustType)>, CodegenError> {
    let mut vars: Vec<(String, RustType)> = Vec::new();
    infer_block(program, &mut vars)?;
    Ok(vars)
}

fn infer_block(
    stmts: &[Statement],
    vars: &mut Vec<(String, RustType)>,
) -> Result<(), CodegenError> {
    for stmt in stmts {
        match stmt {
            Statement::Let { name, ty, value } => {
                let inferred = match ty {
                    Some(t) => rust_type(*t),
                    None => infer_expr(value, vars).ok_or_else(|| {
                        error(format!("cannot infer the type of variable `{name}`"))
                    })?,
                };
                vars.push((name.clone(), inferred));
            }
            Statement::Label { body, .. } => infer_block(body, vars)?,
            Statement::Menu { choices, .. } => {
                for choice in choices {
                    infer_block(&choice.body, vars)?;
                }
            }
            Statement::If {
                branches,
                else_body,
            } => {
                for branch in branches {
                    infer_block(&branch.body, vars)?;
                }
                if let Some(body) = else_body {
                    infer_block(body, vars)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn rust_type(ty: Type) -> RustType {
    match ty {
        Type::Int => RustType::Int,
        Type::Float => RustType::Float,
        Type::Bool => RustType::Bool,
        Type::Str => RustType::Str,
    }
}

/// The inferred type of the declared variable `name`, when present.
pub(super) fn var_type(vars: &[(String, RustType)], name: &str) -> Option<RustType> {
    vars.iter()
        .find(|(known, _)| known == name)
        .map(|(_, ty)| *ty)
}

/// Infers the type of `expr` against the known variables, when determinable.
pub(super) fn infer_expr(expr: &Expr, vars: &[(String, RustType)]) -> Option<RustType> {
    match expr {
        Expr::Int(_) => Some(RustType::Int),
        Expr::Float(_) => Some(RustType::Float),
        Expr::Bool(_) => Some(RustType::Bool),
        Expr::Str(_) => Some(RustType::Str),
        Expr::Var(name) => vars
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, ty)| *ty),
        Expr::Unary { op, expr } => match op {
            UnaryOp::Not => Some(RustType::Bool),
            UnaryOp::Neg => infer_expr(expr, vars),
        },
        Expr::Binary { op, left, right } => match op {
            BinOp::And
            | BinOp::Or
            | BinOp::Eq
            | BinOp::NotEq
            | BinOp::Lt
            | BinOp::Le
            | BinOp::Gt
            | BinOp::Ge => Some(RustType::Bool),
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
                let left = infer_expr(left, vars)?;
                let right = infer_expr(right, vars)?;
                match (left, right) {
                    (RustType::Int, RustType::Int) => Some(RustType::Int),
                    (RustType::Str, RustType::Str) => Some(RustType::Str),
                    (RustType::Float, _) | (_, RustType::Float) => Some(RustType::Float),
                    _ => None,
                }
            }
        },
        Expr::Call { .. } | Expr::Null => None,
    }
}
