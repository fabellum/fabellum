// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Statement emission: one `.fbl` statement → Rust lines.

use super::expr::{rust_standalone, rust_string, rust_write};
use super::render;
use super::{CodegenError, error, line, rust_ident, save, ty};
use crate::ast::{AssignOp, Branch, Choice, Expr, Statement};

/// What every statement emission needs beyond the statement itself.
pub(super) struct Ctx<'a> {
    /// The label the statement sits in; saves checkpoint it.
    pub(super) label: &'a str,
    /// Every `let` variable in declaration order; saves capture them.
    pub(super) vars: &'a [(String, ty::RustType)],
    /// Every top-level `transform` name; `show ... at NAME` must match one.
    pub(super) transforms: &'a [&'a str],
}

pub(super) fn generate_label(
    out: &mut String,
    name: &str,
    body: &[Statement],
    vars: &[(String, ty::RustType)],
    transforms: &[&str],
) -> Result<(), CodegenError> {
    let usage = block_usage(body);
    let game = if usage.game { "game" } else { "_game" };
    let story = if usage.story { "story" } else { "_story" };
    line(
        out,
        &format!(
            "async fn {}<R: Renderer>({game}: &mut Game<R>, {story}: &mut Story) {{",
            rust_ident(name)
        ),
    );
    let ctx = Ctx {
        label: name,
        vars,
        transforms,
    };
    generate_block(out, body, 1, &ctx)?;
    line(out, "}");
    Ok(())
}

/// Which generated parameters (`game`, `story`) a body actually references.
struct Usage {
    game: bool,
    story: bool,
}

fn block_usage(stmts: &[Statement]) -> Usage {
    let mut usage = Usage {
        game: false,
        story: false,
    };
    for stmt in stmts {
        let used = statement_usage(stmt);
        usage.game |= used.game;
        usage.story |= used.story;
    }
    usage
}

fn statement_usage(stmt: &Statement) -> Usage {
    match stmt {
        Statement::Scene { .. }
        | Statement::Show { .. }
        | Statement::Hide { .. }
        | Statement::Narrator { .. }
        | Statement::Say { .. }
        | Statement::Music { .. }
        | Statement::Sound { .. }
        | Statement::Voice { .. }
        | Statement::Style { .. }
        | Statement::Language { .. }
        | Statement::Jump { .. } => Usage {
            game: true,
            story: false,
        },
        // Call runs another label; Load restores state and steers game.
        Statement::Call { .. } | Statement::Load { .. } => Usage {
            game: true,
            story: true,
        },
        Statement::Menu { choices } => {
            let mut usage = Usage {
                game: true,
                story: false,
            };
            for choice in choices {
                let nested = block_usage(&choice.body);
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
                let nested = block_usage(&branch.body);
                usage.game |= nested.game;
                usage.story |= nested.story;
            }
            if let Some(body) = else_body {
                let nested = block_usage(body);
                usage.game |= nested.game;
                usage.story |= nested.story;
            }
            usage
        }
        // Let/Assign always write `story.<name>`; Save captures those fields.
        Statement::Let { .. } | Statement::Assign { .. } | Statement::Save { .. } => Usage {
            game: false,
            story: true,
        },
        Statement::Expr { expr } => Usage {
            game: false,
            story: expr_uses_story(expr),
        },
        Statement::Return
        | Statement::Label { .. }
        | Statement::Image { .. }
        | Statement::Transform { .. }
        | Statement::Table { .. }
        | Statement::Break
        | Statement::Continue => Usage {
            game: false,
            story: false,
        },
        Statement::While { condition, body } => {
            let mut usage = Usage {
                game: false,
                story: expr_uses_story(condition),
            };
            for stmt in body {
                let inner = statement_usage(stmt);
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

fn generate_block(
    out: &mut String,
    stmts: &[Statement],
    depth: usize,
    ctx: &Ctx,
) -> Result<(), CodegenError> {
    for stmt in stmts {
        generate_statement(out, stmt, depth, ctx)?;
    }
    Ok(())
}

fn generate_statement(
    out: &mut String,
    stmt: &Statement,
    depth: usize,
    ctx: &Ctx,
) -> Result<(), CodegenError> {
    let pad = "    ".repeat(depth);
    match stmt {
        Statement::Show { transform, .. } => {
            if let Some(name) = transform
                && !ctx.transforms.contains(&name.as_str())
            {
                return Err(error(format!("unknown transform `{name}`")));
            }
            render::generate(out, stmt, &pad)?;
        }
        Statement::Scene { .. }
        | Statement::Hide { .. }
        | Statement::Narrator { .. }
        | Statement::Say { .. }
        | Statement::Music { .. }
        | Statement::Sound { .. }
        | Statement::Voice { .. }
        | Statement::Style { .. } => render::generate(out, stmt, &pad)?,
        Statement::Jump { label } => {
            line(out, &format!("{pad}game.jump({});", rust_string(label)));
            line(out, &format!("{pad}return;"));
        }
        Statement::Call { label } => {
            line(
                out,
                &format!("{pad}{}(game, story).await;", rust_ident(label)),
            );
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
                &format!(
                    "{}story.{} = {};",
                    pad,
                    rust_ident(name),
                    rust_write(ctx.vars, name, value)?
                ),
            );
        }
        Statement::Assign { name, op, value } => {
            let operator = assign_op_symbol(*op);
            line(
                out,
                &format!(
                    "{pad}story.{} {operator} {};",
                    rust_ident(name),
                    rust_write(ctx.vars, name, value)?
                ),
            );
        }
        Statement::Expr { expr } => {
            line(out, &format!("{pad}{};", rust_standalone(expr, ctx.vars)?));
        }
        Statement::If {
            branches,
            else_body,
        } => {
            generate_if(out, branches, else_body.as_deref(), depth, ctx)?;
        }
        Statement::Menu { choices } => {
            generate_menu(out, choices, depth, ctx)?;
        }
        Statement::While { condition, body } => {
            line(
                out,
                &format!("{pad}while {} {{", rust_standalone(condition, ctx.vars)?),
            );
            generate_block(out, body, depth + 1, ctx)?;
            line(out, &format!("{pad}}}"));
        }
        Statement::Break => line(out, &format!("{pad}break;")),
        Statement::Continue => line(out, &format!("{pad}continue;")),
        Statement::Save { slot } => save::generate_save(out, &pad, ctx, slot),
        Statement::Load { slot } => save::generate_load(out, &pad, ctx, slot),
        Statement::Label { .. } => {
            return Err(error("nested labels are not supported yet"));
        }
        Statement::Image { .. } => {
            return Err(error("image definitions must be at the top level"));
        }
        Statement::Transform { .. } => {
            return Err(error("transform definitions must be at the top level"));
        }
        Statement::Language { lang } => {
            line(
                out,
                &format!("{pad}game.set_language({});", rust_string(lang)),
            );
        }
        Statement::Table { .. } => {
            return Err(error("translation tables must be at the top level"));
        }
    }
    Ok(())
}

fn generate_if(
    out: &mut String,
    branches: &[Branch],
    else_body: Option<&[Statement]>,
    depth: usize,
    ctx: &Ctx,
) -> Result<(), CodegenError> {
    let pad = "    ".repeat(depth);
    for (index, branch) in branches.iter().enumerate() {
        let head = if index == 0 {
            format!("{pad}if")
        } else {
            format!("{pad}}} else if")
        };
        line(
            out,
            &format!(
                "{head} {} {{",
                rust_standalone(&branch.condition, ctx.vars)?
            ),
        );
        generate_block(out, &branch.body, depth + 1, ctx)?;
    }
    if let Some(body) = else_body {
        line(out, &format!("{pad}}} else {{"));
        generate_block(out, body, depth + 1, ctx)?;
    }
    line(out, &format!("{pad}}}"));
    Ok(())
}

fn generate_menu(
    out: &mut String,
    choices: &[Choice],
    depth: usize,
    ctx: &Ctx,
) -> Result<(), CodegenError> {
    let pad = "    ".repeat(depth);
    let mut call = String::from("match game.menu(&[");
    for (index, choice) in choices.iter().enumerate() {
        if index > 0 {
            call.push_str(", ");
        }
        call.push_str(&rust_string(&choice.prompt));
    }
    call.push_str("]).await {");
    line(out, &format!("{pad}{call}"));
    let last = choices.len().saturating_sub(1);
    for (index, choice) in choices.iter().enumerate() {
        let pattern = if index == last {
            "_".to_string()
        } else {
            index.to_string()
        };
        line(out, &format!("{pad}    {pattern} => {{"));
        generate_block(out, &choice.body, depth + 2, ctx)?;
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
