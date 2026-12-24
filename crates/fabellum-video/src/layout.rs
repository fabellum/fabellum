// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Stage geometry: where each sprite lands, given its slot in the row and
//! its transform. Pure math — no macroquad — so the rules are unit-tested
//! as a black box.

use fabellum_runtime::render::Transform;

pub(crate) const SPRITE_WIDTH: f32 = 180.0;
pub(crate) const SPRITE_HEIGHT: f32 = 380.0;
pub(crate) const SPRITE_SLOT: f32 = 260.0;
pub(crate) const TEXTBOX_HEIGHT: f32 = 150.0;

/// Where and how one sprite is drawn.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Placement {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    /// Clockwise rotation in radians (macroquad's `DrawTextureParams`).
    pub(crate) rotation: f32,
    pub(crate) alpha: f32,
}

/// Computes the placement of the sprite whose row slot starts at `row_x`.
///
/// Without a transform the sprite keeps its slot, just above the text box.
/// A transform overrides that: `xalign` and `yalign` are fractions of the
/// free space (0.0 = left/top edge, 1.0 = right/bottom edge, Ren'Py
/// semantics), `zoom` scales around the slot center, `rotate` is in
/// degrees, and `alpha` is opacity.
#[must_use]
pub(crate) fn placement(
    row_x: f32,
    screen_width: f32,
    screen_height: f32,
    transform: Option<&Transform>,
) -> Placement {
    let transform = transform.cloned().unwrap_or_default();
    let zoom = transform.zoom.unwrap_or(1.0);
    let width = SPRITE_WIDTH * zoom;
    let height = SPRITE_HEIGHT * zoom;
    // Alignment uses the zoomed footprint, so an edge alignment stays on the
    // screen edge even while zoomed. Without one, the sprite keeps its slot:
    // centered in the slot horizontally, on the sprite row vertically.
    let row_y = screen_height - TEXTBOX_HEIGHT - SPRITE_HEIGHT - 20.0;
    let x = transform
        .xalign
        .map_or(row_x + (SPRITE_WIDTH - width) / 2.0, |f| {
            f * (screen_width - width)
        });
    let y = transform
        .yalign
        .map_or(row_y + (SPRITE_HEIGHT - height) / 2.0, |f| {
            f * (screen_height - height)
        });
    Placement {
        x,
        y,
        width,
        height,
        rotation: transform.rotate.map_or(0.0, f32::to_radians),
        alpha: transform.alpha.unwrap_or(1.0),
    }
}

/// Computes the top edge of the dialogue textbox.
///
/// `yalign` is a fraction of the free space above the bottom edge
/// (0.0 = top of the screen, 1.0 = flush with the bottom, Ren'Py
/// semantics); without one the textbox sits at the bottom.
#[must_use]
pub(crate) fn textbox_top(screen_height: f32, yalign: Option<f32>) -> f32 {
    (screen_height - TEXTBOX_HEIGHT) * yalign.unwrap_or(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 800×600 stage; a 1-sprite row starts at (800 − 260) / 2 = 270.
    const ROW_1: f32 = 270.0;

    #[test]
    fn a_sprite_without_a_transform_keeps_its_row_slot() {
        let placed = placement(140.0, 800.0, 600.0, None);
        assert_eq!(placed.x, 140.0);
        // 600 − 150 − 380 − 20 = 50: just above the text box.
        assert_eq!(placed.y, 50.0);
        assert_eq!(placed.width, 180.0);
        assert_eq!(placed.height, 380.0);
        assert_eq!(placed.rotation, 0.0);
        assert_eq!(placed.alpha, 1.0);
    }

    #[test]
    fn align_positions_are_fractions_of_the_free_space() {
        let left = Transform {
            xalign: Some(0.0),
            ..Transform::default()
        };
        assert_eq!(placement(ROW_1, 800.0, 600.0, Some(&left)).x, 0.0);
        let right = Transform {
            xalign: Some(1.0),
            ..Transform::default()
        };
        assert_eq!(placement(ROW_1, 800.0, 600.0, Some(&right)).x, 620.0);
        let center = Transform {
            xalign: Some(0.5),
            ..Transform::default()
        };
        assert_eq!(placement(ROW_1, 800.0, 600.0, Some(&center)).x, 310.0);
        let bottom = Transform {
            yalign: Some(1.0),
            ..Transform::default()
        };
        assert_eq!(placement(ROW_1, 800.0, 600.0, Some(&bottom)).y, 220.0);
    }

    #[test]
    fn zoom_scales_around_the_slot_center() {
        let zoomed = Transform {
            zoom: Some(2.0),
            ..Transform::default()
        };
        let placed = placement(ROW_1, 800.0, 600.0, Some(&zoomed));
        assert_eq!(placed.width, 360.0);
        assert_eq!(placed.height, 760.0);
        // Slot center stays: 270 + 90 = 180 + 180 = 360.
        assert_eq!(placed.x, 180.0);
        // 50 + 190 = −140 + 380 = 240.
        assert_eq!(placed.y, -140.0);
    }

    #[test]
    fn align_and_zoom_compose() {
        // xalign 1.0 with zoom 2.0: the zoomed sprite's right edge sits at
        // the screen edge, because alignment uses the zoomed footprint.
        let both = Transform {
            xalign: Some(1.0),
            zoom: Some(2.0),
            ..Transform::default()
        };
        let placed = placement(ROW_1, 800.0, 600.0, Some(&both));
        assert_eq!(placed.x + placed.width, 800.0);
    }

    #[test]
    fn rotation_is_degrees_and_alpha_passes_through() {
        let tilted = Transform {
            rotate: Some(90.0),
            alpha: Some(0.5),
            ..Transform::default()
        };
        let placed = placement(ROW_1, 800.0, 600.0, Some(&tilted));
        assert!((placed.rotation - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert_eq!(placed.alpha, 0.5);
    }

    #[test]
    fn textbox_top_is_a_fraction_of_the_free_space() {
        // 800×600 stage: the textbox is 150 tall, so it can slide over
        // 600 − 150 = 450 pixels of free space.
        assert_eq!(textbox_top(600.0, None), 450.0);
        assert_eq!(textbox_top(600.0, Some(0.5)), 225.0);
        assert_eq!(textbox_top(600.0, Some(0.0)), 0.0);
        assert_eq!(textbox_top(600.0, Some(1.0)), 450.0);
    }
}
