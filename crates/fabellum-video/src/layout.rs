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

/// Vertical distance between dialogue lines, at the base text size.
pub(crate) const LINE_HEIGHT: f32 = 28.0;

/// Margin from the textbox top to the top of the first ink, scaled by the
/// style's size ratio.
const INK_TOP: f32 = 6.0;

/// Baseline-to-baseline distance from the speaker name to the first line.
const SPEAKER_GAP: f32 = 30.0;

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
///
/// `xpos`/`ypos` place the sprite's anchor point (Ren'Py `xpos`/`ypos`):
/// the left/top edge lands at `pos * screen - anchor * sprite`, where the
/// anchor (`xanchor`/`yanchor`, a fraction of the sprite) defaults to 0.5.
/// An explicit `xpos`/`ypos` overrides the matching `xalign`/`yalign`.
///
/// `natural_width`/`natural_height` are the sprite's unzoomed size: the
/// default sprite box for plain sprites, a composite canvas' own size for
/// composite definitions (spec §4.3a).
#[must_use]
pub(crate) fn placement(
    row_x: f32,
    screen_width: f32,
    screen_height: f32,
    transform: Option<&Transform>,
    natural_width: f32,
    natural_height: f32,
) -> Placement {
    let transform = transform.cloned().unwrap_or_default();
    let zoom = transform.zoom.unwrap_or(1.0);
    let width = natural_width * zoom;
    let height = natural_height * zoom;
    // Alignment uses the zoomed footprint, so an edge alignment stays on the
    // screen edge even while zoomed. Without one, the sprite keeps its slot:
    // centered in the slot horizontally, on the sprite row vertically.
    let row_y = screen_height - TEXTBOX_HEIGHT - natural_height - 20.0;
    let x = match transform.xpos {
        Some(xpos) => xpos * screen_width - transform.xanchor.unwrap_or(0.5) * width,
        None => transform
            .xalign
            .map_or(row_x + (natural_width - width) / 2.0, |f| {
                f * (screen_width - width)
            }),
    };
    let y = match transform.ypos {
        Some(ypos) => ypos * screen_height - transform.yanchor.unwrap_or(0.5) * height,
        None => transform
            .yalign
            .map_or(row_y + (natural_height - height) / 2.0, |f| {
                f * (screen_height - height)
            }),
    };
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

/// Whether the textbox band should be drawn: only when there is text to show.
/// Menus, galleries, and pauses display the picture as-is — an empty band
/// reads as a hole cut out of the screen.
#[must_use]
pub(crate) fn textbox_visible(text: &str) -> bool {
    !text.is_empty()
}

/// Baseline of the speaker name: its ink top sits `INK_TOP` below the
/// textbox top. `ascent` is the font's ascent at the drawn size; `scale`
/// is the style's size ratio and scales the margin with it.
#[must_use]
pub(crate) fn speaker_baseline(top: f32, ascent: f32, scale: f32) -> f32 {
    top + INK_TOP * scale + ascent
}

/// Baseline of the first text line: below the speaker when there is one,
/// otherwise where the speaker would sit.
#[must_use]
pub(crate) fn first_line_baseline(top: f32, has_speaker: bool, ascent: f32, scale: f32) -> f32 {
    let speaker = speaker_baseline(top, ascent, scale);
    if has_speaker {
        speaker + SPEAKER_GAP * scale
    } else {
        speaker
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 800×600 stage; a 1-sprite row starts at (800 − 260) / 2 = 270.
    const ROW_1: f32 = 270.0;

    #[test]
    fn the_textbox_shows_only_when_there_is_text() {
        assert!(!textbox_visible(""));
        assert!(textbox_visible("Hi."));
    }

    #[test]
    fn a_sprite_without_a_transform_keeps_its_row_slot() {
        let placed = placement(140.0, 800.0, 600.0, None, SPRITE_WIDTH, SPRITE_HEIGHT);
        assert_eq!(placed.x, 140.0);
        // 600 − 150 − 380 − 20 = 50: just above the text box.
        assert_eq!(placed.y, 50.0);
        assert_eq!(placed.width, 180.0);
        assert_eq!(placed.height, 380.0);
        assert_eq!(placed.rotation, 0.0);
        assert_eq!(placed.alpha, 1.0);
    }

    #[test]
    fn a_composite_canvas_replaces_the_default_sprite_box() {
        // A 200×400 canvas keeps its slot, measured from its own edges
        // (spec §4.3a): the row bottom is 20px above the text box.
        let placed = placement(140.0, 800.0, 600.0, None, 200.0, 400.0);
        assert_eq!(placed.width, 200.0);
        assert_eq!(placed.height, 400.0);
        assert_eq!(placed.x, 140.0);
        // 600 − 150 − 400 − 20 = 30.
        assert_eq!(placed.y, 30.0);
    }

    #[test]
    fn align_positions_are_fractions_of_the_free_space() {
        let left = Transform {
            xalign: Some(0.0),
            ..Transform::default()
        };
        assert_eq!(
            placement(
                ROW_1,
                800.0,
                600.0,
                Some(&left),
                SPRITE_WIDTH,
                SPRITE_HEIGHT
            )
            .x,
            0.0
        );
        let right = Transform {
            xalign: Some(1.0),
            ..Transform::default()
        };
        assert_eq!(
            placement(
                ROW_1,
                800.0,
                600.0,
                Some(&right),
                SPRITE_WIDTH,
                SPRITE_HEIGHT
            )
            .x,
            620.0
        );
        let center = Transform {
            xalign: Some(0.5),
            ..Transform::default()
        };
        assert_eq!(
            placement(
                ROW_1,
                800.0,
                600.0,
                Some(&center),
                SPRITE_WIDTH,
                SPRITE_HEIGHT
            )
            .x,
            310.0
        );
        let bottom = Transform {
            yalign: Some(1.0),
            ..Transform::default()
        };
        assert_eq!(
            placement(
                ROW_1,
                800.0,
                600.0,
                Some(&bottom),
                SPRITE_WIDTH,
                SPRITE_HEIGHT
            )
            .y,
            220.0
        );
    }

    #[test]
    fn zoom_scales_around_the_slot_center() {
        let zoomed = Transform {
            zoom: Some(2.0),
            ..Transform::default()
        };
        let placed = placement(
            ROW_1,
            800.0,
            600.0,
            Some(&zoomed),
            SPRITE_WIDTH,
            SPRITE_HEIGHT,
        );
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
        let placed = placement(
            ROW_1,
            800.0,
            600.0,
            Some(&both),
            SPRITE_WIDTH,
            SPRITE_HEIGHT,
        );
        assert_eq!(placed.x + placed.width, 800.0);
    }

    #[test]
    fn position_and_anchor_place_by_the_renpy_formula() {
        // Ren'Py `xpos X xanchor A` puts the sprite's left edge at
        // `X * width - A * sprite_width`. On the 800×600 stage with a
        // 180×380 sprite: xpos 0.25 xanchor 0.5 → 200 − 90 = 110.
        let positioned = Transform {
            xpos: Some(0.25),
            xanchor: Some(0.5),
            ..Transform::default()
        };
        assert_eq!(
            placement(
                ROW_1,
                800.0,
                600.0,
                Some(&positioned),
                SPRITE_WIDTH,
                SPRITE_HEIGHT
            )
            .x,
            110.0
        );
        // ypos 1.0 yanchor 1.0 → 600 − 380 = 220, the same as yalign 1.0
        // (the tied case), so a bottom-aligned sprite stays flush.
        let bottom = Transform {
            ypos: Some(1.0),
            yanchor: Some(1.0),
            ..Transform::default()
        };
        assert_eq!(
            placement(
                ROW_1,
                800.0,
                600.0,
                Some(&bottom),
                SPRITE_WIDTH,
                SPRITE_HEIGHT
            )
            .y,
            220.0
        );
        // The anchor defaults to 0.5 (center) when xpos is set but xanchor
        // is not: xpos 0.75 → 600 − 90 = 510.
        let centered = Transform {
            xpos: Some(0.75),
            ..Transform::default()
        };
        assert_eq!(
            placement(
                ROW_1,
                800.0,
                600.0,
                Some(&centered),
                SPRITE_WIDTH,
                SPRITE_HEIGHT
            )
            .x,
            510.0
        );
    }

    #[test]
    fn xpos_overrides_xalign_and_uses_the_zoomed_footprint() {
        // An explicit xpos wins over the xalign shortcut when both are set.
        let both = Transform {
            xalign: Some(1.0),
            xpos: Some(0.25),
            xanchor: Some(0.5),
            ..Transform::default()
        };
        assert_eq!(
            placement(
                ROW_1,
                800.0,
                600.0,
                Some(&both),
                SPRITE_WIDTH,
                SPRITE_HEIGHT
            )
            .x,
            110.0
        );
        // The anchor is a fraction of the zoomed footprint: xpos 0.5
        // xanchor 0.5 zoom 2.0 → 400 − 180 = 220 (sprite 360 wide).
        let zoomed = Transform {
            xpos: Some(0.5),
            xanchor: Some(0.5),
            zoom: Some(2.0),
            ..Transform::default()
        };
        assert_eq!(
            placement(
                ROW_1,
                800.0,
                600.0,
                Some(&zoomed),
                SPRITE_WIDTH,
                SPRITE_HEIGHT
            )
            .x,
            220.0
        );
    }

    #[test]
    fn rotation_is_degrees_and_alpha_passes_through() {
        let tilted = Transform {
            rotate: Some(90.0),
            alpha: Some(0.5),
            ..Transform::default()
        };
        let placed = placement(
            ROW_1,
            800.0,
            600.0,
            Some(&tilted),
            SPRITE_WIDTH,
            SPRITE_HEIGHT,
        );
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

    #[test]
    fn text_ink_stays_inside_the_textbox() {
        // The old built-in font's ascent was 14.2 at 24px; DejaVu's is 22.3.
        // With fixed offsets the speaker name stuck out 12px above the
        // textbox. Baselines derive from font metrics instead: the ink top
        // sits INK_TOP below the textbox top, whatever the font's ascent is.
        let top = 450.0;
        let ascent = 22.3;
        let ink_top = speaker_baseline(top, ascent, 1.0) - ascent;
        assert!((ink_top - (top + 6.0)).abs() < 0.01);
    }

    #[test]
    fn four_dialogue_lines_with_a_speaker_fit_in_the_textbox() {
        let top = 450.0;
        let (ascent, descent) = (22.3, 5.7); // DejaVu Sans at 24px
        let mut base = first_line_baseline(top, true, ascent, 1.0);
        for _ in 0..4 {
            assert!(
                base + descent <= top + TEXTBOX_HEIGHT,
                "the line's ink overflows the textbox bottom"
            );
            base += LINE_HEIGHT;
        }
    }

    #[test]
    fn margins_scale_with_the_text_size() {
        let top = 450.0;
        let ascent = 22.3;
        let half = speaker_baseline(top, ascent / 2.0, 0.5);
        assert!((half - (top + 3.0 + ascent / 2.0)).abs() < 0.01);
    }
}
