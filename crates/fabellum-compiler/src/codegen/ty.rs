// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Variable type inference: `.fbl` variables → Rust field types (spec §4.9, §5).

use super::{CodegenError, error};
use crate::ast::{BinOp, Expr, Param, Program, Statement, Type, UnaryOp};
use std::collections::HashMap;

mod screens;
pub(super) use screens::scoped_params;

/// The Rust type a `.fbl` variable maps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RustType {
    Int,
    Float,
    Bool,
    Str,
    Null,
    Result,
}

impl RustType {
    pub(super) fn name(self) -> &'static str {
        match self {
            RustType::Null => "()",
            RustType::Result => "fabellum_runtime::machine::ScreenResult",
            RustType::Int => "i64",
            RustType::Float => "f64",
            RustType::Bool => "bool",
            RustType::Str => "String",
        }
    }

    /// The zero-value placeholder passed for a default-less parameter at a
    /// dispatch arm, which has no arguments to pass (spec §4.1 divergence).
    pub(super) fn zero(self) -> &'static str {
        match self {
            RustType::Null => "()",
            RustType::Result => "fabellum_runtime::machine::ScreenResult::Null",
            RustType::Int => "0",
            RustType::Float => "0.0",
            RustType::Bool => "false",
            RustType::Str => "\"\".to_string()",
        }
    }

    /// The `.fbl` type name used in diagnostics (spec §5 vocabulary:
    /// int, float, bool, string, null).
    pub(super) fn fbl_name(self) -> &'static str {
        match self {
            RustType::Null => "null",
            RustType::Result => "screen result",
            RustType::Int => "int",
            RustType::Float => "float",
            RustType::Bool => "bool",
            RustType::Str => "string",
        }
    }
}

/// Infers the type of every `let` and label parameter in declaration order,
/// including top-level `let` statements (game-wide initialization) and those
/// nested in labels.
///
/// # Errors
///
/// Returns a [`CodegenError`] when a variable's type cannot be inferred, or
/// when a name is declared twice with different types.
pub(super) fn infer_variables(program: &Program) -> Result<Vec<(String, RustType)>, CodegenError> {
    // A default-less parameter takes its type from a call site, which may sit
    // anywhere in the program, so every call's arguments are collected first.
    let calls = collect_calls(program);
    let mut vars: Vec<(String, RustType)> = Vec::new();
    infer_block(program, &mut vars, &calls)?;
    screens::infer_screens(program, &mut vars)?;
    Ok(vars)
}

/// Every `call`'s argument list, keyed by target label, in document order.
fn collect_calls<'a>(program: &'a Program) -> HashMap<String, Vec<&'a [Expr]>> {
    let mut calls: HashMap<String, Vec<&'a [Expr]>> = HashMap::new();
    collect_calls_block(program, &mut calls);
    calls
}

fn collect_calls_block<'a>(stmts: &'a [Statement], calls: &mut HashMap<String, Vec<&'a [Expr]>>) {
    for stmt in stmts {
        match stmt {
            Statement::Call { label, args } => {
                calls.entry(label.clone()).or_default().push(args);
            }
            Statement::Label { body, .. } | Statement::While { body, .. } => {
                collect_calls_block(body, calls);
            }
            Statement::Menu { choices, .. } => {
                for choice in choices {
                    collect_calls_block(&choice.body, calls);
                }
            }
            Statement::If {
                branches,
                else_body,
            } => {
                for branch in branches {
                    collect_calls_block(&branch.body, calls);
                }
                if let Some(body) = else_body {
                    collect_calls_block(body, calls);
                }
            }
            _ => {}
        }
    }
}

/// Infers one label's or screen's parameters at the point the label is
/// reached: a default gives the type, and a default-less parameter takes the
/// type of the first call site that passes it (spec §4.1, §4.16).
fn infer_params(
    label: &str,
    kind: &str,
    params: &[Param],
    calls: &HashMap<String, Vec<&[Expr]>>,
    vars: &mut Vec<(String, RustType)>,
) -> Result<(), CodegenError> {
    for (index, param) in params.iter().enumerate() {
        let inferred = match &param.default {
            Some(default) => infer_expr(default, vars),
            None => calls
                .get(label)
                .into_iter()
                .flatten()
                .filter_map(|args| args.get(index))
                .find_map(|arg| infer_expr(arg, vars)),
        };
        let Some(inferred) = inferred else {
            return Err(error(format!(
                "cannot infer the type of parameter `{}` in {kind} `{label}`",
                param.name
            )));
        };
        declare(vars, &param.name, inferred)?;
    }
    Ok(())
}

/// Adds `name: ty` to the variable list. A name already present with the same
/// type is shared — a label parameter and a `let` may use one name, and two
/// labels may declare one parameter name (Ren'Py parity, spec §4.1); a
/// different type is an error.
fn declare(
    vars: &mut Vec<(String, RustType)>,
    name: &str,
    ty: RustType,
) -> Result<(), CodegenError> {
    match var_type(vars, name) {
        Some(existing) if existing == ty => Ok(()),
        Some(_) => Err(error(format!(
            "`{name}` is declared with two different types"
        ))),
        None => {
            vars.push((name.to_string(), ty));
            Ok(())
        }
    }
}

fn infer_block(
    stmts: &[Statement],
    vars: &mut Vec<(String, RustType)>,
    calls: &HashMap<String, Vec<&[Expr]>>,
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
                declare(vars, name, inferred)?;
            }
            Statement::Label { name, params, body } => {
                infer_params(name, "label", params, calls, vars)?;
                infer_block(body, vars, calls)?;
            }
            Statement::While { body, .. } => infer_block(body, vars, calls)?,
            Statement::Menu { choices, .. } => {
                for choice in choices {
                    infer_block(&choice.body, vars, calls)?;
                }
            }
            Statement::If {
                branches,
                else_body,
            } => {
                for branch in branches {
                    infer_block(&branch.body, vars, calls)?;
                }
                if let Some(body) = else_body {
                    infer_block(body, vars, calls)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn rust_type(ty: Type) -> RustType {
    match ty {
        Type::Null => RustType::Null,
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
        Expr::Call { name, .. } if matches!(name.as_str(), "has_save" | "is_unlocked") => {
            Some(RustType::Bool)
        }
        Expr::Null => Some(RustType::Null),
        Expr::Call { .. } => None,
    }
}
