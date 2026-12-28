// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Usage analysis: which generated parameters (`game`, `story`) a label body
//! actually references, so unused ones can be underscored.

use crate::ast::{Expr, Statement};

/// Which generated parameters (`game`, `story`) a body actually references.
pub(super) struct Usage {
    pub(super) game: bool,
    pub(super) story: bool,
}

pub(super) fn block_usage(stmts: &[Statement], has_vars: bool) -> Usage {
    let mut usage = Usage {
        game: false,
        story: false,
    };
    for stmt in stmts {
        let used = statement_usage(stmt, has_vars);
        usage.game |= used.game;
        usage.story |= used.story;
    }
    usage
}

/// Whether a label body saves directly. A `save` checkpoints the label it
/// sits in, but a save inside a nested label checkpoints the nested label
/// (spec §4.1), so the walk stops at nested labels — menu choices and
/// branches belong to the label itself.
pub(super) fn body_saves(stmts: &[Statement]) -> bool {
    stmts.iter().any(statement_saves)
}

fn statement_saves(stmt: &Statement) -> bool {
    match stmt {
        Statement::Save { .. } => true,
        Statement::If {
            branches,
            else_body,
        } => {
            branches.iter().any(|branch| body_saves(&branch.body))
                || else_body.as_deref().is_some_and(body_saves)
        }
        Statement::While { body, .. } => body_saves(body),
        Statement::Menu { choices, .. } => choices.iter().any(|choice| body_saves(&choice.body)),
        _ => false,
    }
}

fn statement_usage(stmt: &Statement, has_vars: bool) -> Usage {
    match stmt {
        Statement::Scene { .. }
        | Statement::Show { .. }
        | Statement::Hide { .. }
        | Statement::Music { .. }
        | Statement::Ambient { .. }
        | Statement::Sound { .. }
        | Statement::Voice { .. }
        | Statement::Style { .. }
        | Statement::Language { .. }
        | Statement::Jump { .. }
        | Statement::PreloadScene { .. }
        | Statement::PreloadCharacter { .. }
        | Statement::MainMenu { .. }
        // The gallery wait offers no load path, so no overlay check follows.
        | Statement::Gallery => Usage {
            game: true,
            story: false,
        },
        // Input points and explicit checkpoints pass the story to the
        // runtime when it has variables to capture or restore.
        Statement::Narrator { .. }
        | Statement::Say { .. }
        | Statement::Pause { .. }
        | Statement::Overlay
        | Statement::Save { .. }
        | Statement::Load { .. } => Usage {
            game: true,
            story: has_vars,
        },
        // Call passes both arguments through to the other label.
        Statement::Call { .. } => Usage {
            game: true,
            story: true,
        },
        // A nested label's inline loop (spec §4.1) uses what its body uses,
        // plus the story when the loop top resets its parameters.
        Statement::Label { params, body, .. } => {
            let mut usage = block_usage(body, has_vars);
            usage.story |= !params.is_empty();
            usage
        }
        Statement::Menu { choices, .. } => {
            let mut usage = Usage {
                game: true,
                story: has_vars,
            };
            for choice in choices {
                let nested = block_usage(&choice.body, has_vars);
                usage.game |= nested.game;
                usage.story |= nested.story;
            }
            usage
        }
        Statement::If {
            branches,
            else_body,
        } => {
            let mut usage = Usage {
                game: false,
                story: false,
            };
            for branch in branches {
                usage.story |= expr_uses_story(&branch.condition);
                let nested = block_usage(&branch.body, has_vars);
                usage.game |= nested.game;
                usage.story |= nested.story;
            }
            if let Some(body) = else_body {
                let nested = block_usage(body, has_vars);
                usage.game |= nested.game;
                usage.story |= nested.story;
            }
            usage
        }
        // Let/Assign always write `story.<name>`.
        Statement::Let { .. } | Statement::Assign { .. } => Usage {
            game: false,
            story: true,
        },
        Statement::Expr { expr } => Usage {
            game: false,
            story: expr_uses_story(expr),
        },
        Statement::Return
        | Statement::Image { .. }
        | Statement::Transform { .. }
        | Statement::Table { .. }
        | Statement::Break
        | Statement::Continue
        | Statement::Pass => Usage {
            game: false,
            story: false,
        },
        Statement::While { condition, body } => {
            let mut usage = Usage {
                game: false,
                story: expr_uses_story(condition),
            };
            for stmt in body {
                let inner = statement_usage(stmt, has_vars);
                usage.game |= inner.game;
                usage.story |= inner.story;
            }
            usage
        }
    }
}

fn expr_uses_story(expr: &Expr) -> bool {
    match expr {
        Expr::Var(_) => true,
        Expr::Unary { expr, .. } => expr_uses_story(expr),
        Expr::Binary { left, right, .. } => expr_uses_story(left) || expr_uses_story(right),
        Expr::Call { args, .. } => args.iter().any(expr_uses_story),
        Expr::Int(_) | Expr::Float(_) | Expr::Str(_) | Expr::Bool(_) | Expr::Null => false,
    }
}
