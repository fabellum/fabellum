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

/// Emits the checkpoint write for `save "slot"`: the display snapshot (music,
/// backdrop, sprites) rides along so a later load rebuilds the picture.
pub(super) fn generate_save(out: &mut String, pad: &str, ctx: &Ctx, slot: &str) {
    let header = format!(
        "{pad}fabellum_runtime::save::write({}, {}, &game.snapshot(), game.journal().base(), ",
        rust_string(ctx.label),
        rust_string(slot)
    );
    emit_capture(out, pad, ctx, &header, ", game.screenshot());");
}

/// Emits the checkpoint read for `load "slot"`: restore the variables and the
/// display state, reset the journal for the new run, then jump to the saved
/// label and stop this label's execution.
pub(super) fn generate_load(out: &mut String, pad: &str, ctx: &Ctx, slot: &str) {
    let header = format!(
        "{pad}if let Some(state) = fabellum_runtime::save::read({}, ",
        rust_string(slot)
    );
    emit_restore(out, pad, ctx, &header, ") {");
    line(
        out,
        &format!("{pad}    game.restore(state.checkpoint).await;"),
    );
    line(
        out,
        &format!("{pad}    game.reset_journal(state.journal_base);"),
    );
    line(out, &format!("{pad}    game.jump(&state.label);"));
    line(out, &format!("{pad}    return;"));
    line(out, &format!("{pad}}}"));
}

/// Emits the overlay guard that follows every input statement: a pending save
/// writes the checkpoint here, a pending load restores the variables and the
/// display state, then jumps to the saved label, and a pending rollback
/// rewinds the story to an earlier utterance (spec §4.15).
pub(super) fn generate_overlay_check(out: &mut String, pad: &str, ctx: &Ctx) {
    let inner = format!("{pad}    ");
    // A loop, not a single take: the re-wait below lets the player open the
    // overlay and save again, and each request must write its checkpoint at
    // this same point — never slip into the next statement's guard.
    line(
        out,
        &format!("{pad}while let Some(slot) = game.take_save_request() {{"),
    );
    let header = format!(
        "{inner}fabellum_runtime::save::write({}, &slot, &game.snapshot(), game.journal().base(), ",
        rust_string(ctx.label)
    );
    emit_capture(out, &inner, ctx, &header, ", game.screenshot());");
    line(out, &format!("{inner}game.rewait().await;"));
    line(out, &format!("{pad}}}"));
    line(
        out,
        &format!("{pad}if let Some(slot) = game.take_load_request() {{"),
    );
    let header = format!("{inner}if let Some(state) = fabellum_runtime::save::read(&slot, ");
    emit_restore(out, &inner, ctx, &header, ") {");
    line(
        out,
        &format!("{inner}    game.restore(state.checkpoint).await;"),
    );
    line(
        out,
        &format!("{inner}    game.reset_journal(state.journal_base);"),
    );
    line(out, &format!("{inner}    game.jump(&state.label);"));
    line(out, &format!("{inner}    return;"));
    line(out, &format!("{inner}}}"));
    line(out, &format!("{pad}}}"));
    emit_rollback_check(out, pad, ctx);
}

/// Emits the rollback guard: a pending rewind resets the story variables (the
/// generated `fbl_reset_story` runs them back to their top-level values),
/// truncates the journal, and replays the story silently up to the target
/// utterance.
fn emit_rollback_check(out: &mut String, pad: &str, ctx: &Ctx) {
    let inner = format!("{pad}    ");
    line(
        out,
        &format!("{pad}if let Some(target) = game.take_rollback_request() {{"),
    );
    if !ctx.vars.is_empty() {
        line(out, &format!("{inner}fbl_reset_story(story);"));
    }
    line(out, &format!("{inner}game.rollback_to(target);"));
    line(out, &format!("{inner}game.begin(\"start\");"));
    line(out, &format!("{inner}return;"));
    line(out, &format!("{pad}}}"));
}

/// Emits `header` plus the capture closure (`|vars| { inserts }`, or
/// `|_vars| {}` when the program has no variables) and `tail`, which closes
/// the call: `, game.screenshot());` for a statement, `) {` for an `if let`
/// header.
fn emit_capture(out: &mut String, pad: &str, ctx: &Ctx, header: &str, tail: &str) {
    if ctx.vars.is_empty() {
        line(out, &format!("{header}|_vars| {{}}{tail}"));
        return;
    }
    line(out, &format!("{header}|vars| {{"));
    for (name, ty) in ctx.vars {
        // `story` is behind `&mut`: a `String` field cannot be moved out
        // (E0507), so non-Copy types are cloned; Copy types convert as-is.
        let value = match ty {
            RustType::Str => format!("story.{}.clone()", rust_ident(name)),
            _ => format!("story.{}", rust_ident(name)),
        };
        line(
            out,
            &format!(
                "{pad}    vars.insert({}.into(), {value}.into());",
                rust_string(name)
            ),
        );
    }
    line(out, &format!("{pad}}}{tail}"));
}

/// Emits `header` plus the restore closure (one type-guarded assignment per
/// variable, or `|_vars| {}` when there are none) and `tail`, as for
/// [`emit_capture`].
fn emit_restore(out: &mut String, pad: &str, ctx: &Ctx, header: &str, tail: &str) {
    if ctx.vars.is_empty() {
        line(out, &format!("{header}|_vars| {{}}{tail}"));
        return;
    }
    line(out, &format!("{header}|vars| {{"));
    for (name, ty) in ctx.vars {
        restore_variable(out, pad, name, *ty);
    }
    line(out, &format!("{pad}}}{tail}"));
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
