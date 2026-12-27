// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Grid layout for the save/load overlay screens: Ren'Py-style cells with a
//! thumbnail area and a caption band, centered in the window.

/// Cell width in pixels.
const CELL_W: f32 = 200.0;
/// Cell height in pixels.
const CELL_H: f32 = 130.0;
/// Minimum margin kept around the grid.
const MARGIN: f32 = 30.0;
/// Gap between neighbouring cells.
const GAP: f32 = 16.0;

/// A centered grid of `count` equal cells on a `screen_w`×`screen_h` viewport.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Grid {
    cols: usize,
    rows: usize,
    count: usize,
    left: f32,
    top: f32,
}

impl Grid {
    /// Builds the grid: as many columns as fit the viewport, the cell block
    /// centered, margins clamped to zero on tiny viewports.
    #[must_use]
    pub(crate) fn new(count: usize, screen_w: f32, screen_h: f32) -> Self {
        let cols = cols_for(screen_w);
        let mut rows = 0usize;
        let mut covered = 0usize;
        while covered < count {
            rows += 1;
            covered += cols;
        }
        let used_cols = cols.min(count);
        let left = ((screen_w - span(used_cols, CELL_W, GAP)) / 2.0).max(0.0);
        let top = ((screen_h - span(rows, CELL_H, GAP)) / 2.0).max(0.0);
        Self {
            cols,
            rows,
            count,
            left,
            top,
        }
    }

    /// Number of columns the grid lays cells out in.
    #[must_use]
    pub(crate) fn cols(&self) -> usize {
        self.cols
    }

    /// Rectangle `(x, y, w, h)` of cell `index`, or `None` past the end.
    #[must_use]
    pub(crate) fn cell_rect(&self, index: usize) -> Option<(f32, f32, f32, f32)> {
        if index >= self.count {
            return None;
        }
        let mut x = self.left;
        let mut col = index % self.cols;
        while col > 0 {
            x += CELL_W + GAP;
            col -= 1;
        }
        let mut y = self.top;
        let mut row = index / self.cols;
        while row > 0 {
            y += CELL_H + GAP;
            row -= 1;
        }
        Some((x, y, CELL_W, CELL_H))
    }

    /// Index of the cell under point `(x, y)`; gaps and the area outside the
    /// grid are dead space and yield `None`.
    #[must_use]
    pub(crate) fn index_at(&self, x: f32, y: f32) -> Option<usize> {
        if self.count == 0 {
            return None;
        }
        let mut rest_x = x - self.left;
        if rest_x < 0.0 {
            return None;
        }
        let mut col = 0usize;
        while rest_x >= CELL_W + GAP {
            rest_x -= CELL_W + GAP;
            col += 1;
            if col >= self.cols {
                return None;
            }
        }
        if rest_x > CELL_W {
            return None;
        }
        let mut rest_y = y - self.top;
        if rest_y < 0.0 {
            return None;
        }
        let mut row = 0usize;
        while rest_y >= CELL_H + GAP {
            rest_y -= CELL_H + GAP;
            row += 1;
            if row >= self.rows {
                return None;
            }
        }
        if rest_y > CELL_H {
            return None;
        }
        let index = row * self.cols + col;
        if index < self.count {
            Some(index)
        } else {
            None
        }
    }
}

/// Columns that fit a `screen_w` viewport, counting margins; at least one.
fn cols_for(screen_w: f32) -> usize {
    let mut cols = 1usize;
    while span(cols + 1, CELL_W, GAP) <= screen_w - 2.0 * MARGIN {
        cols += 1;
    }
    cols
}

/// Rows that fit a `screen_h` viewport, counting margins; at least one.
fn rows_for(screen_h: f32) -> usize {
    let available = screen_h - 2.0 * MARGIN;
    let mut rows = 1usize;
    while span(rows + 1, CELL_H, GAP) <= available {
        rows += 1;
    }
    rows
}

/// How many cells fit on one page of a `screen_w`×`screen_h` viewport.
#[must_use]
pub(crate) fn page_capacity(screen_w: f32, screen_h: f32) -> usize {
    cols_for(screen_w) * rows_for(screen_h)
}

/// Total span of `n` cells of `size` with `gap` between them, accumulated by
/// walking — the workspace forbids float casts, so no multiplication.
fn span(n: usize, size: f32, gap: f32) -> f32 {
    if n == 0 {
        return 0.0;
    }
    let mut total = size;
    let mut i = 1usize;
    while i < n {
        total += size + gap;
        i += 1;
    }
    total
}

/// Formats a Unix timestamp as `YYYY-MM-DD HH:MM` (UTC) for save-slot
/// captions: Howard Hinnant's `civil_from_days` in unsigned arithmetic,
/// valid for every timestamp ≥ 1970-01-01 (which `SystemTime::duration_since`
/// guarantees), no date dependency.
#[must_use]
pub(crate) fn format_saved_at(secs: u64) -> String {
    let z = secs / 86_400 + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11], March-based month
    let day = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let month = if mp < 10 { mp + 3 } else { mp - 9 }; // [3, 12] or [1, 2]
    let year = yoe + era * 400 + u64::from(month <= 2);
    let time_of_day = secs % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        time_of_day / 3600,
        (time_of_day % 3600) / 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_visible_cell_maps_back_to_its_item_across_viewports() {
        for (width, height) in [
            (320.0, 480.0),
            (960.0, 600.0),
            (1280.0, 720.0),
            (1920.0, 1080.0),
        ] {
            for count in 0..=page_capacity(width, height) {
                let grid = Grid::new(count, width, height);
                assert_eq!(grid.cell_rect(count), None);
                for index in 0..count {
                    let (x, y, w, h) = grid.cell_rect(index).unwrap();
                    assert!(x >= 0.0 && y >= 0.0 && x + w <= width && y + h <= height);
                    for fraction in [0.01, 0.5, 0.99] {
                        assert_eq!(
                            grid.index_at(x + fraction * w, y + fraction * h),
                            Some(index),
                            "{width}x{height}, {count} cells"
                        );
                    }
                    assert_eq!(grid.index_at(x + w + 1.0, y + h / 2.0), None);
                }
            }
        }
    }

    #[test]
    fn ten_cells_form_four_columns_three_rows_centered() {
        let grid = Grid::new(10, 960.0, 600.0);
        assert_eq!(grid.cols(), 4);
        assert_eq!(grid.cell_rect(0), Some((56.0, 89.0, 200.0, 130.0)));
        assert_eq!(grid.cell_rect(5), Some((272.0, 235.0, 200.0, 130.0)));
        assert_eq!(grid.cell_rect(9), Some((272.0, 381.0, 200.0, 130.0)));
        assert_eq!(grid.cell_rect(10), None);
    }

    #[test]
    fn two_cells_center_as_one_row() {
        let grid = Grid::new(2, 960.0, 600.0);
        assert_eq!(grid.cols(), 4);
        assert_eq!(grid.cell_rect(0), Some((272.0, 235.0, 200.0, 130.0)));
        assert_eq!(grid.cell_rect(1), Some((488.0, 235.0, 200.0, 130.0)));
        assert_eq!(grid.cell_rect(2), None);
    }

    #[test]
    fn one_cell_centers_in_the_window() {
        let grid = Grid::new(1, 960.0, 600.0);
        assert_eq!(grid.cell_rect(0), Some((380.0, 235.0, 200.0, 130.0)));
    }

    #[test]
    fn narrow_windows_shrink_the_column_count() {
        assert_eq!(Grid::new(10, 480.0, 600.0).cols(), 2);
        assert_eq!(Grid::new(10, 320.0, 480.0).cols(), 1);
    }

    #[test]
    fn index_at_finds_cells_and_misses_gaps() {
        let grid = Grid::new(10, 960.0, 600.0);
        assert_eq!(grid.index_at(56.0, 89.0), Some(0));
        assert_eq!(grid.index_at(156.0, 154.0), Some(0));
        assert_eq!(grid.index_at(372.0, 300.0), Some(5));
        assert_eq!(grid.index_at(156.0, 446.0), Some(8));
        assert_eq!(grid.index_at(260.0, 154.0), None);
        assert_eq!(grid.index_at(156.0, 225.0), None);
        assert_eq!(grid.index_at(10.0, 10.0), None);
        assert_eq!(grid.index_at(950.0, 590.0), None);
    }

    #[test]
    fn every_cell_center_hits_its_own_index() {
        let grid = Grid::new(10, 960.0, 600.0);
        for index in 0..10 {
            let (x, y, w, h) = grid.cell_rect(index).expect("cell exists");
            assert_eq!(grid.index_at(x + w / 2.0, y + h / 2.0), Some(index));
        }
    }

    #[test]
    fn empty_grid_has_no_cells() {
        let grid = Grid::new(0, 960.0, 600.0);
        assert_eq!(grid.cell_rect(0), None);
        assert_eq!(grid.index_at(480.0, 300.0), None);
    }

    #[test]
    fn page_capacity_counts_width_and_height_fitting_cells() {
        // 960×600: 4 columns × 3 rows.
        assert_eq!(page_capacity(960.0, 600.0), 12);
        // 480×600: 2 columns × 3 rows.
        assert_eq!(page_capacity(480.0, 600.0), 6);
        // 960×300: 4 columns, but only one row fits the height.
        assert_eq!(page_capacity(960.0, 300.0), 4);
    }

    #[test]
    fn tiny_viewports_keep_at_least_one_cell() {
        assert_eq!(page_capacity(100.0, 100.0), 1);
        assert_eq!(page_capacity(320.0, 480.0), 2);
    }

    #[test]
    fn format_saved_at_matches_reference_utc_dates() {
        assert_eq!(format_saved_at(0), "1970-01-01 00:00");
        assert_eq!(format_saved_at(1_767_225_600), "2026-01-01 00:00");
        assert_eq!(format_saved_at(1_704_067_200), "2024-01-01 00:00");
        assert_eq!(format_saved_at(951_782_400), "2000-02-29 00:00");
        assert_eq!(format_saved_at(1_767_292_860), "2026-01-01 18:41");
        assert_eq!(format_saved_at(86399), "1970-01-01 23:59");
    }
}
