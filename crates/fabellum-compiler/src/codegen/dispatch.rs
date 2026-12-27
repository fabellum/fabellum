// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Dispatcher emission: the `Story::dispatch` match and the label-taking
//! loop both flavors run (spec §7).

use super::labels;
use super::{CodegenError, expr, label_ident, line, ty};
use crate::ast::Program;

/// Select the concrete scene outside the async dispatcher so the dispatcher's
/// future has one state for running a scene, independent of the label count.
///
/// # Errors
///
/// Propagates [`CodegenError`] from rendering a parameterized label's default
/// arguments; a default-less parameter gets a zero placeholder, because a
/// `jump` entry carries no arguments (spec §4.1 divergence).
pub(super) fn generate(
    out: &mut String,
    program: &Program,
    vars: &[(String, ty::RustType)],
) -> Result<(), CodegenError> {
    line(out, "impl Story {");
    line(out, "    fn dispatch<'a, R: Renderer>(");
    line(
        out,
        "        &'a mut self, game: &'a mut Game<R>, label: &str,",
    );
    line(
        out,
        "    ) -> Option<std::pin::Pin<Box<dyn std::future::Future<Output = ()> + 'a>>> {",
    );
    line(out, "        match label {");
    for label in labels::collect(program) {
        let mut args = String::new();
        for (index, param) in label.params.iter().enumerate() {
            if index > 0 {
                args.push_str(", ");
            }
            args.push_str(&expr::param_value(vars, param, None)?);
        }
        let args = if args.is_empty() {
            String::new()
        } else {
            format!(", {args}")
        };
        line(
            out,
            &format!(
                "            {} => Some(Box::pin({}(game, self{args}))),",
                expr::rust_string(label.name),
                label_ident(label.name)
            ),
        );
    }
    line(out, "            _ => None,");
    line(out, "        }");
    line(out, "    }");
    line(out, "}");
    line(out, "");
    Ok(())
}

/// Emits the loop that takes one pending label at a time and runs its scene.
pub(super) fn emit_loop(out: &mut String, pad: &str) {
    line(
        out,
        &format!("{pad}while let Some(label) = game.take_label() {{"),
    );
    line(
        out,
        &format!("{pad}    let Some(scene) = story.dispatch(&mut game, &label) else {{"),
    );
    line(out, &format!("{pad}        break;"));
    line(out, &format!("{pad}    }};"));
    line(out, &format!("{pad}    scene.await;"));
    line(out, &format!("{pad}}}"));
}
