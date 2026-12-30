// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Compose straight-alpha pixels before uploading a standalone texture.
//! A render pass owns its GL attachments even when `Texture2D` is cloned.

use crate::assets::{BUDGET, valid_rgba};
use fabellum_runtime::render::{Composite, LayerImage};
use macroquad::texture::{Image, Texture2D, load_image};
use num_traits::ToPrimitive;
use std::rc::Rc;

/// One resolved layer of a canvas: the asset to draw (or a nested canvas to
/// rasterize), where it lands, and how.
#[derive(Debug, PartialEq)]
pub(crate) struct PlanLayer<'a> {
    /// The asset path to load; `None` for a nested canvas.
    pub(crate) path: Option<&'a str>,
    /// A nested canvas, rasterized into its own image before drawing.
    pub(crate) nested: Option<&'a Composite>,
    /// Top-left corner on the canvas in pixels; negative values fall off
    /// the canvas and are clipped.
    pub(crate) x: i32,
    pub(crate) y: i32,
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
/// resolution — the compositor in [`rasterize`] consumes the plan.
#[must_use]
pub(crate) fn draw_plan(composite: &Composite) -> Vec<PlanLayer<'_>> {
    composite
        .layers
        .iter()
        .map(|layer| {
            let (path, nested, size, alpha) = match &layer.image {
                LayerImage::Path(path) => (Some(path.as_str()), None, None, 1.0),
                LayerImage::Faded { path, alpha } => {
                    (Some(path.as_str()), None, None, alpha.clamp(0.0, 1.0))
                }
                LayerImage::Scaled {
                    path,
                    width,
                    height,
                } => (Some(path.as_str()), None, Some((*width, *height)), 1.0),
                LayerImage::Composite(nested) => (None, Some(nested.as_ref()), None, 1.0),
            };
            PlanLayer {
                path,
                nested,
                x: layer.x,
                y: layer.y,
                size,
                alpha,
            }
        })
        .collect()
}

pub(crate) async fn rasterize(composite: &Composite) -> Option<Rc<Texture2D>> {
    let image = compose(composite, BUDGET).await?;
    Some(Rc::new(Texture2D::from_image(&image)))
}

async fn compose(composite: &Composite, budget: usize) -> Option<Image> {
    let (w, h) = canvas(composite)?;
    let width = u16::try_from(w).ok()?;
    let height = u16::try_from(h).ok()?;
    let bytes = (usize::from(width) * usize::from(height)).checked_mul(4)?;
    let remaining = budget.checked_sub(bytes)?;
    let mut dst = Image {
        width,
        height,
        bytes: vec![0; bytes],
    };
    for layer in draw_plan(composite) {
        let src = match layer.nested {
            Some(child) => Box::pin(compose(child, remaining)).await,
            None => load_image(layer.path?).await.ok().filter(valid_rgba),
        };
        if let Some(src) = src {
            paint(&mut dst, &src, &layer);
        }
    }
    Some(dst)
}

// Only visit the visible rectangle, even for enormous scaled layers.
fn paint(dst: &mut Image, src: &Image, layer: &PlanLayer<'_>) {
    let (w, h) = layer
        .size
        .unwrap_or((u32::from(src.width), u32::from(src.height)));
    let (left, top) = (i64::from(layer.x), i64::from(layer.y));
    let stride = usize::from(dst.width);
    let source = src.get_image_data();
    let bottom = (top + i64::from(h)).min(i64::from(dst.height));
    let right = (left + i64::from(w)).min(i64::from(dst.width));
    let pixels = dst.get_image_data_mut();
    for y in top.max(0)..bottom {
        let sy = (y - top) * i64::from(src.height) / i64::from(h);
        for x in left.max(0)..right {
            let sx = (x - left) * i64::from(src.width) / i64::from(w);
            let index = usize::try_from(sy * i64::from(src.width) + sx).unwrap();
            let out = usize::try_from(y).unwrap() * stride + usize::try_from(x).unwrap();
            blend(&mut pixels[out], source[index], layer.alpha);
        }
    }
}

fn blend(dst: &mut [u8; 4], src: [u8; 4], opacity: f32) {
    let a = f32::from(src[3]) * opacity;
    if a == 0.0 {
        return;
    }
    if a >= 255.0 {
        *dst = src;
        return;
    }
    let b = f32::from(dst[3]) * (1.0 - a / 255.0);
    for i in 0..3 {
        dst[i] = ((f32::from(src[i]) * a + f32::from(dst[i]) * b) / (a + b))
            .round()
            .to_u8()
            .unwrap_or_default();
    }
    dst[3] = (a + b).round().to_u8().unwrap_or_default();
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
        assert_eq!(plan[0].path, Some("red.png"));
        assert_eq!((plan[0].x, plan[0].y), (0, 0));
        assert_eq!(plan[1].path, Some("badge.png"));
        // Negative offsets land as-is: the render target's bounds clip
        // whatever falls off the canvas.
        assert_eq!((plan[1].x, plan[1].y), (-30, -50));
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
        assert_eq!(plan[1].nested, Some(&nested));
        assert_eq!((plan[1].x, plan[1].y), (10, 20));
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

#[test]
fn canvas_pixels_keep_straight_alpha_and_clip_scaled_layers() {
    let mut dst = Image {
        width: 2,
        height: 1,
        bytes: vec![0; 8],
    };
    let src = Image {
        width: 1,
        height: 1,
        bytes: vec![220, 40, 30, 255],
    };
    let layer = PlanLayer {
        path: None,
        nested: None,
        x: -1,
        y: 0,
        size: Some((2, 1)),
        alpha: 0.5,
    };
    paint(&mut dst, &src, &layer);
    assert_eq!(dst.bytes, [220, 40, 30, 128, 0, 0, 0, 0]);
    let mut bg = [80, 120, 200, 255];
    blend(&mut bg, dst.get_image_data()[0], 1.0);
    assert_eq!(bg, [150, 80, 115, 255]);
}

#[test]
fn hero_canvas_matches_both_imported_poses_before_upload() {
    let image = |width, height, rgba: [u8; 4]| Image {
        width,
        height,
        bytes: rgba.repeat(usize::from(width) * usize::from(height)),
    };
    let red = [220, 40, 30, 255];
    let green = [20, 200, 80, 255];
    let base = image(180, 380, red);
    let badge = image(60, 100, green);
    for (y, upper, middle) in [(140, red, green), (40, green, red)] {
        let mut dst = image(180, 380, [0; 4]);
        let mut layer = PlanLayer {
            path: None,
            nested: None,
            x: 0,
            y: 0,
            size: None,
            alpha: 1.0,
        };
        paint(&mut dst, &base, &layer);
        layer.x = 60;
        layer.y = y;
        paint(&mut dst, &badge, &layer);
        let sample = |x: usize, y: usize| dst.get_image_data()[(y - 110) * 180 + x - 390];
        assert_eq!(sample(480, 190), upper);
        assert_eq!(sample(480, 300), middle);
        assert_eq!(sample(420, 300), red);
    }
}
