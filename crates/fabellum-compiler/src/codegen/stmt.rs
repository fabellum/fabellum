// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Statement emission: one `.fbl` statement → Rust lines.

use super::expr::{rust_bool, rust_standalone, rust_string, rust_write};
use super::labels::LabelRef;
use super::usage::{block_usage, body_saves};
use super::{
    CodegenError, error, label_ident, line, param_binding, rust_ident, save, transfer, ty,
};
use super::{menu, pace, render};
use crate::ast::{AssignOp, Branch, Statement};
use std::cell::RefCell;
use std::fmt::Write;

/// What every statement emission needs beyond the statement itself.
#[derive(Clone, Copy)]
pub(super) struct Ctx<'a> {
    /// The label the statement sits in; saves checkpoint it.
    pub(super) label: &'a str,
    /// Every `let` variable in declaration order; saves capture them.
    pub(super) vars: &'a [(String, ty::RustType)],
    /// Every top-level `transform` name; `show ... at NAME` must match one.
    pub(super) transforms: &'a [&'a str],
    /// Every label with its parameters; a `call` looks its target up here
    /// to bind arguments (spec §4.1).
    pub(super) labels: &'a [LabelRef<'a>],
    /// The label of the menu this statement sits in, if any; a `jump` to it
    /// becomes `continue` so the menu re-displays (spec §4.5).
    pub(super) menu_label: Option<&'a str>,
    /// The nested label this statement sits in, if any; a `jump` to it
    /// becomes `continue` so its loop re-enters (spec §4.1).
    pub(super) nested_label: Option<&'a str>,
    /// Long pace runs collect their hoisted `static` arrays here; the
    /// caller emits them after all label functions.
    pub(super) hoisted: &'a RefCell<pace::Hoisted>,
}

/// Emits one label as a top-level function: its parameters become Rust
/// parameters, each copied into its story field at the function top, so the
/// body reads them as ordinary variables (spec §4.1).
pub(super) fn generate_label(
    out: &mut String,
    label: &LabelRef<'_>,
    vars: &[(String, ty::RustType)],
    transforms: &[&str],
    all_labels: &[LabelRef<'_>],
    hoisted: &RefCell<pace::Hoisted>,
) -> Result<(), CodegenError> {
    let mut usage = block_usage(label.body, !vars.is_empty());
    // The parameter copy lines at the function top write the story fields.
    usage.story |= !label.params.is_empty();
    let game = if usage.game { "game" } else { "_game" };
    let story = if usage.story { "story" } else { "_story" };
    let mut signature = format!(
        "async fn {}<R: Renderer>({game}: &mut Game<R>, {story}: &mut Story",
        label_ident(label.name)
    );
    for param in label.params {
        let param_ty = ty::var_type(vars, &param.name).ok_or_else(|| {
            error(format!(
                "parameter `{}` in label `{}` has no inferable type",
                param.name, label.name
            ))
        })?;
        // `write!` to a `String` never fails; the result is dropped on purpose.
        let _ = write!(
            signature,
            ", {}: {}",
            param_binding(&param.name),
            param_ty.name()
        );
    }
    signature.push_str(") {");
    line(out, &signature);
    for param in label.params {
        line(
            out,
            &format!(
                "    story.{} = {};",
                rust_ident(&param.name),
                param_binding(&param.name)
            ),
        );
    }
    // A label that saves marks its entry state at the top: the save stores
    // it beside the save-point variables, and a load restores it before
    // replaying, so the replayed prefix's side effects apply exactly once.
    if !vars.is_empty() && body_saves(label.body) {
        line(
            out,
            &format!(
                "    fabellum_runtime::save::mark_label_entry({game}, {}, {story});",
                rust_string(label.name)
            ),
        );
    }
    let ctx = Ctx {
        label: label.name,
        vars,
        transforms,
        labels: all_labels,
        menu_label: None,
        nested_label: None,
        hoisted,
    };
    generate_block(out, label.body, 1, &ctx)?;
    line(out, "}");
    Ok(())
}

pub(super) fn generate_block(
    out: &mut String,
    stmts: &[Statement],
    depth: usize,
    ctx: &Ctx,
) -> Result<(), CodegenError> {
    // Maximal runs of pace statements (narration, dialogue, pauses) become
    // one playback call; a lone statement stays inline with its overlay
    // guard (spec §4.4b).
    let pad = "    ".repeat(depth);
    for run in stmts.chunk_by(|left, right| pace::is_pace(left) && pace::is_pace(right)) {
        match run {
            [stmt] => generate_statement(out, stmt, depth, ctx)?,
            run => pace::generate_run(out, run, &pad, ctx),
        }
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
        Statement::Show { .. }
        | Statement::Scene { .. }
        | Statement::Hide { .. }
        | Statement::Music { .. }
        | Statement::Ambient { .. }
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
        Statement::Window { show } => {
            let method = if *show { "show_window" } else { "hide_window" };
            line(out, &format!("{pad}game.{method}();"));
        }
        Statement::Jump { label } => transfer::generate_jump(out, label, depth, ctx),
        Statement::Call { label, args } => transfer::generate_call(out, label, args, depth, ctx)?,
        // A nested label compiles to an inline loop at its position: falling
        // through enters it, `jump` back re-enters via `continue`, and
        // falling out breaks to the parent's continuation (spec §4.1) —
        // plus the hoisted function that serves `call`/`jump` from elsewhere.
        Statement::Label {
            name, params, body, ..
        } => transfer::generate_nested_label(out, name, params, body, depth, ctx)?,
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
        Statement::Menu { .. } => menu::generate_menu(out, stmt, depth, ctx)?,
        Statement::While { condition, body } => {
            line(
                out,
                &format!("{pad}while {} {{", rust_bool(condition, ctx.vars)?),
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
            &format!("{head} {} {{", rust_bool(&branch.condition, ctx.vars)?),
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
