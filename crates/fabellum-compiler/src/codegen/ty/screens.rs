// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Screen parameters persist over menu waits in private, per-screen fields.
use super::{CodegenError, RustType, declare, infer_params};
use crate::ast::{Expr, Param, Program, Statement};
use std::collections::HashMap;

/// Colons cannot occur in a story identifier.
pub(in crate::codegen) fn scoped_params(name: &str, params: &[Param]) -> Vec<Param> {
    params
        .iter()
        .map(|p| Param {
            name: format!("screen:{name}:{}", p.name),
            default: p.default.clone(),
        })
        .collect()
}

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
            infer_params(name, "screen", &scoped_params(name, params), &calls, vars)?;
        }
    }
    declare(vars, "_return", RustType::Result)?;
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
