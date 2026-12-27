// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Emission of pace runs: consecutive `narrator`/`say`/`pause` statements
//! become one awaited playback call. Long runs are hoisted into top-level
//! `static` arrays, chunked at a fixed cap, so rustc never builds huge
//! literals inside the label's async function — its memory use stays linear
//! in story length instead of quadratic.

use super::expr::{rust_float, rust_string};
use super::render;
use super::stmt::Ctx;
use super::{line, save};
use crate::ast::Statement;
use std::fmt::Write;

/// Runs shorter than this stay inline in the label function: a few literals
/// cost less than the boilerplate of a hoisted array.
const INLINE_LIMIT: usize = 32;

/// One hoisted array never holds more steps than this.
const CHUNK_CAP: usize = 4096;

/// Which kind of pace run a hoisted array holds.
#[derive(Clone, Copy)]
enum Kind {
    Lines,
    Scripts,
}

/// Top-level hoisted definitions collected while generating labels; the
/// caller emits them after the label functions.
#[derive(Default)]
pub(super) struct Hoisted {
    defs: Vec<String>,
    lines: usize,
    scripts: usize,
}

impl Hoisted {
    pub(super) fn defs(&self) -> &[String] {
        &self.defs
    }

    pub(super) fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }
}

/// True for the statements that pace the player: narration, dialogue, and
/// pauses. A maximal run of them becomes one playback call.
pub(super) fn is_pace(stmt: &Statement) -> bool {
    render::is_dialogue(stmt) || matches!(stmt, Statement::Pause { .. })
}

/// Emits one multi-statement pace run: a run of pure dialogue through
/// `dialogue::play`, a run containing a pause through `script::run`. Both
/// play back step by step with the overlay guard after every step, exactly
/// as the inline emission does per statement.
pub(super) fn generate_run(out: &mut String, run: &[Statement], pad: &str, ctx: &Ctx) {
    let label = rust_string(ctx.label);
    let story = save::story_arg(ctx);
    if run.iter().all(render::is_dialogue) {
        generate_dialogue(out, run, pad, &label, story, ctx);
    } else {
        generate_script(out, run, pad, &label, story, ctx);
    }
}

fn generate_dialogue(
    out: &mut String,
    run: &[Statement],
    pad: &str,
    label: &str,
    story: &str,
    ctx: &Ctx,
) {
    if run.len() < INLINE_LIMIT {
        line(
            out,
            &format!("{pad}if fabellum_runtime::dialogue::play(game, {label}, {story}, &["),
        );
        for stmt in run {
            let (speaker, text) = dialogue_pair(stmt);
            line(
                out,
                &format!(
                    "{pad}    ({}, {}),",
                    render::option_literal(speaker),
                    rust_string(text)
                ),
            );
        }
        line(out, &format!("{pad}]).await {{"));
        line(out, &format!("{pad}    return;"));
        line(out, &format!("{pad}}}"));
        return;
    }
    for chunk in run.chunks(CHUNK_CAP) {
        let name = hoist(ctx, Kind::Lines, |name| lines_static(name, chunk));
        emit_play_call(out, pad, "dialogue::play", label, story, &name);
    }
}

fn generate_script(
    out: &mut String,
    run: &[Statement],
    pad: &str,
    label: &str,
    story: &str,
    ctx: &Ctx,
) {
    if run.len() < INLINE_LIMIT {
        line(
            out,
            &format!("{pad}if fabellum_runtime::script::run(game, {label}, {story}, &["),
        );
        for stmt in run {
            line(out, &format!("{pad}    {},", step_literal(stmt)));
        }
        line(out, &format!("{pad}]).await {{"));
        line(out, &format!("{pad}    return;"));
        line(out, &format!("{pad}}}"));
        return;
    }
    for chunk in run.chunks(CHUNK_CAP) {
        let name = hoist(ctx, Kind::Scripts, |name| script_static(name, chunk));
        emit_play_call(out, pad, "script::run", label, story, &name);
    }
}

fn emit_play_call(
    out: &mut String,
    pad: &str,
    function: &str,
    label: &str,
    story: &str,
    name: &str,
) {
    line(
        out,
        &format!("{pad}if fabellum_runtime::{function}(game, {label}, {story}, {name}).await {{"),
    );
    line(out, &format!("{pad}    return;"));
    line(out, &format!("{pad}}}"));
}

/// Builds one hoisted `static` definition, registers it under the next free
/// name of its kind, and returns the name to reference it by.
fn hoist(ctx: &Ctx, kind: Kind, def: impl FnOnce(&str) -> String) -> String {
    let mut hoisted = ctx.hoisted.borrow_mut();
    let (prefix, counter) = match kind {
        Kind::Lines => ("FBL_LINES", &mut hoisted.lines),
        Kind::Scripts => ("FBL_SCRIPT", &mut hoisted.scripts),
    };
    let name = format!("{prefix}_{}", *counter);
    *counter += 1;
    hoisted.defs.push(def(&name));
    name
}

fn lines_static(name: &str, chunk: &[Statement]) -> String {
    let mut def = format!("static {name}: &[(Option<&str>, &str)] = &[");
    for stmt in chunk {
        let (speaker, text) = dialogue_pair(stmt);
        // `write!` to a `String` never fails; the result is dropped on purpose.
        let _ = write!(
            def,
            "\n    ({}, {}),",
            render::option_literal(speaker),
            rust_string(text)
        );
    }
    def.push_str("\n];");
    def
}

fn script_static(name: &str, chunk: &[Statement]) -> String {
    let mut def = format!("static {name}: &[Step] = &[");
    for stmt in chunk {
        // `write!` to a `String` never fails; the result is dropped on purpose.
        let _ = write!(def, "\n    {},", step_literal(stmt));
    }
    def.push_str("\n];");
    def
}

/// The `(speaker, text)` pair of a dialogue statement; narration has none.
fn dialogue_pair(stmt: &Statement) -> (Option<&str>, &str) {
    match stmt {
        Statement::Narrator { text } => (None, text),
        Statement::Say { speaker, text } => (Some(speaker.as_str()), text),
        _ => unreachable!("only dialogue belongs in a dialogue run"),
    }
}

/// The runtime literal for one pace statement inside a script run.
fn step_literal(stmt: &Statement) -> String {
    match stmt {
        Statement::Narrator { text } => format!("Step::Narrator({})", rust_string(text)),
        Statement::Say { speaker, text } => {
            format!("Step::Say({}, {})", rust_string(speaker), rust_string(text))
        }
        Statement::Pause { seconds } => match seconds {
            Some(seconds) => format!("Step::Pause(Some({}))", rust_float(*seconds)),
            None => "Step::Pause(None)".to_string(),
        },
        _ => unreachable!("only pace statements belong in a script run"),
    }
}
