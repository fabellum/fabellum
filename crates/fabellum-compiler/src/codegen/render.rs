// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Emission of renderer-facing commands: scene, character, dialogue, audio.

use super::expr::{rust_float, rust_string};
use super::stmt::Ctx;
use super::{CodegenError, error, line, save, style_literal};
use crate::ast::Statement;

pub(super) fn is_dialogue(stmt: &Statement) -> bool {
    matches!(stmt, Statement::Narrator { .. } | Statement::Say { .. })
}

/// Emits static dialogue data so each line shares the same async playback code.
pub(super) fn generate_dialogue(out: &mut String, run: &[Statement], pad: &str, ctx: &Ctx) {
    let label = rust_string(ctx.label);
    let story = save::story_arg(ctx);
    line(
        out,
        &format!("{pad}if fabellum_runtime::dialogue::play(game, {label}, {story}, &["),
    );
    for stmt in run {
        let (speaker, text) = match stmt {
            Statement::Narrator { text } => (None, text),
            Statement::Say { speaker, text } => (Some(speaker.as_str()), text),
            _ => unreachable!("only consecutive dialogue belongs in the run"),
        };
        let speaker = option_literal(speaker);
        let text = rust_string(text);
        line(out, &format!("{pad}    ({speaker}, {text}),"));
    }
    line(out, &format!("{pad}]).await {{"));
    line(out, &format!("{pad}    return;"));
    line(out, &format!("{pad}}}"));
}

/// Emits one renderer-facing command as an awaited `Game` call: `scene`
/// commits through `.play()`, the rest await directly.
pub(super) fn generate(out: &mut String, stmt: &Statement, pad: &str) -> Result<(), CodegenError> {
    match stmt {
        Statement::Scene { .. } => {
            generate_scene(out, stmt, pad);
        }
        Statement::Show { .. } => {
            generate_show(out, stmt, pad);
        }
        Statement::Hide { .. } => {
            generate_hide(out, stmt, pad);
        }
        Statement::Narrator { text } => {
            line(
                out,
                &format!("{pad}game.narrator({}).await;", rust_string(text)),
            );
        }
        Statement::Pause { seconds } => {
            generate_pause(out, *seconds, pad);
        }
        Statement::Overlay => {
            line(out, &format!("{pad}game.overlay().await;"));
        }
        Statement::Gallery => {
            line(out, &format!("{pad}game.gallery().await;"));
        }
        Statement::Say { speaker, text } => {
            line(
                out,
                &format!(
                    "{pad}game.say({}, {}).await;",
                    rust_string(speaker),
                    rust_string(text)
                ),
            );
        }
        Statement::Music { track } => {
            let call = match track {
                Some(track) => format!("game.play_music({}).await;", rust_string(track)),
                None => "game.stop_music().await;".to_string(),
            };
            line(out, &format!("{pad}{call}"));
        }
        Statement::Sound { path } => {
            line(
                out,
                &format!("{pad}game.play_sound({}).await;", rust_string(path)),
            );
        }
        Statement::Voice { path } => {
            line(
                out,
                &format!("{pad}game.play_voice({}).await;", rust_string(path)),
            );
        }
        Statement::Style { name, props } => {
            line(
                out,
                &format!(
                    "{pad}game.set_style(&{}).await;",
                    style_literal(name, props)
                ),
            );
        }
        Statement::PreloadScene { .. } | Statement::PreloadCharacter { .. } => {
            generate_preload(out, stmt, pad);
        }
        _ => return Err(error("not a render command")),
    }
    Ok(())
}

/// Wraps an optional detail as a `Some(..)`/`None` Rust literal argument.
fn option_literal(value: Option<&str>) -> String {
    value.map_or_else(
        || "None".to_string(),
        |v| format!("Some({})", rust_string(v)),
    )
}

/// Emits a `show` statement as `game.show(...)` with the optional
/// expression, placement, and transition.
fn generate_show(out: &mut String, stmt: &Statement, pad: &str) {
    let Statement::Show {
        character,
        expression,
        transform,
        with,
        zorder,
    } = stmt
    else {
        return;
    };
    let expr = option_literal(expression.as_deref());
    let placed = option_literal(transform.as_deref());
    let transition = option_literal(with.as_deref());
    let zorder_lit = match zorder {
        Some(z) => format!("Some({z})"),
        None => "None".to_string(),
    };
    line(
        out,
        &format!(
            "{pad}game.show({}, {expr}, {placed}, {transition}, {zorder_lit}).await;",
            rust_string(character)
        ),
    );
}

/// Emits a `hide` statement as `game.hide(...)` with the optional transition.
fn generate_hide(out: &mut String, stmt: &Statement, pad: &str) {
    let Statement::Hide { character, with } = stmt else {
        return;
    };
    let transition = option_literal(with.as_deref());
    line(
        out,
        &format!(
            "{pad}game.hide({}, {transition}).await;",
            rust_string(character)
        ),
    );
}

/// Emits a `scene` statement as `game.scene(...)` with the optional variant
/// and transition, committed through `.play()`.
fn generate_scene(out: &mut String, stmt: &Statement, pad: &str) {
    let Statement::Scene { image, at, with } = stmt else {
        return;
    };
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
    call.push_str(".play().await;");
    line(out, &format!("{pad}{call}"));
}

/// Emits a pause as `game.pause()` or, with a duration, as `game.pause_for`
/// with the seconds formatted as a Rust float (spec §4.4b).
fn generate_pause(out: &mut String, seconds: Option<f64>, pad: &str) {
    let call = match seconds {
        Some(seconds) => format!("game.pause_for({}).await;", rust_float(seconds)),
        None => "game.pause().await;".to_string(),
    };
    line(out, &format!("{pad}{call}"));
}

/// Emits a `preload scene`/`preload character` statement as an awaited
/// `Game::preload_*` call with the optional detail as `Some(..)` or `None`.
fn generate_preload(out: &mut String, stmt: &Statement, pad: &str) {
    let (method, name, detail) = match stmt {
        Statement::PreloadScene { name, variant } => ("preload_scene", name, variant.as_deref()),
        Statement::PreloadCharacter { name, expression } => {
            ("preload_character", name, expression.as_deref())
        }
        _ => return,
    };
    let detail = match detail {
        Some(value) => format!("Some({})", rust_string(value)),
        None => "None".to_string(),
    };
    line(
        out,
        &format!("{pad}game.{method}({}, {detail}).await;", rust_string(name)),
    );
}
