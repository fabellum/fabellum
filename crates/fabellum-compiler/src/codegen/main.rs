// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Entry-point emission: the generated `main` for both flavors (spec §7).

use super::{Flavor, dispatch, expr, line};

/// Emits the program's entry point: setup, the label registry, and the
/// dispatch loop.
pub(super) fn generate_main(
    out: &mut String,
    flavor: Flavor,
    defines: &[String],
    transforms: &[String],
    tables: &[String],
    reset: bool,
    labels: &[&str],
) {
    match flavor {
        Flavor::Terminal => {
            line(out, "fn main() {");
            line(out, "    let mut game = Game::new();");
            line(out, "    let mut story = Story::default();");
            for define in defines {
                line(out, define);
            }
            for transform in transforms {
                line(out, transform);
            }
            for table in tables {
                line(out, table);
            }
            if reset {
                line(out, "    fbl_reset_story(&mut story);");
            }
            line(
                out,
                &format!(
                    "    game.register_labels(&[{}]);",
                    label_names_literal(labels)
                ),
            );
            line(out, "    game.begin(\"start\");");
            line(out, "    fabellum_runtime::block_on(async {");
            dispatch::emit_loop(out, "        ");
            line(out, "    });");
            line(out, "}");
        }
        Flavor::Graphics => {
            // The `quad_main` attribute only accepts a bare identifier (it
            // forwards it to `macroquad::Window::from_config`), so the conf
            // function must be imported first.
            line(out, "use fabellum_video::window_conf;");
            line(out, "#[fabellum_video::quad_main(window_conf)]");
            line(out, "async fn main() {");
            line(
                out,
                "    let mut game = Game::with_renderer(fabellum_video::Gpu::new());",
            );
            line(out, "    let mut story = Story::default();");
            for define in defines {
                line(out, define);
            }
            for transform in transforms {
                line(out, transform);
            }
            for table in tables {
                line(out, table);
            }
            if reset {
                line(out, "    fbl_reset_story(&mut story);");
            }
            line(
                out,
                &format!(
                    "    game.register_labels(&[{}]);",
                    label_names_literal(labels)
                ),
            );
            line(out, "    game.begin(\"start\");");
            dispatch::emit_loop(out, "    ");
            line(out, "}");
        }
    }
}

/// The label names as a Rust slice literal: `&["start", "end"]`'s contents.
fn label_names_literal(labels: &[&str]) -> String {
    labels
        .iter()
        .map(|label| expr::rust_string(label))
        .collect::<Vec<_>>()
        .join(", ")
}
