// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Statement emission: one `.fbl` statement → Rust lines.

use super::expr::{rust_expr, rust_string};
use super::{CodegenError, error, line};
use crate::ast::{AssignOp, Statement};

pub(super) fn generate_label(
    out: &mut String,
    name: &str,
    body: &[Statement],
) -> Result<(), CodegenError> {
    line(
        out,
        &format!("fn {name}(game: &mut Game, story: &mut Story) {{"),
    );
    for stmt in body {
        generate_statement(out, stmt)?;
    }
    line(out, "}");
    Ok(())
}

pub(super) fn generate_statement(out: &mut String, stmt: &Statement) -> Result<(), CodegenError> {
    match stmt {
        Statement::Scene { image, at, with } => {
            let mut call = String::from("    game.scene(");
            call.push_str(&rust_string(image));
            call.push(')');
            if let Some(variant) = at {
                call.push_str(".at(");
                call.push_str(&rust_string(variant));
                call.push(')');
            }
            if let Some(transition) = with {
                call.push_str(".with(");
                call.push_str(&rust_string(transition));
                call.push(')');
            }
            call.push(';');
            line(out, &call);
        }
        Statement::Show {
            character,
            expression,
        } => {
            let expr = match expression {
                Some(e) => format!("Some({})", rust_string(e)),
                None => "None".to_string(),
            };
            line(
                out,
                &format!("    game.show({}, {expr});", rust_string(character)),
            );
        }
        Statement::Hide { character } => {
            line(out, &format!("    game.hide({});", rust_string(character)));
        }
        Statement::Narrator { text } => {
            line(out, &format!("    game.narrator({});", rust_string(text)));
        }
        Statement::Say { speaker, text } => {
            line(
                out,
                &format!(
                    "    game.say({}, {});",
                    rust_string(speaker),
                    rust_string(text)
                ),
            );
        }
        Statement::Jump { label } => {
            line(out, &format!("    game.jump({});", rust_string(label)));
            line(out, "    return;");
        }
        Statement::Call { label } => {
            line(out, &format!("    {label}(game, story);"));
            line(out, "    if game.jump_pending() {");
            line(out, "        return;");
            line(out, "    }");
        }
        Statement::Return => {
            line(out, "    return;");
        }
        Statement::Let { name, value, .. } => {
            line(out, &format!("    story.{name} = {};", rust_expr(value)?));
        }
        Statement::Assign { name, op, value } => {
            let operator = assign_op_symbol(*op);
            line(
                out,
                &format!("    story.{name} {operator} {};", rust_expr(value)?),
            );
        }
        Statement::Expr { expr } => {
            line(out, &format!("    {};", rust_expr(expr)?));
        }
        _ => return Err(error("statement not supported yet")),
    }
    Ok(())
}

fn assign_op_symbol(op: AssignOp) -> &'static str {
    match op {
        AssignOp::Set => "=",
        AssignOp::Add => "+=",
        AssignOp::Sub => "-=",
        AssignOp::Mul => "*=",
        AssignOp::Div => "/=",
        AssignOp::Mod => "%=",
    }
}
