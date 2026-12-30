// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Screen type inference (spec §4.16): parameters of called screens follow
//! the label rules, and `_return` takes the merged type of every value a
//! called screen can `Return`.

use super::{CodegenError, RustType, declare, error, infer_expr, infer_params};
use crate::ast::{Expr, Program, ScreenAction, ScreenBranch, ScreenElement, Statement};
use std::collections::HashMap;

/// Registers the parameters of every called screen and the built-in
/// `_return` variable. Screens that are never called keep their parameters
/// out of the variable list, so a story `let` can still use the name.
pub(super) fn infer_screens(
    program: &Program,
    vars: &mut Vec<(String, RustType)>,
) -> Result<(), CodegenError> {
    let calls = collect_screen_calls(program);
    if calls.is_empty() {
        return Ok(());
    }
    for stmt in program {
        let Statement::Screen { name, params, .. } = stmt else {
            continue;
        };
        if calls.contains_key(name) {
            infer_params(name, "screen", params, &calls, vars)?;
        }
    }
    declare(vars, "_return", return_type(program, &calls, vars)?)?;
    Ok(())
}

/// Every `call screen`'s argument list, keyed by screen name, in document
/// order: a default-less parameter takes its type from the first call site,
/// exactly like a label (spec §4.16, §4.1a).
fn collect_screen_calls<'a>(program: &'a Program) -> HashMap<String, Vec<&'a [Expr]>> {
    let mut calls: HashMap<String, Vec<&'a [Expr]>> = HashMap::new();
    collect_screen_calls_block(program, &mut calls);
    calls
}

fn collect_screen_calls_block<'a>(
    stmts: &'a [Statement],
    calls: &mut HashMap<String, Vec<&'a [Expr]>>,
) {
    for stmt in stmts {
        match stmt {
            Statement::CallScreen { name, args } => {
                calls.entry(name.clone()).or_default().push(args);
            }
            Statement::Label { body, .. } | Statement::While { body, .. } => {
                collect_screen_calls_block(body, calls);
            }
            Statement::Menu { choices, .. } => {
                for choice in choices {
                    collect_screen_calls_block(&choice.body, calls);
                }
            }
            Statement::If {
                branches,
                else_body,
            } => {
                for branch in branches {
                    collect_screen_calls_block(&branch.body, calls);
                }
                if let Some(body) = else_body {
                    collect_screen_calls_block(body, calls);
                }
            }
            _ => {}
        }
    }
}

/// The type `_return` holds: the merge of every `Return` value across the
/// called screens. A bare `Return()` contributes `null`, which merges into
/// any type; two different non-null types are an error (spec §4.16).
fn return_type(
    program: &Program,
    calls: &HashMap<String, Vec<&[Expr]>>,
    vars: &[(String, RustType)],
) -> Result<RustType, CodegenError> {
    let mut merged = RustType::Null;
    for stmt in program {
        let Statement::Screen { name, body, .. } = stmt else {
            continue;
        };
        if !calls.contains_key(name) {
            continue;
        }
        let mut returns = Vec::new();
        collect_screen_returns(body, &mut returns);
        for value in returns {
            let given = match value {
                Some(expr) => infer_expr(expr, vars).ok_or_else(|| {
                    error(format!("cannot infer the type returned by screen `{name}`"))
                })?,
                None => RustType::Null,
            };
            merged = merge(merged, given, name)?;
        }
    }
    Ok(merged)
}

fn merge(merged: RustType, given: RustType, screen: &str) -> Result<RustType, CodegenError> {
    if merged == RustType::Null {
        return Ok(given);
    }
    if given == RustType::Null || merged == given {
        return Ok(merged);
    }
    if matches!(
        (merged, given),
        (RustType::Int, RustType::Float) | (RustType::Float, RustType::Int)
    ) {
        return Ok(RustType::Float);
    }
    Err(error(format!(
        "screen `{screen}` returns `{}` and `{}` values for `_return`",
        merged.fbl_name(),
        given.fbl_name()
    )))
}

fn collect_screen_returns<'a>(elements: &'a [ScreenElement], out: &mut Vec<Option<&'a Expr>>) {
    for element in elements {
        match element {
            ScreenElement::TextButton { action, .. } => {
                if let ScreenAction::Return(value) = action {
                    out.push(value.as_ref());
                }
            }
            ScreenElement::VStack { children }
            | ScreenElement::HBox { children }
            | ScreenElement::Frame { children } => collect_screen_returns(children, out),
            ScreenElement::If {
                branches,
                else_body,
            } => {
                for branch in branches {
                    let body = match branch {
                        ScreenBranch::If { body, .. } | ScreenBranch::Elif { body, .. } => body,
                    };
                    collect_screen_returns(body, out);
                }
                if let Some(body) = else_body {
                    collect_screen_returns(body, out);
                }
            }
            ScreenElement::Text { .. } | ScreenElement::Add { .. } => {}
        }
    }
}
