// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Menu layout: where rows sit and which row a click lands on.

/// Vertical space each menu row occupies.
pub(crate) const ROW_HEIGHT: f32 = 60.0;

/// Top y of a `count`-row block: centered vertically, clamped to the screen
/// top so oversized lists stay clickable.
pub(crate) fn band_top(screen_height: f32, count: usize) -> f32 {
    let centered = screen_height / 2.0 - block_height(count) / 2.0;
    if centered < 0.0 { 0.0 } else { centered }
}

fn block_height(count: usize) -> f32 {
    let mut height = 0.0;
    for _ in 0..count {
        height += ROW_HEIGHT;
    }
    height
}

/// Vertical strip reserved below a list band for the page counter, so a
/// full page never pushes the counter off-screen.
const LIST_COUNTER_SPACE: f32 = 44.0;

/// How many 60px rows fit a `screen_height` viewport, reserving room for
/// the page counter; zero on viewports too short for even one row.
#[must_use]
pub(crate) fn list_capacity(screen_height: f32) -> usize {
    let available = screen_height - LIST_COUNTER_SPACE;
    let mut rows = 0usize;
    let mut used = 0.0;
    while used + ROW_HEIGHT <= available {
        used += ROW_HEIGHT;
        rows += 1;
    }
    rows
}

/// Baseline that centers the font's ascent/descent ink band inside a
/// hit-test row, so the hover highlight matches what the player sees.
pub(crate) fn baseline_in_row(row_top: f32, row_height: f32, ascent: f32, descent: f32) -> f32 {
    row_top + row_height / 2.0 + (ascent - descent) / 2.0
}

/// Row under `y` within a centered `count`-row block, or `None` on a miss.
///
/// Walks down row by row in `f32` space: std has no float→integer
/// conversion, and subtracting a whole row at a time avoids one anyway.
pub(crate) fn row_index_at(y: f32, screen_height: f32, count: usize) -> Option<usize> {
    let mut rest = y - band_top(screen_height, count);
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
    use super::{ROW_HEIGHT, band_top, list_capacity, row_index_at};

    const SCREEN_H: f32 = 600.0;

    #[test]
    fn the_list_capacity_reserves_room_for_the_page_counter() {
        // 600px minus the 44px counter strip fits nine 60px rows; the tenth
        // would push the counter off-screen.
        assert_eq!(list_capacity(SCREEN_H), 9);
        assert_eq!(list_capacity(300.0), 4);
        assert_eq!(list_capacity(100.0), 0);
        assert_eq!(list_capacity(660.0), 10);
    }

    #[test]
    fn the_band_centers_any_row_count() {
        // Two rows (the old menu shape) start at 240; three at 210; one at 270.
        assert_eq!(band_top(SCREEN_H, 2), 240.0);
        assert_eq!(band_top(SCREEN_H, 3), 210.0);
        assert_eq!(band_top(SCREEN_H, 1), 270.0);
        assert_eq!(band_top(SCREEN_H, 0), 300.0);
    }

    #[test]
    fn an_oversized_band_clamps_to_the_top() {
        // Twelve rows would start at -60; clamping keeps them on screen.
        assert_eq!(band_top(SCREEN_H, 12), 0.0);
    }

    #[test]
    fn clicks_map_to_rows() {
        // Three rows start at 210: row 0 spans 210..270, and so on.
        assert_eq!(row_index_at(210.0, SCREEN_H, 3), Some(0));
        assert_eq!(row_index_at(269.0, SCREEN_H, 3), Some(0));
        assert_eq!(row_index_at(270.0, SCREEN_H, 3), Some(1));
        assert_eq!(row_index_at(389.0, SCREEN_H, 3), Some(2));
    }

    #[test]
    fn clicks_above_beside_or_past_the_menu_miss() {
        assert_eq!(row_index_at(100.0, SCREEN_H, 3), None);
        assert_eq!(row_index_at(390.0, SCREEN_H, 3), None);
        assert_eq!(row_index_at(300.0, SCREEN_H, 0), None);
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
