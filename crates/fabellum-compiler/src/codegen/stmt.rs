// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Statement emission: one `.fbl` statement → Rust lines.

use super::expr::{rust_expr, rust_string};
use super::{CodegenError, error, line, rust_ident};
use crate::ast::{AssignOp, Branch, Choice, Statement};

pub(super) fn generate_label(
    out: &mut String,
    name: &str,
    body: &[Statement],
) -> Result<(), CodegenError> {
    line(
        out,
        &format!(
            "fn {}(game: &mut Game, story: &mut Story) {{",
            rust_ident(name)
        ),
    );
    generate_block(out, body, 1)?;
    line(out, "}");
    Ok(())
}

fn generate_block(out: &mut String, stmts: &[Statement], depth: usize) -> Result<(), CodegenError> {
    for stmt in stmts {
        generate_statement(out, stmt, depth)?;
    }
    Ok(())
}

fn generate_statement(
    out: &mut String,
    stmt: &Statement,
    depth: usize,
) -> Result<(), CodegenError> {
    let pad = "    ".repeat(depth);
    match stmt {
        Statement::Scene { image, at, with } => {
            let mut call = String::from("game.scene(");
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
            line(out, &format!("{pad}{call}"));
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
                &format!("{pad}game.show({}, {expr});", rust_string(character)),
            );
        }
        Statement::Hide { character } => {
            line(out, &format!("{pad}game.hide({});", rust_string(character)));
        }
        Statement::Narrator { text } => {
            line(out, &format!("{pad}game.narrator({});", rust_string(text)));
        }
        Statement::Say { speaker, text } => {
            line(
                out,
                &format!(
                    "{pad}game.say({}, {});",
                    rust_string(speaker),
                    rust_string(text)
                ),
            );
        }
        Statement::Jump { label } => {
            line(out, &format!("{pad}game.jump({});", rust_string(label)));
            line(out, &format!("{pad}return;"));
        }
        Statement::Call { label } => {
            line(out, &format!("{pad}{}(game, story);", rust_ident(label)));
            line(out, &format!("{pad}if game.jump_pending() {{"));
            line(out, &format!("{pad}    return;"));
            line(out, &format!("{pad}}}"));
        }
        Statement::Return => {
            line(out, &format!("{pad}return;"));
        }
        Statement::Let { name, value, .. } => {
            line(
                out,
                &format!("{}story.{} = {};", pad, rust_ident(name), rust_expr(value)?),
            );
        }
        Statement::Assign { name, op, value } => {
            let operator = assign_op_symbol(*op);
            line(
                out,
                &format!(
                    "{pad}story.{} {operator} {};",
                    rust_ident(name),
                    rust_expr(value)?
                ),
            );
        }
        Statement::Expr { expr } => {
            line(out, &format!("{pad}{};", rust_expr(expr)?));
        }
        Statement::If {
            branches,
            else_body,
        } => {
            generate_if(out, branches, else_body.as_deref(), depth)?;
        }
        Statement::Menu { choices } => {
            generate_menu(out, choices, depth)?;
        }
        Statement::Label { .. } => {
            return Err(error("nested labels are not supported yet"));
        }
    }
    Ok(())
}

fn generate_if(
    out: &mut String,
    branches: &[Branch],
    else_body: Option<&[Statement]>,
    depth: usize,
) -> Result<(), CodegenError> {
    let pad = "    ".repeat(depth);
    for (index, branch) in branches.iter().enumerate() {
        let head = if index == 0 {
            format!("{pad}if")
        } else {
            format!("{pad}}} else if")
        };
        line(out, &format!("{head} {} {{", rust_expr(&branch.condition)?));
        generate_block(out, &branch.body, depth + 1)?;
    }
    if let Some(body) = else_body {
        line(out, &format!("{pad}}} else {{"));
        generate_block(out, body, depth + 1)?;
    }
    line(out, &format!("{pad}}}"));
    Ok(())
}

fn generate_menu(out: &mut String, choices: &[Choice], depth: usize) -> Result<(), CodegenError> {
    let pad = "    ".repeat(depth);
    let mut call = String::from("match game.menu(&[");
    for (index, choice) in choices.iter().enumerate() {
        if index > 0 {
            call.push_str(", ");
        }
        call.push_str(&rust_string(&choice.prompt));
    }
    call.push_str("]) {");
    line(out, &format!("{pad}{call}"));
    let last = choices.len().saturating_sub(1);
    for (index, choice) in choices.iter().enumerate() {
        let pattern = if index == last {
            "_".to_string()
        } else {
            index.to_string()
        };
        line(out, &format!("{pad}    {pattern} => {{"));
        generate_block(out, &choice.body, depth + 2)?;
        line(out, &format!("{pad}    }}"));
    }
    line(out, &format!("{pad}}}"));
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
