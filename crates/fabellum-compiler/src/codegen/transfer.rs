// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Transfer statements: `jump`, `call`, and nested labels (spec §4.1, §4.5).

use super::expr::{param_value, rust_string};
use super::stmt::{Ctx, generate_block};
use super::{CodegenError, error, label_ident, line, loop_ident, rust_ident};
use crate::ast::{Expr, Param, Statement};

/// A jump to the enclosing menu's label re-displays the menu, and a jump to
/// the enclosing nested label re-enters its loop — both `continue`
/// (spec §4.5, §4.1); any other jump leaves the story for good.
pub(super) fn generate_jump(out: &mut String, label: &str, depth: usize, ctx: &Ctx) {
    let pad = "    ".repeat(depth);
    if ctx.menu_label == Some(label) || ctx.nested_label == Some(label) {
        line(out, &format!("{pad}continue '{};", loop_ident(label)));
    } else {
        line(out, &format!("{pad}game.jump({});", rust_string(label)));
        line(out, &format!("{pad}return;"));
    }
}

/// A `call` passes its arguments positionally to the target label's
/// parameters; omitted trailing parameters fall back to their defaults
/// (spec §4.1). The call boundary opens a fresh label window
/// (`push_call_window`) so a save inside the callee records its resume point
/// from the callee's top, where the load replays it. The jump-pending guard
/// after the call lets a save-load requested inside the callee unwind the
/// caller; when pending, its `return` skips the matching `pop_call_window`
/// because the scheduled label has already opened its own window.
pub(super) fn generate_call(
    out: &mut String,
    label: &str,
    args: &[Expr],
    depth: usize,
    ctx: &Ctx,
) -> Result<(), CodegenError> {
    let target = ctx
        .labels
        .iter()
        .find(|found| found.name == label)
        .ok_or_else(|| error(format!("call to unknown label `{label}`")))?;
    let mut call_args = String::new();
    for (index, param) in target.params.iter().enumerate() {
        if index > 0 {
            call_args.push_str(", ");
        }
        call_args.push_str(&param_value(ctx.vars, param, args.get(index))?);
    }
    let separator = if call_args.is_empty() { "" } else { ", " };
    let pad = "    ".repeat(depth);
    line(out, &format!("{pad}game.push_call_window();"));
    line(
        out,
        &format!(
            "{pad}Box::pin({}(game, story{separator}{call_args})).await;",
            label_ident(label)
        ),
    );
    line(out, &format!("{pad}if game.jump_pending() {{"));
    line(out, &format!("{pad}    return;"));
    line(out, &format!("{pad}}}"));
    line(out, &format!("{pad}game.pop_call_window();"));
    Ok(())
}

/// Emits a nested label as an inline loop at its position: falling through
/// enters it, `jump` back re-enters via `continue`, and falling out breaks
/// to the parent's continuation (spec §4.1). The loop top resets the
/// parameters to their defaults — or zero placeholders for default-less
/// ones — so re-entry starts fresh (Ren'Py parity). The hoisted function
/// that serves `call`/`jump` from elsewhere is emitted separately.
pub(super) fn generate_nested_label(
    out: &mut String,
    name: &str,
    params: &[Param],
    body: &[Statement],
    depth: usize,
    ctx: &Ctx,
) -> Result<(), CodegenError> {
    let label = loop_ident(name);
    let pad = "    ".repeat(depth);
    line(out, &format!("{pad}'{label}: loop {{"));
    for param in params {
        line(
            out,
            &format!(
                "{pad}    story.{} = {};",
                rust_ident(&param.name),
                param_value(ctx.vars, param, None)?
            ),
        );
    }
    let inner = Ctx {
        label: name,
        nested_label: Some(name),
        ..*ctx
    };
    generate_block(out, body, depth + 1, &inner)?;
    line(out, &format!("{pad}    break '{label};"));
    line(out, &format!("{pad}}}"));
    Ok(())
}
