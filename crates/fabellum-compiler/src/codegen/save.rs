// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Checkpoint calls and the shared codec for a generated story.

use super::expr::rust_string;
use super::stmt::Ctx;
use super::ty::RustType;
use super::{line, rust_ident};

pub(super) fn generate_save(out: &mut String, pad: &str, ctx: &Ctx, slot: &str) {
    let label = rust_string(ctx.label);
    let slot = rust_string(slot);
    let story = story_arg(ctx);
    line(
        out,
        &format!("{pad}fabellum_runtime::save::write_story(game, {label}, {slot}, {story});"),
    );
}

pub(super) fn generate_load(out: &mut String, pad: &str, ctx: &Ctx, slot: &str) {
    let slot = rust_string(slot);
    let story = story_arg(ctx);
    line(
        out,
        &format!("{pad}if fabellum_runtime::save::load_story(game, {slot}, {story}).await {{"),
    );
    line(out, &format!("{pad}    return;"));
    line(out, &format!("{pad}}}"));
}

pub(super) fn generate_overlay_check(out: &mut String, pad: &str, ctx: &Ctx) {
    let label = rust_string(ctx.label);
    let story = story_arg(ctx);
    line(
        out,
        &format!("{pad}if fabellum_runtime::save::handle_overlay(game, {label}, {story}).await {{"),
    );
    line(out, &format!("{pad}    return;"));
    line(out, &format!("{pad}}}"));
}

pub(super) fn story_arg(ctx: &Ctx) -> &'static str {
    if ctx.vars.is_empty() {
        "&mut ()"
    } else {
        "story"
    }
}

pub(super) fn generate_codec(out: &mut String, vars: &[(String, RustType)]) {
    line(
        out,
        "impl fabellum_runtime::save::CheckpointStory for Story {",
    );
    line(
        out,
        "    fn capture(&self, vars: &mut fabellum_runtime::save::Variables) {",
    );
    for (name, ty) in vars {
        let field = rust_ident(name);
        let value = match ty {
            RustType::Str => format!("self.{field}.clone()"),
            _ => format!("self.{field}"),
        };
        let key = rust_string(name);
        line(
            out,
            &format!("        vars.insert({key}.into(), {value}.into());"),
        );
    }
    line(out, "    }");
    line(out, "");
    line(
        out,
        "    fn restore(&mut self, vars: &fabellum_runtime::save::Variables) {",
    );
    for (name, ty) in vars {
        restore_variable(out, name, *ty);
    }
    line(out, "    }");
    line(out, "");
    line(out, "    fn reset(&mut self) {");
    line(out, "        fbl_reset_story(self);");
    line(out, "    }");
    line(out, "}");
    line(out, "");
}

/// Restores one variable from the checkpoint map, guarded by its type.
fn restore_variable(out: &mut String, name: &str, ty: RustType) {
    let getter = format!("vars.get({})", rust_string(name));
    let field = format!("self.{}", rust_ident(name));
    let (extract, assign) = match ty {
        RustType::Int => ("as_i64", format!("{field} = value;")),
        RustType::Float => ("as_f64", format!("{field} = value;")),
        RustType::Bool => ("as_bool", format!("{field} = value;")),
        RustType::Str => ("as_str", format!("{field} = value.to_string();")),
    };
    line(
        out,
        &format!("        if let Some(value) = {getter}.and_then(|value| value.{extract}()) {{"),
    );
    line(out, &format!("            {assign}"));
    line(out, "        }");
}
