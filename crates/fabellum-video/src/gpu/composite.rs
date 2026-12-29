// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Composite canvas rasterization (spec §4.3a): a `Composite` is drawn once
//! into an offscreen render target — layers at their offsets, in source
//! order, clipped to the canvas — and the resulting texture stands in for
//! the canvas wherever it is shown.

use fabellum_runtime::render::{Composite, LayerImage};
use macroquad::camera::{Camera2D, pop_camera_state, push_camera_state, set_camera};
use macroquad::color::Color;
use macroquad::math::{Rect, vec2};
use macroquad::texture::{DrawTextureParams, Texture2D, draw_texture_ex, render_target};
use macroquad::window::clear_background;
use num_traits::ToPrimitive;
use std::rc::Rc;

use crate::assets::TextureBook;

/// One resolved layer of a canvas: the asset to draw (or a nested canvas to
/// rasterize), where it lands, and how.
#[derive(Debug, PartialEq)]
pub(crate) struct PlanLayer {
    /// The asset path to load; `None` for a nested canvas.
    pub(crate) path: Option<String>,
    /// A nested canvas, rasterized into its own texture before drawing.
    pub(crate) nested: Option<Composite>,
    /// Top-left corner on the canvas in pixels; negative values fall off
    /// the canvas and are clipped.
    pub(crate) x: f32,
    pub(crate) y: f32,
    /// `im.Scale` destination size; `None` draws the asset at its natural
    /// size.
    pub(crate) size: Option<(u32, u32)>,
    /// Opacity, clamped to `0.0..=1.0`.
    pub(crate) alpha: f32,
}

/// The canvas size for drawing: `None` for a degenerate canvas (zero width
/// or height), which falls back to the placeholder sprite box.
#[must_use]
pub(crate) fn canvas(composite: &Composite) -> Option<(u32, u32)> {
    if composite.width == 0 || composite.height == 0 {
        None
    } else {
        Some((composite.width, composite.height))
    }
}

/// Resolves `composite`'s layers into draw instructions, in source order:
/// paths, nested canvases, offsets, scaled sizes, and clamped alphas. Pure
/// resolution — the GL pass in [`rasterize`] consumes the plan.
#[must_use]
pub(crate) fn draw_plan(composite: &Composite) -> Vec<PlanLayer> {
    composite
        .layers
        .iter()
        .map(|layer| {
            let (path, nested, size, alpha) = match &layer.image {
                LayerImage::Path(path) => (Some(path.clone()), None, None, 1.0),
                LayerImage::Faded { path, alpha } => {
                    (Some(path.clone()), None, None, alpha.clamp(0.0, 1.0))
                }
                LayerImage::Scaled {
                    path,
                    width,
                    height,
                } => (Some(path.clone()), None, Some((*width, *height)), 1.0),
                LayerImage::Composite(nested) => (None, Some((**nested).clone()), None, 1.0),
            };
            PlanLayer {
                path,
                nested,
                x: layer.x.to_f32().unwrap_or_default(),
                y: layer.y.to_f32().unwrap_or_default(),
                size,
                alpha,
            }
        })
        .collect()
}

/// Rasterizes `composite` into an offscreen texture: layers painted in
/// source order at their offsets, clipped to the canvas, transparent outside
/// content. Returns `None` for a degenerate canvas.
///
/// Every layer texture is resolved before the offscreen pass starts, and the
/// pass itself holds no awaits: the camera swap must not be interrupted by
/// the frame loop.
pub(crate) async fn rasterize(
    composite: &Composite,
    textures: &mut TextureBook,
) -> Option<Rc<Texture2D>> {
    let (width, height) = canvas(composite)?;
    let mut layers = Vec::new();
    for layer in draw_plan(composite) {
        let texture = match &layer.nested {
            // Nested canvases recurse; the boxing keeps the future finite.
            Some(nested) => Box::pin(rasterize(nested, textures)).await,
            None => {
                textures
                    .load(&[layer.path.clone().unwrap_or_default()])
                    .await
            }
        };
        layers.push((texture, layer));
    }
    let target = render_target(width, height);
    let mut camera = Camera2D::from_display_rect(Rect::new(
        0.0,
        0.0,
        width.to_f32().unwrap_or_default(),
        height.to_f32().unwrap_or_default(),
    ));
    camera.render_target = Some(target.clone());
    push_camera_state();
    set_camera(&camera);
    // A transparent clear keeps the canvas see-through outside its content.
    clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
    for (texture, layer) in &layers {
        // A layer whose asset failed to load draws nothing.
        let Some(texture) = texture else {
            continue;
        };
        let params = DrawTextureParams {
            dest_size: layer.size.map(|(w, h)| {
                vec2(
                    w.to_f32().unwrap_or_default(),
                    h.to_f32().unwrap_or_default(),
                )
            }),
            ..Default::default()
        };
        let tint = Color::new(1.0, 1.0, 1.0, layer.alpha);
        draw_texture_ex(texture, layer.x, layer.y, tint, params);
    }
    // Flushes the pass and restores the caller's camera; dropping the
    // target deletes the FBO, but the texture outlives it.
    pop_camera_state();
    Some(Rc::new(target.texture.clone()))
}

#[cfg(test)]
mod tests {
    use super::{PlanLayer, canvas, draw_plan};
    use fabellum_runtime::render::{Composite, Layer, LayerImage};

    fn layer(x: i32, y: i32, image: LayerImage) -> Layer {
        Layer { x, y, image }
    }

    fn faded(path: &str, alpha: f32) -> LayerImage {
        LayerImage::Faded {
            path: path.to_string(),
            alpha,
        }
    }

    #[test]
    fn layers_keep_their_source_order_and_offsets() {
        let composite = Composite {
            width: 180,
            height: 380,
            layers: vec![
                layer(0, 0, LayerImage::Path("red.png".to_string())),
                layer(-30, -50, LayerImage::Path("badge.png".to_string())),
            ],
        };
        let plan = draw_plan(&composite);
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0].path.as_deref(), Some("red.png"));
        assert_eq!((plan[0].x, plan[0].y), (0.0, 0.0));
        assert_eq!(plan[1].path.as_deref(), Some("badge.png"));
        // Negative offsets land as-is: the render target's bounds clip
        // whatever falls off the canvas.
        assert_eq!((plan[1].x, plan[1].y), (-30.0, -50.0));
    }

    #[test]
    fn faded_alpha_is_clamped_to_the_unit_range() {
        let composite = Composite {
            width: 10,
            height: 10,
            layers: vec![
                layer(0, 0, faded("a.png", 1.5)),
                layer(0, 0, faded("b.png", -0.2)),
                layer(0, 0, LayerImage::Path("c.png".to_string())),
            ],
        };
        let plan = draw_plan(&composite);
        assert_eq!(plan[0].alpha, 1.0);
        assert_eq!(plan[1].alpha, 0.0);
        assert_eq!(plan[2].alpha, 1.0);
    }

    #[test]
    fn scaled_layers_carry_their_destination_size() {
        let composite = Composite {
            width: 180,
            height: 380,
            layers: vec![
                layer(
                    0,
                    0,
                    LayerImage::Scaled {
                        path: "badge.png".to_string(),
                        width: 180,
                        height: 380,
                    },
                ),
                layer(0, 0, LayerImage::Path("red.png".to_string())),
            ],
        };
        let plan = draw_plan(&composite);
        assert_eq!(plan[0].size, Some((180, 380)));
        assert_eq!(plan[1].size, None);
    }

    #[test]
    fn nested_canvases_are_planned_as_whole_images() {
        let nested = Composite {
            width: 60,
            height: 100,
            layers: vec![layer(0, 0, LayerImage::Path("deep.png".to_string()))],
        };
        let composite = Composite {
            width: 180,
            height: 380,
            layers: vec![
                layer(60, 140, LayerImage::Path("red.png".to_string())),
                layer(10, 20, LayerImage::Composite(Box::new(nested.clone()))),
            ],
        };
        let plan = draw_plan(&composite);
        assert_eq!(plan[1].path, None);
        assert_eq!(plan[1].nested, Some(nested));
        assert_eq!((plan[1].x, plan[1].y), (10.0, 20.0));
        // The plain layer before it stays a plain asset.
        assert_eq!(plan[0].nested, None);
    }

    #[test]
    fn a_zero_sized_canvas_has_no_drawing_box() {
        let flat = Composite {
            width: 180,
            height: 380,
            layers: vec![],
        };
        assert_eq!(canvas(&flat), Some((180, 380)));
        let degenerate = Composite {
            width: 0,
            height: 380,
            layers: vec![],
        };
        assert_eq!(canvas(&degenerate), None);
    }

    #[test]
    fn an_empty_canvas_still_resolves_to_an_empty_plan() {
        let composite = Composite {
            width: 180,
            height: 380,
            layers: vec![],
        };
        assert_eq!(draw_plan(&composite), Vec::<PlanLayer>::new());
    }
}
