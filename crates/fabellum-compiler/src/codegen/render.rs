// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Emission of renderer-facing commands: scene, character, dialogue, audio.

use super::expr::{rust_float, rust_string};
use super::{CodegenError, error, line, style_literal};
use crate::ast::Statement;

/// Emits one renderer-facing command as an awaited `Game` call: `scene`
/// commits through `.play()`, the rest await directly.
pub(super) fn generate(out: &mut String, stmt: &Statement, pad: &str) -> Result<(), CodegenError> {
    match stmt {
        Statement::Scene { .. } => {
            generate_scene(out, stmt, pad);
        }
        Statement::Show {
            character,
            expression,
            transform,
        } => {
            let expr = match expression {
                Some(e) => format!("Some({})", rust_string(e)),
                None => "None".to_string(),
            };
            let placed = match transform {
                Some(name) => format!("Some({})", rust_string(name)),
                None => "None".to_string(),
            };
            line(
                out,
                &format!(
                    "{pad}game.show({}, {expr}, {placed}).await;",
                    rust_string(character)
                ),
            );
        }
        Statement::Hide { character } => {
            line(
                out,
                &format!("{pad}game.hide({}).await;", rust_string(character)),
            );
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
