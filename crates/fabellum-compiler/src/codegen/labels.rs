// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Label collection: every label — top-level and nested — in document order.

use crate::ast::{Param, Program, Statement};

/// One collected label: its name, parameters, and body (spec §4.1).
pub(super) struct LabelRef<'a> {
    pub name: &'a str,
    pub params: &'a [Param],
    pub body: &'a [Statement],
}

/// Every label in the program, depth-first: a label, then the labels nested
/// in its body, then the next one.
///
/// Ren'Py registers labels globally regardless of nesting, and fbl variables
/// are flat (spec §4.9), so a nested label compiles to a top-level function
/// and dispatch arm like any other (spec §4.1). Menu labels are not
/// collected: they are the `menu` loop's own re-display target, not dispatch
/// entries.
pub(super) fn collect(program: &Program) -> Vec<LabelRef<'_>> {
    let mut labels = Vec::new();
    push_all(program, &mut labels);
    labels
}

fn push_all<'a>(stmts: &'a [Statement], labels: &mut Vec<LabelRef<'a>>) {
    for stmt in stmts {
        match stmt {
            Statement::Label { name, params, body } => {
                labels.push(LabelRef { name, params, body });
                push_all(body, labels);
            }
            Statement::Menu { choices, .. } => {
                for choice in choices {
                    push_all(&choice.body, labels);
                }
            }
            Statement::If {
                branches,
                else_body,
            } => {
                for branch in branches {
                    push_all(&branch.body, labels);
                }
                if let Some(body) = else_body {
                    push_all(body, labels);
                }
            }
            Statement::While { body, .. } => push_all(body, labels),
            _ => {}
        }
    }
}
