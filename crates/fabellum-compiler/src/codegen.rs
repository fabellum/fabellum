// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Rust code generation: AST → Rust source (spec §7).

#[cfg(test)]
mod cases;
mod expr;
mod labels;
pub mod machine;
mod ty;

use crate::ast::{CompositeDef, CompositeLayerImage, ImageValue, Program, Statement, StyleValue};
pub use machine::{generate, generate_with};
use std::fmt::{self, Write};

/// A code generation error (e.g. an uninferable variable type).
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenError {
    pub message: String,
}

impl fmt::Display for CodegenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for CodegenError {}

fn error(message: impl Into<String>) -> CodegenError {
    CodegenError {
        message: message.into(),
    }
}

/// Which runtime a generated game targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Flavor {
    /// Terminal game: the dispatcher runs under `fabellum_runtime::block_on`.
    #[default]
    Terminal,
    /// Graphics game: the dispatcher runs under `fabellum_video` (macroquad).
    Graphics,
}

fn image_table(program: &Program) -> Option<String> {
    let mut pairs = String::new();
    let mut composites = String::new();
    for stmt in program {
        if let Statement::Image { name, value } = stmt {
            match value {
                ImageValue::Path(path) => {
                    let _ = writeln!(
                        pairs,
                        "({}, {}),",
                        expr::rust_string(name),
                        expr::rust_string(path)
                    );
                }
                ImageValue::Composite(composite) => {
                    let _ = writeln!(
                        composites,
                        "    game.define_composite({}, {});",
                        expr::rust_string(name),
                        composite_literal(composite)
                    );
                }
            }
        }
    }
    let mut setup = String::new();
    if !pairs.is_empty() {
        let _ = write!(setup, "    game.define_images(&[\n{pairs}]);");
    }
    if !composites.is_empty() {
        if !setup.is_empty() {
            setup.push('\n');
        }
        setup.push_str(&composites);
    }
    (!setup.is_empty()).then_some(setup)
}

/// Emits the runtime literal for a composite definition (spec §4.3a):
/// the canvas size, then one `Layer` per entry, bottom first.
fn composite_literal(composite: &CompositeDef) -> String {
    let layers = composite
        .layers
        .iter()
        .map(|layer| {
            format!(
                "Layer {{ x: {}, y: {}, image: {} }}",
                layer.x,
                layer.y,
                layer_image_literal(&layer.image)
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "Composite {{ width: {}, height: {}, layers: vec![{layers}] }}",
        composite.width, composite.height
    )
}

/// Emits the runtime literal for one composite layer image (spec §4.3a):
/// nested canvases become `LayerImage::Composite(Box::new(..))`.
fn layer_image_literal(image: &CompositeLayerImage) -> String {
    match image {
        CompositeLayerImage::Path(path) => {
            format!("LayerImage::Path({}.to_string())", expr::rust_string(path))
        }
        CompositeLayerImage::Faded { path, alpha } => format!(
            "LayerImage::Faded {{ path: {}.to_string(), alpha: {} }}",
            expr::rust_string(path),
            float_lit(*alpha)
        ),
        CompositeLayerImage::Scaled {
            path,
            width,
            height,
        } => format!(
            "LayerImage::Scaled {{ path: {}.to_string(), width: {width}, height: {height} }}",
            expr::rust_string(path)
        ),
        CompositeLayerImage::Nested(nested) => {
            format!(
                "LayerImage::Composite(Box::new({}))",
                composite_literal(nested)
            )
        }
    }
}

fn registration(stmt: &Statement) -> Option<String> {
    match stmt {
        // Top-level `transform` registers a reusable placement at startup.
        Statement::Transform { name, props } => Some(format!(
            "    game.define_transform({});",
            transform_literal(name, props)
        )),
        // Top-level `table` registers a translation table at startup.
        Statement::Table { name, pairs } => Some(format!(
            "    game.define_table({}, &[{}]);",
            expr::rust_string(name),
            table_pairs_literal(pairs)
        )),
        _ => None,
    }
}

/// Emits the runtime literal for a `transform` definition (spec §4.3b):
/// set properties become `Some(value)` fields, the rest stay `None`.
fn transform_literal(name: &str, props: &[(String, f64)]) -> String {
    let mut literal = format!(
        "Transform {{ name: {}.to_string(),",
        expr::rust_string(name)
    );
    for (prop, value) in props {
        // `write!` to a `String` never fails; the result is dropped on purpose.
        let _ = write!(literal, " {prop}: Some({}),", float_lit(*value));
    }
    literal.push_str(" ..Transform::default() }");
    literal
}

/// Emits the pair array for a `table` definition (spec §4.14):
/// `("original", "translation")` tuples joined with commas.
fn table_pairs_literal(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("({}, {})", expr::rust_string(key), expr::rust_string(value)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Emits the runtime literal for a `style` definition (spec §4.3c):
/// set properties become `Some(value)` fields, the rest stay `None`.
pub(super) fn style_literal(name: &str, props: &[(String, StyleValue)]) -> String {
    let mut literal = format!("Style {{ name: {}.to_string(),", expr::rust_string(name));
    for (prop, value) in props {
        let rendered = match value {
            StyleValue::Number(number) => format!("Some({})", float_lit(*number)),
            StyleValue::Color([r, g, b]) => format!(
                "Some([{}, {}, {}])",
                float_lit(f64::from(*r)),
                float_lit(f64::from(*g)),
                float_lit(f64::from(*b))
            ),
        };
        // `write!` to a `String` never fails; the result is dropped on purpose.
        let _ = write!(literal, " {prop}: {rendered},");
    }
    literal.push_str(" ..Style::default() }");
    literal
}

/// Formats an `f64` as a Rust float literal.
///
/// Whole values keep an explicit `.0` suffix: a bare `1` inside `Some(..)`
/// infers as an integer and fails to compile against `Option<f32>` fields.
pub(super) fn float_lit(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 {
        format!("{value:.1}")
    } else {
        value.to_string()
    }
}
