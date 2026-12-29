// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Composite image definitions (spec §4.3a): a canvas of layered images
//! drawn as a single sprite, mirroring Ren'Py's `Composite` displayable.

/// What `image NAME = ...` registered under a name: either a plain asset
/// path or a composite canvas built from layers.
#[derive(Debug, Clone, PartialEq)]
pub enum ImageDef {
    /// A single image file, resolved relative to the game's art directory.
    Path(String),
    /// A canvas of layered images drawn together as one sprite.
    Composite(Composite),
}

/// A `Composite((W, H), ...)` canvas: a fixed-size frame whose layers are
/// drawn at integer offsets, clipped to the canvas bounds.
#[derive(Debug, Clone, PartialEq)]
pub struct Composite {
    /// The canvas width in pixels.
    pub width: u32,
    /// The canvas height in pixels.
    pub height: u32,
    /// The layers, drawn in order; later layers cover earlier ones.
    pub layers: Vec<Layer>,
}

/// One layer of a [`Composite`]: an image drawn at `(x, y)` inside the
/// canvas, in the canvas' pixel coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    /// The layer's horizontal offset from the canvas' top-left corner.
    pub x: i32,
    /// The layer's vertical offset from the canvas' top-left corner.
    pub y: i32,
    /// The image this layer draws.
    pub image: LayerImage,
}

/// The image a [`Layer`] draws: a path, a path faded to an opacity, a path
/// scaled to a size, or a nested composite canvas.
#[derive(Debug, Clone, PartialEq)]
pub enum LayerImage {
    /// A single image file at its natural size.
    Path(String),
    /// A path drawn at the given opacity, 0.0 fully transparent to 1.0
    /// fully opaque.
    Faded {
        /// The image file to draw.
        path: String,
        /// The opacity multiplier applied to the image.
        alpha: f32,
    },
    /// A path drawn scaled to `width` × `height` pixels.
    Scaled {
        /// The image file to draw.
        path: String,
        /// The drawn width in pixels.
        width: u32,
        /// The drawn height in pixels.
        height: u32,
    },
    /// A nested composite canvas drawn as one layer of the parent.
    Composite(Box<Composite>),
}
