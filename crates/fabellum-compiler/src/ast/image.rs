// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Composite image definitions (spec §4.3a).

/// The value of an `image` definition: a path string or a composite canvas.
#[derive(Debug, Clone, PartialEq)]
pub enum ImageValue {
    /// `image NAME = "path"` — the conventional single asset.
    Path(String),
    /// `image NAME = Composite(...)` — a canvas built from layers.
    Composite(CompositeDef),
}

/// A composite canvas: `Composite((width, height), layer, ...)`.
#[derive(Debug, Clone, PartialEq)]
pub struct CompositeDef {
    /// The canvas width in pixels.
    pub width: u32,
    /// The canvas height in pixels.
    pub height: u32,
    /// The layers, bottom first.
    pub layers: Vec<CompositeLayer>,
}

/// One canvas layer: an image placed at `(x, y)` from the canvas top-left.
#[derive(Debug, Clone, PartialEq)]
pub struct CompositeLayer {
    /// The horizontal offset in pixels.
    pub x: i32,
    /// The vertical offset in pixels.
    pub y: i32,
    /// The image the layer draws.
    pub image: CompositeLayerImage,
}

/// The image a composite layer draws.
#[derive(Debug, Clone, PartialEq)]
pub enum CompositeLayerImage {
    /// A path string, drawn at its natural size.
    Path(String),
    /// `Transform("path", alpha=N)` — drawn at the given opacity.
    Faded { path: String, alpha: f64 },
    /// `Scale("path", width, height)` — stretched to the given pixel size.
    Scaled {
        path: String,
        width: u32,
        height: u32,
    },
    /// A nested `Composite(...)`, drawn as one layer of the outer canvas.
    Nested(Box<CompositeDef>),
}
