// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Menu layout: where rows sit and which row a click lands on.

/// Vertical space each menu row occupies.
pub(crate) const ROW_HEIGHT: f32 = 60.0;

/// Top y of the menu block: centered, slightly above the middle.
pub(crate) fn top_of(screen_height: f32) -> f32 {
    screen_height / 2.0 - 60.0
}

/// Baseline that centers the font's ascent/descent ink band inside a
/// hit-test row, so the hover highlight matches what the player sees.
pub(crate) fn baseline_in_row(row_top: f32, row_height: f32, ascent: f32, descent: f32) -> f32 {
    row_top + row_height / 2.0 + (ascent - descent) / 2.0
}

/// Row under `y` within a `count`-row menu, or `None` when the click misses.
///
/// Walks down row by row in `f32` space: std has no float→integer
/// conversion, and subtracting a whole row at a time avoids one anyway.
pub(crate) fn row_at(y: f32, screen_height: f32, count: usize) -> Option<usize> {
    let mut rest = y - top_of(screen_height);
    if rest < 0.0 || count == 0 {
        return None;
    }
    let mut picked = 0usize;
    while rest >= ROW_HEIGHT && picked < count {
        rest -= ROW_HEIGHT;
        picked += 1;
    }
    if picked < count { Some(picked) } else { None }
}

#[cfg(test)]
mod tests {
    use super::{ROW_HEIGHT, row_at};

    const SCREEN_H: f32 = 600.0; // rows start at y = 240

    #[test]
    fn clicks_map_to_rows() {
        assert_eq!(row_at(240.0, SCREEN_H, 3), Some(0));
        assert_eq!(row_at(299.0, SCREEN_H, 3), Some(0));
        assert_eq!(row_at(300.0, SCREEN_H, 3), Some(1));
        assert_eq!(row_at(419.0, SCREEN_H, 3), Some(2));
    }

    #[test]
    fn clicks_above_beside_or_past_the_menu_miss() {
        assert_eq!(row_at(100.0, SCREEN_H, 3), None);
        assert_eq!(row_at(420.0, SCREEN_H, 3), None);
        assert_eq!(row_at(300.0, SCREEN_H, 0), None);
    }

    #[test]
    fn the_text_band_centers_in_its_row() {
        // Regression: the baseline sat 15px below the row top, so the visible
        // text hugged the row's top edge while the 60px hitbox extended far
        // below it — the hover highlight fired "a little below" the text.
        // The baseline must center the ascent/descent band in the row.
        let row_top = 240.0;
        let (ascent, descent) = (26.0, 6.6);
        let baseline = super::baseline_in_row(row_top, ROW_HEIGHT, ascent, descent);
        let space_above = (baseline - ascent) - row_top;
        let space_below = (row_top + ROW_HEIGHT) - (baseline + descent);
        assert!(space_above > 0.0, "text must fit inside the row");
        assert!(
            (space_above - space_below).abs() < 0.01,
            "band margins must match: {space_above} above vs {space_below} below"
        );
    }
}
