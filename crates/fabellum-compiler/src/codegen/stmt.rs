// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Statement emission: one `.fbl` statement → Rust lines.

use super::expr::{rust_standalone, rust_string, rust_write};
use super::render;
use super::usage::block_usage;
use super::{CodegenError, error, line, rust_ident, save, ty};
use crate::ast::{AssignOp, Branch, Statement};

/// What every statement emission needs beyond the statement itself.
#[derive(Clone, Copy)]
pub(super) struct Ctx<'a> {
    /// The label the statement sits in; saves checkpoint it.
    pub(super) label: &'a str,
    /// Every `let` variable in declaration order; saves capture them.
    pub(super) vars: &'a [(String, ty::RustType)],
    /// Every top-level `transform` name; `show ... at NAME` must match one.
    pub(super) transforms: &'a [&'a str],
    /// The label of the menu this statement sits in, if any; a `jump` to it
    /// becomes `continue` so the menu re-displays (spec §4.5).
    pub(super) menu_label: Option<&'a str>,
}

pub(super) fn generate_label(
    out: &mut String,
    name: &str,
    body: &[Statement],
    vars: &[(String, ty::RustType)],
    transforms: &[&str],
) -> Result<(), CodegenError> {
    let usage = block_usage(body, !vars.is_empty());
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
        menu_label: None,
    };
    generate_block(out, body, 1, &ctx)?;
    line(out, "}");
    Ok(())
}

fn generate_block(
    out: &mut String,
    stmts: &[Statement],
    depth: usize,
    ctx: &Ctx,
) -> Result<(), CodegenError> {
    for run in stmts.chunk_by(|left, right| render::is_dialogue(left) && render::is_dialogue(right))
    {
        if let [stmt] = run {
            generate_statement(out, stmt, depth, ctx)?;
        } else {
            render::generate_dialogue(out, run, &"    ".repeat(depth), ctx);
        }
    }
    Ok(())
}

/// A jump to the enclosing menu's label re-displays the menu (`continue`);
/// any other jump leaves the story for good (spec §4.5).
fn generate_jump(out: &mut String, label: &str, depth: usize, ctx: &Ctx) {
    let pad = "    ".repeat(depth);
    if ctx.menu_label == Some(label) {
        line(out, &format!("{pad}continue '{};", rust_ident(label)));
    } else {
        line(out, &format!("{pad}game.jump({});", rust_string(label)));
        line(out, &format!("{pad}return;"));
    }
}

fn generate_statement(
    out: &mut String,
    stmt: &Statement,
    depth: usize,
    ctx: &Ctx,
) -> Result<(), CodegenError> {
    let pad = "    ".repeat(depth);
    match stmt {
        Statement::Show { .. }
        | Statement::Scene { .. }
        | Statement::Hide { .. }
        | Statement::Music { .. }
        | Statement::Sound { .. }
        | Statement::Voice { .. }
        | Statement::Style { .. }
        | Statement::Narrator { .. }
        | Statement::Say { .. }
        | Statement::Pause { .. }
        | Statement::Overlay
        | Statement::Gallery
        | Statement::PreloadScene { .. }
        | Statement::PreloadCharacter { .. } => generate_render(out, stmt, &pad, ctx)?,
        Statement::MainMenu { on } => line(out, &format!("{pad}game.set_main_menu({on});")),
        Statement::Jump { label } => generate_jump(out, label, depth, ctx),
        Statement::Call { label } => {
            line(
                out,
                &format!("{pad}Box::pin({}(game, story)).await;", rust_ident(label)),
            );
            line(out, &format!("{pad}if game.jump_pending() {{"));
            line(out, &format!("{pad}    return;"));
            line(out, &format!("{pad}}}"));
        }
        Statement::Return => line(out, &format!("{pad}return;")),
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
        Statement::Menu { .. } => generate_menu(out, stmt, depth, ctx)?,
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
        // `pass` emits nothing: an empty Rust block is valid, so a menu
        // choice (or any block) whose only statement is `pass` compiles.
        Statement::Pass => {}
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

/// Emits the visual statements: `scene`/`show`/`hide`, audio and `style`
/// directives render directly, while input statements (`narrator`, `say`)
/// suspend for the player and are followed by the overlay guard.
fn generate_render(
    out: &mut String,
    stmt: &Statement,
    pad: &str,
    ctx: &Ctx,
) -> Result<(), CodegenError> {
    // A bare transform name must match a top-level `transform` definition;
    // a parameterized one (`Fullpan(15)`) is a Ren'Py call the story never
    // defines, so it passes through as an opaque string and the runtime
    // shows the sprite at its default placement.
    if let Statement::Show {
        transform: Some(name),
        ..
    } = stmt
        && !name.contains('(')
        && !ctx.transforms.contains(&name.as_str())
    {
        return Err(error(format!("unknown transform `{name}`")));
    }
    render::generate(out, stmt, pad)?;
    // Narration, dialogue, pause, and the overlay wait all suspend for the
    // player, so the overlay guard runs after each of them: a load requested
    // while waiting must not be silently dropped.
    if matches!(
        stmt,
        Statement::Narrator { .. }
            | Statement::Say { .. }
            | Statement::Pause { .. }
            | Statement::Overlay
    ) {
        save::generate_overlay_check(out, pad, ctx);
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
    stmt: &Statement,
    depth: usize,
    ctx: &Ctx,
) -> Result<(), CodegenError> {
    let Statement::Menu {
        label,
        caption,
        say,
        choices,
    } = stmt
    else {
        return Ok(());
    };
    let pad = "    ".repeat(depth);
    if let Some(label) = label {
        line(out, &format!("{pad}'{}: loop {{", rust_ident(label)));
    }
    let inner = depth + usize::from(label.is_some());
    let inner_pad = "    ".repeat(inner);
    // Inside a labeled menu, jumps to the label become `continue`; an
    // unlabeled menu keeps the enclosing menu's label, so a jump to an
    // outer menu still resolves from nested choices.
    let ctx = match label {
        Some(label) => Ctx {
            menu_label: Some(label),
            ..*ctx
        },
        None => *ctx,
    };
    if let Some((speaker, text)) = say {
        line(
            out,
            &format!(
                "{inner_pad}game.say({}, {}).await;",
                rust_string(speaker),
                rust_string(text)
            ),
        );
    }
    let caption = match caption {
        Some(caption) => format!("Some({})", rust_string(caption)),
        None => "None".to_owned(),
    };
    let mut call = format!("{inner_pad}let fbl_choice = game.menu({caption}, &[");
    for (index, choice) in choices.iter().enumerate() {
        if index > 0 {
            call.push_str(", ");
        }
        call.push_str(&rust_string(&choice.prompt));
    }
    call.push_str("]).await;");
    line(out, &call);
    // The overlay guard runs after the await but before the arms, so a load
    // jumps away instead of executing the chosen branch.
    save::generate_overlay_check(out, &inner_pad, &ctx);
    line(out, &format!("{inner_pad}match fbl_choice {{"));
    let last = choices.len().saturating_sub(1);
    for (index, choice) in choices.iter().enumerate() {
        let pattern = if index == last {
            "_".to_string()
        } else {
            index.to_string()
        };
        line(out, &format!("{inner_pad}    {pattern} => {{"));
        generate_block(out, &choice.body, inner + 2, &ctx)?;
        line(out, &format!("{inner_pad}    }}"));
    }
    line(out, &format!("{inner_pad}}}"));
    if let Some(label) = label {
        // Falling off the end of the match means the choice is done with the
        // menu; `break` leaves the loop and the story continues past it.
        line(out, &format!("{inner_pad}break '{};", rust_ident(label)));
        line(out, &format!("{pad}}}"));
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
