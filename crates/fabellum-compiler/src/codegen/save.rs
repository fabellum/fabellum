// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! `save` / `load` emission: checkpoint calls into `fabellum_runtime::save`.
//!
//! Capture and restore run as closures over the story's fields, so generated
//! games need no serialization dependency of their own: `Into<Value>` and
//! `Value::as_*` pick the conversions from the inferred variable types.

use super::expr::rust_string;
use super::stmt::Ctx;
use super::ty::RustType;
use super::{line, rust_ident};

/// Emits the checkpoint write for `save "slot"`.
pub(super) fn generate_save(out: &mut String, pad: &str, ctx: &Ctx, slot: &str) {
    let header = format!(
        "{pad}fabellum_runtime::save::write({}, {}, ",
        rust_string(ctx.label),
        rust_string(slot)
    );
    if ctx.vars.is_empty() {
        line(out, &format!("{header}|_vars| {{}});"));
        return;
    }
    line(out, &format!("{header}|vars| {{"));
    for (name, _) in ctx.vars {
        line(
            out,
            &format!(
                "{pad}    vars.insert({}.into(), story.{}.into());",
                rust_string(name),
                rust_ident(name)
            ),
        );
    }
    line(out, &format!("{pad}}});"));
}

/// Emits the checkpoint read for `load "slot"`: restore the variables, then
/// jump to the saved label and stop this label's execution.
pub(super) fn generate_load(out: &mut String, pad: &str, ctx: &Ctx, slot: &str) {
    let header = format!(
        "{pad}if let Some(state) = fabellum_runtime::save::read({}, ",
        rust_string(slot)
    );
    if ctx.vars.is_empty() {
        line(out, &format!("{header}|_vars| {{}}) {{"));
    } else {
        line(out, &format!("{header}|vars| {{"));
        for (name, ty) in ctx.vars {
            restore_variable(out, pad, name, *ty);
        }
        line(out, &format!("{pad}}}) {{"));
    }
    line(out, &format!("{pad}    game.jump(&state.label);"));
    line(out, &format!("{pad}    return;"));
    line(out, &format!("{pad}}}"));
}

/// Restores one variable from the checkpoint map, guarded by its type.
fn restore_variable(out: &mut String, pad: &str, name: &str, ty: RustType) {
    let getter = format!("vars.get({})", rust_string(name));
    let field = format!("story.{}", rust_ident(name));
    let (extract, assign) = match ty {
        RustType::Int => ("as_i64", format!("{field} = value;")),
        RustType::Float => ("as_f64", format!("{field} = value;")),
        RustType::Bool => ("as_bool", format!("{field} = value;")),
        RustType::Str => ("as_str", format!("{field} = value.to_string();")),
    };
    line(
        out,
        &format!("{pad}    if let Some(value) = {getter}.and_then(|value| value.{extract}()) {{"),
    );
    line(out, &format!("{pad}        {assign}"));
    line(out, &format!("{pad}    }}"));
}
