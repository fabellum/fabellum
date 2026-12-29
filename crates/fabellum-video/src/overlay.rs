// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The save/load overlay: a pure state machine over screens and rows.
//!
//! The overlay has six screens — Main (Save / Load / Rollback / Resume),
//! Save (filled slots plus a new-slot cell), Load (existing slots only),
//! Rollback (journal list), `ConfirmQuit` (the main menu's quit dialog),
//! Gallery (the CG tiles of the `gallery` statement) — and
//! turns player input into [`Action`]s the GPU backend applies.
//! Paginated screens — the slot grids, the rollback list, and the gallery —
//! overflow into pages with a page counter: grid screens page at full
//! capacity and navigate through the footer bar below the tiles; the
//! rollback list reserves in-list `Next >` / `< Prev` cells.
//! Keeping the machine pure lets the whole flow be tested without a
//! graphics context.

pub(crate) mod footer;
mod rows;

use fabellum_runtime::journal::JournalEntry;
use fabellum_runtime::render::GalleryItem;
use fabellum_runtime::save::SlotMeta;

use crate::grid::{Grid, page_capacity};
use crate::menu::{list_capacity, row_index_at};
use rows::RowKind;
use rows::{
    confirm_rows, gallery_rows, grid_page_count, grid_page_rows, load_rows, main_rows,
    next_free_slot, page_count, page_rows, rollback_rows, save_rows,
};

pub(crate) use rows::Row;

/// Which screen the overlay shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    /// Save / Load / Rollback / Resume.
    Main,
    /// Filled slots plus the new-slot cell; paginated.
    Save,
    /// Existing slots only; paginated.
    Load,
    /// Journal entries to rewind to (spec §4.15); paginated.
    Rollback,
    /// The main menu's quit dialog: Esc asks before leaving the game.
    ConfirmQuit,
    /// The CG gallery (spec §4.12b): one tile per `cg_` image definition; paginated.
    Gallery,
}

/// What player input produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    /// Input consumed inside the overlay; keep waiting.
    None,
    /// Dismiss the overlay; the story resumes where it paused.
    Close,
    /// Save to `slot` and keep playing.
    Save(String),
    /// Load `slot`; the story jumps to its checkpoint.
    Load(String),
    /// Rewind to journal entry `index`; restore its snapshot.
    Rollback(usize),
    /// Leave the game; only the confirm-quit dialog produces it.
    Quit,
    /// View the CG at `path` full-screen; only the gallery screen produces it.
    View(String),
}

/// Keyboard navigation for one frame; at most one key fires per frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Nav {
    #[default]
    None,
    Up,
    Down,
    Left,
    Right,
    Enter,
}

/// One frame's worth of player input for [`Overlay::step`].
#[derive(Default)]
pub(crate) struct Input {
    pub(crate) mouse_x: f32,
    pub(crate) mouse_y: f32,
    pub(crate) screen_w: f32,
    pub(crate) screen_h: f32,
    pub(crate) esc: bool,
    pub(crate) click: bool,
    pub(crate) nav: Nav,
}

/// The overlay state machine: current screen, rows, and keyboard selection.
pub(crate) struct Overlay {
    screen: Screen,
    slots: Vec<SlotMeta>,
    entries: Vec<JournalEntry>,
    /// The CG gallery entries, for the gallery screen's tiles.
    gallery: Vec<GalleryItem>,
    /// Every row of the current screen, before pagination.
    full: Vec<Row>,
    rows: Vec<Row>,
    page: usize,
    /// Cells that fit on one grid page; 0 for list screens.
    capacity: usize,
    selected: Option<usize>,
    screen_w: f32,
    screen_h: f32,
}

impl Overlay {
    /// Opens on the main screen with the game's existing slots and the
    /// rollback journal it may rewind through. The viewport size is fixed
    /// at open time and sizes the grid pagination. Nothing is selected
    /// until the player presses an arrow key or hovers a row.
    #[must_use]
    pub(crate) fn new(
        slots: &[SlotMeta],
        entries: &[JournalEntry],
        screen_w: f32,
        screen_h: f32,
    ) -> Self {
        let full = main_rows();
        let rows = full.clone();
        Self {
            screen: Screen::Main,
            slots: slots.to_vec(),
            entries: entries.to_vec(),
            gallery: Vec::new(),
            full,
            rows,
            page: 0,
            capacity: 0,
            selected: None,
            screen_w,
            screen_h,
        }
    }

    /// Opens directly on `screen` instead of the main menu: the `overlay`
    /// statement uses this to land the player on the load tiles.
    #[must_use]
    pub(crate) fn new_on(
        screen: Screen,
        slots: &[SlotMeta],
        entries: &[JournalEntry],
        screen_w: f32,
        screen_h: f32,
    ) -> Self {
        let mut overlay = Self::new(slots, entries, screen_w, screen_h);
        overlay.show(screen);
        overlay
    }

    /// Opens directly on the CG gallery with `items` as its tiles: the
    /// `gallery` statement uses this, and there is no main screen behind it —
    /// Esc closes the gallery and the story resumes.
    #[must_use]
    pub(crate) fn new_gallery(items: &[GalleryItem], screen_w: f32, screen_h: f32) -> Self {
        let mut overlay = Self::new(&[], &[], screen_w, screen_h);
        overlay.gallery = items.to_vec();
        overlay.show(Screen::Gallery);
        overlay
    }

    /// The rows currently shown.
    #[must_use]
    pub(crate) fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Index of the keyboard-selected row, if any.
    #[must_use]
    pub(crate) fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Which screen is showing; the GPU backend picks list vs grid layout.
    #[must_use]
    pub(crate) fn screen(&self) -> Screen {
        self.screen
    }

    /// `(current, total)` page numbers for paginated screens, or `None`
    /// when the screen fits on a single page.
    #[must_use]
    pub(crate) fn page_info(&self) -> Option<(usize, usize)> {
        if !matches!(
            self.screen,
            Screen::Save | Screen::Load | Screen::Rollback | Screen::Gallery
        ) {
            return None;
        }
        let total = match self.screen {
            Screen::Rollback => page_count(self.full.len(), self.capacity),
            _ => grid_page_count(self.full.len(), self.capacity),
        };
        if total == 1 {
            return None;
        }
        Some((self.page.min(total - 1) + 1, total))
    }

    /// Advances the machine with one frame of player input.
    pub(crate) fn step(&mut self, input: &Input) -> Action {
        if input.esc {
            return self.escape();
        }
        let count = self.rows.len();
        match self.screen {
            Screen::Main | Screen::Rollback | Screen::ConfirmQuit => self.step_list(input, count),
            Screen::Save | Screen::Load | Screen::Gallery => self.step_grid(input, count),
        }
    }

    /// Main screen: a vertical list of fixed rows.
    fn step_list(&mut self, input: &Input, count: usize) -> Action {
        match input.nav {
            Nav::Up => {
                let previous = self
                    .selected
                    .map_or(count - 1, |index| (index + count - 1) % count);
                self.selected = Some(previous);
            }
            Nav::Down => {
                let next = self.selected.map_or(0, |index| (index + 1) % count);
                self.selected = Some(next);
            }
            Nav::Enter => {
                let hovered = row_index_at(input.mouse_y, input.screen_h, count);
                let index = self.selected.or(hovered);
                return index.map_or(Action::None, |index| self.activate(index));
            }
            Nav::None | Nav::Left | Nav::Right => {}
        }
        if input.click {
            let index = row_index_at(input.mouse_y, input.screen_h, count);
            return index.map_or(Action::None, |index| self.activate(index));
        }
        Action::None
    }

    /// Save / Load screens: a grid of cells. Up/Down step by a column,
    /// Left/Right by one cell; selection wraps in reading order. A click
    /// on the footer bar below the tiles pages instead of selecting.
    fn step_grid(&mut self, input: &Input, count: usize) -> Action {
        if input.click {
            let layout = self.footer_layout(input.screen_w, input.screen_h);
            if let Some(button) = footer::button_at(&layout, input.mouse_x, input.mouse_y) {
                self.goto_footer(button);
                return Action::None;
            }
        }
        let grid = Grid::new(count, input.screen_w, input.screen_h);
        let column_step = grid.cols().min(count);
        match input.nav {
            Nav::Up => {
                let previous = self
                    .selected
                    .map_or(count - 1, |index| (index + count - column_step) % count);
                self.selected = Some(previous);
            }
            Nav::Down => {
                let next = self
                    .selected
                    .map_or(0, |index| (index + column_step) % count);
                self.selected = Some(next);
            }
            Nav::Left => {
                let previous = self
                    .selected
                    .map_or(count - 1, |index| (index + count - 1) % count);
                self.selected = Some(previous);
            }
            Nav::Right => {
                let next = self.selected.map_or(0, |index| (index + 1) % count);
                self.selected = Some(next);
            }
            Nav::Enter => {
                let hovered = grid.index_at(input.mouse_x, input.mouse_y);
                let index = self.selected.or(hovered);
                return index.map_or(Action::None, |index| self.activate(index));
            }
            Nav::None => {}
        }
        if input.click {
            let index = grid.index_at(input.mouse_x, input.mouse_y);
            return index.map_or(Action::None, |index| self.activate(index));
        }
        Action::None
    }

    /// Activates a row directly, as a click on it would.
    pub(crate) fn click_row(&mut self, index: usize) -> Action {
        self.activate(index)
    }

    fn escape(&mut self) -> Action {
        match self.screen {
            Screen::Main | Screen::ConfirmQuit | Screen::Gallery => Action::Close,
            Screen::Save | Screen::Load | Screen::Rollback => {
                self.show(Screen::Main);
                Action::None
            }
        }
    }

    fn activate(&mut self, index: usize) -> Action {
        let Some(row) = self.rows.get(index) else {
            return Action::None;
        };
        let kind = row.kind;
        let slot = row.slot.clone();
        let entry = row.entry;
        let thumbnail = row.thumbnail.clone();
        match kind {
            RowKind::Placeholder => Action::None,
            RowKind::PagePrev => {
                self.goto_page(self.page.saturating_sub(1));
                Action::None
            }
            RowKind::PageNext => {
                self.goto_page(self.page + 1);
                Action::None
            }
            RowKind::NewSave => Action::Save(next_free_slot(&self.slots)),
            RowKind::Quit => Action::Quit,
            RowKind::Item => match self.screen {
                Screen::Main => self.open_subscreen(index),
                Screen::Save => slot.map_or(Action::None, Action::Save),
                Screen::Load => slot.map_or(Action::None, Action::Load),
                Screen::Rollback => entry.map_or(Action::None, Action::Rollback),
                Screen::ConfirmQuit => Action::Close,
                Screen::Gallery => thumbnail.map_or(Action::None, Action::View),
            },
        }
    }

    /// Main-screen rows are fixed: 0 saves, 1 loads, 2 rolls back, anything
    /// else resumes.
    fn open_subscreen(&mut self, index: usize) -> Action {
        let screen = match index {
            0 => Screen::Save,
            1 => Screen::Load,
            2 => Screen::Rollback,
            _ => return Action::Close,
        };
        self.show(screen);
        Action::None
    }

    /// Switches to `screen`, filling its rows and resetting pagination and
    /// selection. Save, Load, and Rollback open on the newest page: the
    /// newest entries are the ones a player looks for, and they must never
    /// sit off-screen. A grid opens on the page holding the newest cell —
    /// never on a page the overflow cell alone pushed there.
    fn show(&mut self, screen: Screen) {
        self.screen = screen;
        self.page = 0;
        match screen {
            Screen::Main => {
                self.full = main_rows();
                self.capacity = 0;
            }
            Screen::Save => {
                self.full = save_rows(&self.slots);
                self.capacity = page_capacity(self.screen_w, self.screen_h);
                self.page = self.newest_page();
            }
            Screen::Load => {
                self.full = load_rows(&self.slots);
                self.capacity = page_capacity(self.screen_w, self.screen_h);
                self.page = self.newest_page();
            }
            Screen::Rollback => {
                self.full = rollback_rows(&self.entries);
                self.capacity = list_capacity(self.screen_h);
                self.page = page_count(self.full.len(), self.capacity).saturating_sub(1);
            }
            Screen::ConfirmQuit => {
                self.full = confirm_rows();
                self.capacity = 0;
            }
            Screen::Gallery => {
                self.full = gallery_rows(&self.gallery);
                self.capacity = page_capacity(self.screen_w, self.screen_h);
            }
        }
        self.selected = None;
        self.rebuild();
    }

    /// The page holding the newest *save* — the cell a player looks for.
    /// The `+` cell of the save screen rides past the boundary: twelve
    /// saves fill page one exactly, so the screen opens there, and the
    /// new-slot cell alone overflows to page two.
    fn newest_page(&self) -> usize {
        let saves = self
            .full
            .iter()
            .filter(|row| row.kind == RowKind::Item)
            .count();
        saves.saturating_sub(1) / self.capacity.max(1)
    }

    fn goto_page(&mut self, page: usize) {
        self.page = page;
        self.rebuild();
        self.selected = None;
    }

    /// Jumps to the page a footer-bar button targets, clamped to the
    /// screen's page count.
    fn goto_footer(&mut self, button: footer::FooterButton) {
        let total = grid_page_count(self.full.len(), self.capacity);
        let page = self.page.min(total.saturating_sub(1));
        self.goto_page(button.target(page, total));
    }

    fn rebuild(&mut self) {
        self.rows = match self.screen {
            Screen::Save | Screen::Load | Screen::Gallery => {
                grid_page_rows(&self.full, self.page, self.capacity)
            }
            Screen::Rollback => page_rows(&self.full, self.page, self.capacity),
            Screen::Main | Screen::ConfirmQuit => self.full.clone(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Input, Nav, Overlay, Screen};
    use fabellum_runtime::journal::JournalEntry;
    use fabellum_runtime::save::SlotMeta;

    fn meta(slot: &str, label: &str) -> SlotMeta {
        SlotMeta {
            slot: slot.to_string(),
            label: label.to_string(),
            saved_at: None,
            thumbnail: None,
        }
    }

    fn numbered_slots(count: usize) -> Vec<SlotMeta> {
        (1..=count)
            .map(|number| meta(&number.to_string(), "start"))
            .collect()
    }

    // List rows center in 600px: three rows start at y = 210, each 60px tall.
    fn input(mouse_y: f32) -> Input {
        Input {
            mouse_y,
            screen_h: 600.0,
            screen_w: 960.0,
            ..Input::default()
        }
    }

    fn click(y: f32) -> Input {
        Input {
            click: true,
            ..input(y)
        }
    }

    fn click_xy(x: f32, y: f32) -> Input {
        Input {
            click: true,
            mouse_x: x,
            ..input(y)
        }
    }

    fn input_xy(x: f32, y: f32) -> Input {
        Input {
            mouse_x: x,
            ..input(y)
        }
    }

    fn nav(direction: Nav) -> Input {
        Input {
            nav: direction,
            ..input(0.0)
        }
    }

    fn esc() -> Input {
        Input {
            esc: true,
            ..input(0.0)
        }
    }

    fn texts(rows: &[super::Row]) -> Vec<String> {
        rows.iter().map(|row| row.text.clone()).collect()
    }

    #[test]
    fn the_main_screen_offers_save_load_rollback_and_resume() {
        let overlay = Overlay::new(&[], &[], 960.0, 600.0);
        assert_eq!(
            texts(overlay.rows()),
            ["Save", "Load", "Rollback", "Resume"]
        );
        assert!(
            overlay
                .rows()
                .iter()
                .all(|row| row.slot.is_none() && row.entry.is_none())
        );
    }

    #[test]
    fn esc_on_the_main_screen_closes_the_overlay() {
        let mut overlay = Overlay::new(&[], &[], 960.0, 600.0);
        assert_eq!(overlay.step(&esc()), Action::Close);
    }

    #[test]
    fn nothing_is_selected_when_the_overlay_opens() {
        let overlay = Overlay::new(&[], &[], 960.0, 600.0);
        assert_eq!(overlay.selected(), None);
    }

    #[test]
    fn arrows_move_the_selection_and_enter_activates() {
        let mut overlay = Overlay::new(&[], &[], 960.0, 600.0);
        assert_eq!(overlay.selected(), None);
        overlay.step(&nav(Nav::Down));
        overlay.step(&nav(Nav::Down));
        assert_eq!(overlay.selected(), Some(1));
        // Row 1 is "Load": Enter opens the load screen, whose only row with
        // no saves is the placeholder; the selection resets on the new screen.
        let action = overlay.step(&nav(Nav::Enter));
        assert_eq!(action, Action::None);
        assert_eq!(texts(overlay.rows()), ["No saves yet"]);
        assert_eq!(overlay.selected(), None);
    }

    #[test]
    fn enter_activates_the_hovered_row_when_nothing_is_selected() {
        let mut overlay = Overlay::new(&[], &[], 960.0, 600.0);
        // Row 3 ("Resume") spans y = 360..420 with rows centered in 600px.
        let action = overlay.step(&Input {
            nav: Nav::Enter,
            ..input(400.0)
        });
        assert_eq!(action, Action::Close);
    }

    #[test]
    fn up_wraps_the_selection_to_the_last_row() {
        let mut overlay = Overlay::new(&[], &[], 960.0, 600.0);
        overlay.step(&nav(Nav::Up));
        assert_eq!(overlay.selected(), Some(3));
        overlay.step(&nav(Nav::Up));
        assert_eq!(overlay.selected(), Some(2));
    }

    #[test]
    fn clicks_outside_the_band_do_nothing() {
        let mut overlay = Overlay::new(&[], &[], 960.0, 600.0);
        assert_eq!(overlay.step(&click(100.0)), Action::None);
        assert_eq!(overlay.step(&click(500.0)), Action::None);
        assert_eq!(
            texts(overlay.rows()),
            ["Save", "Load", "Rollback", "Resume"]
        );
    }

    // --- Save screen: filled slots plus the new-slot cell ---

    #[test]
    fn clicking_save_opens_the_save_screen() {
        let mut overlay = Overlay::new(&[], &[], 960.0, 600.0);
        let action = overlay.step(&click(220.0));
        assert_eq!(action, Action::None);
        // Empty slots stay hidden: only the new-slot cell shows.
        assert_eq!(texts(overlay.rows()), ["+"]);
    }

    #[test]
    fn the_save_screen_hides_empty_slots() {
        let slots = vec![
            meta("3", "start"),
            meta("auto", "start"),
            meta("11", "start"),
        ];
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(220.0));
        // Untimed slots keep their listing order; the new-slot cell closes.
        assert_eq!(texts(overlay.rows()), ["3", "auto", "11", "+"]);
    }

    #[test]
    fn the_new_slot_cell_saves_to_the_first_free_number() {
        let mut overlay = Overlay::new(&[], &[], 960.0, 600.0);
        overlay.step(&click(220.0));
        // The single "+" cell centers at (380, 235)–(580, 365).
        let action = overlay.step(&click_xy(480.0, 300.0));
        assert_eq!(action, Action::Save("1".to_string()));
    }

    #[test]
    fn dense_slot_names_use_only_canonical_numbers() {
        let mut slots = numbered_slots(3000);
        slots.reverse();
        slots.extend(
            ["03001", "+3001", "auto", "2", "0", "9999999999999999999999"].map(|s| meta(s, "")),
        );
        assert_eq!(super::next_free_slot(&slots), "3001");
        slots.retain(|meta| meta.slot != "789");
        assert_eq!(super::next_free_slot(&slots), "789");
    }

    #[test]
    fn the_new_slot_cell_skips_taken_numbers() {
        let slots = vec![meta("1", "start"), meta("2", "start")];
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(220.0));
        // Cells: "1" and "2", then "+" last at right = 696; the first free
        // number is 3, and clicking a filled cell still overwrites that slot.
        assert_eq!(
            overlay.step(&click_xy(696.0, 300.0)),
            Action::Save("3".to_string())
        );
        assert_eq!(
            overlay.step(&click_xy(264.0, 300.0)),
            Action::Save("1".to_string())
        );
    }

    #[test]
    fn save_cells_carry_dates_and_thumbnails_for_existing_slots() {
        let mut existing = meta("3", "start");
        existing.saved_at = Some(1_767_225_600);
        existing.thumbnail = Some("saves/3.png".to_string());
        let mut overlay = Overlay::new(&[existing], &[], 960.0, 600.0);
        overlay.step(&click(220.0));
        let rows = overlay.rows();
        assert_eq!(texts(rows), ["3", "+"]);
        assert_eq!(rows[0].subtitle.as_deref(), Some("2026-01-01 00:00"));
        assert_eq!(rows[0].thumbnail.as_deref(), Some("saves/3.png"));
        assert_eq!(rows[1].subtitle, None);
        assert_eq!(rows[1].thumbnail, None);
    }

    #[test]
    fn save_tiles_run_oldest_first_with_the_new_slot_last() {
        let mut older = meta("1", "start");
        older.saved_at = Some(100);
        let mut newer = meta("2", "start");
        newer.saved_at = Some(300);
        let untimed = meta("3", "start");
        // Listing order is by slot name; display order is by save time, with
        // untimed slots first and the new-slot cell closing the grid.
        let slots = vec![newer, untimed, older];
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(220.0));
        assert_eq!(texts(overlay.rows()), ["3", "1", "2", "+"]);
    }

    #[test]
    fn load_tiles_run_oldest_first() {
        let mut older = meta("1", "start");
        older.saved_at = Some(300);
        let mut newer = meta("2", "start");
        newer.saved_at = Some(100);
        let slots = vec![older, newer];
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(280.0));
        assert_eq!(texts(overlay.rows()), ["2", "1"]);
    }

    #[test]
    fn the_save_screen_opens_on_the_latest_page() {
        let slots = numbered_slots(13);
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(220.0));
        // The newest saves live on the last page, so that is where it opens.
        // Pages hold full capacity (12): slots 13 and the "+" cell sit on it.
        assert_eq!(overlay.page_info(), Some((2, 2)));
        assert_eq!(texts(overlay.rows()), ["13", "+"]);
    }

    #[test]
    fn the_load_screen_opens_on_the_latest_page() {
        let slots = numbered_slots(13);
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(280.0));
        assert_eq!(overlay.page_info(), Some((2, 2)));
        assert_eq!(texts(overlay.rows()), ["13"]);
    }

    #[test]
    fn twelve_saves_fit_on_the_first_page() {
        // The reported bug: twelve saves plus the new-slot cell overflowed
        // the page and save 11 hid on a second page. Grid pages now hold
        // full capacity, so page 1 keeps all twelve saves; the footer bar
        // below the tiles carries the pagination.
        let slots = numbered_slots(12);
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(220.0));
        assert_eq!(overlay.page_info(), Some((1, 2)));
        let rows = texts(overlay.rows());
        assert_eq!(rows.len(), 12);
        assert_eq!(rows[10], "11");
        assert_eq!(rows[11], "12");
        // Next sits right of the centered counter: the second page holds
        // the new-slot cell alone.
        assert_eq!(overlay.step(&click_xy(548.0, 575.0)), Action::None);
        assert_eq!(overlay.page_info(), Some((2, 2)));
        assert_eq!(texts(overlay.rows()), ["+"]);
    }

    #[test]
    fn esc_returns_from_the_save_screen_to_main() {
        let mut overlay = Overlay::new(&[], &[], 960.0, 600.0);
        overlay.step(&click(220.0));
        let action = overlay.step(&esc());
        assert_eq!(action, Action::None);
        assert_eq!(
            texts(overlay.rows()),
            ["Save", "Load", "Rollback", "Resume"]
        );
        assert_eq!(overlay.selected(), None);
    }

    // --- Grid pagination: capacity 12 (4 cols × 3 rows), 10 slots per page ---

    #[test]
    fn the_save_screen_paginates_when_slots_overflow() {
        let slots = numbered_slots(13);
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(220.0));
        // 14 cells (13 slots plus the new-slot cell) span two full pages
        // of twelve — and the screen opens on the last one, where the
        // newest slots live.
        assert_eq!(overlay.page_info(), Some((2, 2)));
        assert_eq!(texts(overlay.rows()), ["13", "+"]);
        // The footer's Prev button sits left of the centered page counter
        // and returns to the first page.
        assert_eq!(overlay.step(&click_xy(412.0, 575.0)), Action::None);
        assert_eq!(overlay.page_info(), Some((1, 2)));
        let first = texts(overlay.rows());
        assert_eq!(first.len(), 12);
        assert_eq!(first[0], "1");
        assert_eq!(first[11], "12");
    }

    #[test]
    fn a_full_grid_pages_without_losing_slots() {
        let slots = numbered_slots(21);
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(220.0));
        // 22 cells span two full pages of twelve; the screen opens on the
        // page holding the newest save.
        assert_eq!(overlay.page_info(), Some((2, 2)));
        let mut seen = texts(overlay.rows());
        assert_eq!(seen.len(), 10);
        // The footer's Prev button returns to the first page, and every
        // slot is reachable exactly once across the pages.
        assert_eq!(overlay.step(&click_xy(412.0, 575.0)), Action::None);
        assert_eq!(overlay.page_info(), Some((1, 2)));
        seen.extend(texts(overlay.rows()));
        let expected: Vec<String> = (13..=21)
            .map(|number| number.to_string())
            .chain(std::iter::once("+".to_string()))
            .chain((1..=12).map(|number| number.to_string()))
            .collect();
        assert_eq!(seen, expected);
    }

    // --- Load screen: filled slots only ---

    #[test]
    fn the_load_screen_lists_existing_slots() {
        let slots = vec![meta("1", "start"), meta("2", "two")];
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(280.0));
        assert_eq!(texts(overlay.rows()), ["1", "2"]);
        // Two cells center as one row: block 416px wide at left = 272, top = 235.
        let action = overlay.step(&click_xy(372.0, 300.0));
        assert_eq!(action, Action::Load("1".to_string()));
    }

    #[test]
    fn the_load_screen_hides_the_new_slot_cell() {
        let slots = vec![meta("1", "start")];
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(280.0));
        assert_eq!(texts(overlay.rows()), ["1"]);
    }

    #[test]
    fn an_empty_load_screen_offers_a_placeholder_row() {
        let mut overlay = Overlay::new(&[], &[], 960.0, 600.0);
        overlay.step(&click(280.0));
        assert_eq!(overlay.rows().len(), 1);
        assert_eq!(overlay.rows()[0].text, "No saves yet");
        assert!(overlay.rows()[0].slot.is_none());
        // The single placeholder cell centers at (380, 235)–(580, 365);
        // clicking it is inert.
        assert_eq!(overlay.step(&click_xy(480.0, 300.0)), Action::None);
    }

    #[test]
    fn load_cells_carry_dates_and_thumbnails() {
        let mut existing = meta("1", "start");
        existing.saved_at = Some(1_767_292_860);
        existing.thumbnail = Some("saves/1.png".to_string());
        let mut overlay = Overlay::new(&[existing], &[], 960.0, 600.0);
        overlay.step(&click(280.0));
        let rows = overlay.rows();
        assert_eq!(rows[0].subtitle.as_deref(), Some("2026-01-01 18:41"));
        assert_eq!(rows[0].thumbnail.as_deref(), Some("saves/1.png"));
    }

    #[test]
    fn the_load_screen_paginates_when_slots_overflow() {
        let slots = numbered_slots(13);
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(280.0));
        // 13 slots span two full pages of twelve — and the screen opens on
        // the last one.
        assert_eq!(overlay.page_info(), Some((2, 2)));
        assert_eq!(texts(overlay.rows()), ["13"]);
        // The footer's Prev button returns to the first page.
        assert_eq!(overlay.step(&click_xy(412.0, 575.0)), Action::None);
        assert_eq!(overlay.page_info(), Some((1, 2)));
        let first = texts(overlay.rows());
        assert_eq!(first.len(), 12);
        assert_eq!(first[11], "12");
    }

    #[test]
    fn a_single_page_grid_shows_no_counter() {
        let slots = numbered_slots(3);
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(280.0));
        assert_eq!(texts(overlay.rows()), ["1", "2", "3"]);
        assert_eq!(overlay.page_info(), None);
        // No pages, no footer bar either.
        assert!(
            overlay.footer_buttons().is_empty(),
            "the footer bar must stay hidden"
        );
    }

    // --- Footer navigation bar (grids page below their tiles) ---

    #[test]
    fn the_footer_lists_only_the_jumps_that_move() {
        // 60 cells (59 slots plus "+") span five pages; the screen opens
        // on the newest one. From page 5 the bar offers First, the
        // midpoint to the first page, and Prev — the midpoint never
        // repeats an endpoint it would land on anyway.
        let mut overlay = Overlay::new(&numbered_slots(59), &[], 960.0, 600.0);
        overlay.step(&click(220.0));
        assert_eq!(overlay.page_info(), Some((5, 5)));
        assert_eq!(
            overlay.footer_buttons(),
            [
                super::footer::FooterButton::First,
                super::footer::FooterButton::MidToFirst,
                super::footer::FooterButton::Prev
            ]
        );
        // MidToFirst halves the distance: page 3 of 5, whose bar drops the
        // redundant midpoints and keeps First, Prev, Next, Last.
        assert_eq!(overlay.step(&click_xy(348.0, 575.0)), Action::None);
        assert_eq!(overlay.page_info(), Some((3, 5)));
        assert_eq!(
            overlay.footer_buttons(),
            [
                super::footer::FooterButton::First,
                super::footer::FooterButton::Prev,
                super::footer::FooterButton::Next,
                super::footer::FooterButton::Last
            ]
        );
        // First jumps to page 1, whose bar offers Next, MidToLast, Last.
        assert_eq!(overlay.step(&click_xy(284.0, 575.0)), Action::None);
        assert_eq!(overlay.page_info(), Some((1, 5)));
        assert_eq!(
            overlay.footer_buttons(),
            [
                super::footer::FooterButton::Next,
                super::footer::FooterButton::MidToLast,
                super::footer::FooterButton::Last
            ]
        );
        // MidToLast halves toward the last page: page 3 again…
        assert_eq!(overlay.step(&click_xy(612.0, 575.0)), Action::None);
        assert_eq!(overlay.page_info(), Some((3, 5)));
        // …and Last jumps straight to page 5.
        assert_eq!(overlay.step(&click_xy(676.0, 575.0)), Action::None);
        assert_eq!(overlay.page_info(), Some((5, 5)));
        // From page 3, First reaches page 1 — not the far end.
        assert_eq!(overlay.step(&click_xy(284.0, 575.0)), Action::None);
        assert_eq!(overlay.page_info(), Some((1, 5)));
        // Next walks one page at a time: page 2 of 5.
        assert_eq!(overlay.step(&click_xy(548.0, 575.0)), Action::None);
        assert_eq!(overlay.page_info(), Some((2, 5)));
        // On an even page the midpoint is redundant (it would repeat
        // Prev's neighbor), so page 2's bar is just First, Prev, Next,
        // Last — and Prev walks back to page 1.
        assert_eq!(
            overlay.footer_buttons(),
            [
                super::footer::FooterButton::First,
                super::footer::FooterButton::Prev,
                super::footer::FooterButton::Next,
                super::footer::FooterButton::Last
            ]
        );
        assert_eq!(overlay.step(&click_xy(412.0, 575.0)), Action::None);
        assert_eq!(overlay.page_info(), Some((1, 5)));
    }

    #[test]
    fn the_footer_only_serves_grid_screens() {
        // The rollback list pages inside its rows — its nav buttons live
        // in the list itself, not in a footer bar.
        let entries: Vec<JournalEntry> = (0..15)
            .map(|index| JournalEntry::narrator(&format!("Line {index}.")))
            .collect();
        let mut overlay = Overlay::new(&[], &entries, 960.0, 600.0);
        overlay.step(&click(320.0));
        assert!(
            overlay.footer_buttons().is_empty(),
            "the footer bar must stay hidden"
        );
        // So does the main screen, and a grid that fits one page.
        let mut overlay = Overlay::new(&numbered_slots(3), &[], 960.0, 600.0);
        assert!(
            overlay.footer_buttons().is_empty(),
            "the footer bar must stay hidden"
        );
        overlay.step(&click(220.0));
        assert!(
            overlay.footer_buttons().is_empty(),
            "the footer bar must stay hidden"
        );
    }

    // --- Opening directly on a screen (the `overlay` statement) ---

    #[test]
    fn new_on_opens_the_load_screen_directly() {
        let slots = vec![meta("1", "start"), meta("2", "two")];
        let overlay = Overlay::new_on(Screen::Load, &slots, &[], 960.0, 600.0);
        assert_eq!(overlay.screen(), Screen::Load);
        // The load screen shows filled slots only — no "+" cell.
        assert_eq!(texts(overlay.rows()), ["1", "2"]);
    }

    #[test]
    fn clicking_a_tile_on_the_open_load_screen_loads_it() {
        let slots = vec![meta("1", "start")];
        let mut overlay = Overlay::new_on(Screen::Load, &slots, &[], 960.0, 600.0);
        // The single cell centers at (380, 235)–(580, 365).
        assert_eq!(
            overlay.step(&click_xy(480.0, 300.0)),
            Action::Load("1".to_string())
        );
    }

    #[test]
    fn esc_from_the_open_load_screen_returns_to_main() {
        let slots = vec![meta("1", "start")];
        let mut overlay = Overlay::new_on(Screen::Load, &slots, &[], 960.0, 600.0);
        assert_eq!(overlay.step(&esc()), Action::None);
        assert_eq!(
            texts(overlay.rows()),
            ["Save", "Load", "Rollback", "Resume"]
        );
        assert_eq!(overlay.screen(), Screen::Main);
    }

    #[test]
    fn new_on_opens_the_save_screen_with_its_new_slot_cell() {
        let overlay = Overlay::new_on(Screen::Save, &[], &[], 960.0, 600.0);
        assert_eq!(overlay.screen(), Screen::Save);
        assert_eq!(texts(overlay.rows()), ["+"]);
    }

    // --- Confirm-quit dialog (main-menu mode) ---

    #[test]
    fn the_confirm_quit_screen_asks_before_quitting() {
        let overlay = Overlay::new_on(Screen::ConfirmQuit, &[], &[], 960.0, 600.0);
        assert_eq!(overlay.screen(), Screen::ConfirmQuit);
        assert_eq!(texts(overlay.rows()), ["Quit the game?", "Yes", "No"]);
    }

    #[test]
    fn clicking_yes_on_the_confirm_quit_screen_quits() {
        let mut overlay = Overlay::new_on(Screen::ConfirmQuit, &[], &[], 960.0, 600.0);
        // Three centered rows: prompt 210–270, "Yes" 270–330, "No" 330–390.
        assert_eq!(overlay.step(&click(300.0)), Action::Quit);
    }

    #[test]
    fn clicking_no_or_pressing_esc_closes_the_confirm_quit_screen() {
        let mut overlay = Overlay::new_on(Screen::ConfirmQuit, &[], &[], 960.0, 600.0);
        assert_eq!(overlay.step(&click(360.0)), Action::Close);
        let mut overlay = Overlay::new_on(Screen::ConfirmQuit, &[], &[], 960.0, 600.0);
        assert_eq!(overlay.step(&esc()), Action::Close);
    }

    #[test]
    fn arrows_select_yes_and_enter_quits() {
        let mut overlay = Overlay::new_on(Screen::ConfirmQuit, &[], &[], 960.0, 600.0);
        assert_eq!(overlay.step(&nav(Nav::Down)), Action::None);
        assert_eq!(overlay.step(&nav(Nav::Down)), Action::None);
        assert_eq!(overlay.step(&nav(Nav::Enter)), Action::Quit);
    }

    #[test]
    fn the_confirm_quit_screen_has_no_page_counter() {
        let overlay = Overlay::new_on(Screen::ConfirmQuit, &[], &[], 960.0, 600.0);
        assert_eq!(overlay.page_info(), None);
    }

    // --- Grid keyboard navigation ---

    #[test]
    fn grid_arrows_move_by_column_and_wrap() {
        let slots = numbered_slots(6);
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(220.0));
        // Seven rows ("+" plus six slots), four columns.
        overlay.step(&nav(Nav::Down));
        assert_eq!(overlay.selected(), Some(0));
        overlay.step(&nav(Nav::Down));
        assert_eq!(overlay.selected(), Some(4));
        overlay.step(&nav(Nav::Down));
        assert_eq!(overlay.selected(), Some(1));
        overlay.step(&nav(Nav::Down));
        assert_eq!(overlay.selected(), Some(5));
        overlay.step(&nav(Nav::Down));
        assert_eq!(overlay.selected(), Some(2));
        overlay.step(&nav(Nav::Right));
        assert_eq!(overlay.selected(), Some(3));
        overlay.step(&nav(Nav::Left));
        assert_eq!(overlay.selected(), Some(2));
        overlay.step(&nav(Nav::Up));
        assert_eq!(overlay.selected(), Some(5));
    }

    #[test]
    fn grid_enter_activates_the_selected_cell() {
        let slots = vec![meta("1", "start"), meta("2", "start")];
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(220.0));
        // Rows: "1", "2", "+". Down selects "1", Right moves onto "2".
        overlay.step(&nav(Nav::Down));
        overlay.step(&nav(Nav::Right));
        let action = overlay.step(&nav(Nav::Enter));
        assert_eq!(action, Action::Save("2".to_string()));
    }

    #[test]
    fn grid_hover_with_enter_activates_the_cell() {
        let slots = numbered_slots(5);
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(220.0));
        // Six rows: slots 1–5, then "+" last. The new-slot cell (row 1,
        // column 1) centers at (372, 373).
        let action = overlay.step(&Input {
            nav: Nav::Enter,
            ..input_xy(372.0, 373.0)
        });
        assert_eq!(action, Action::Save("6".to_string()));
    }

    #[test]
    fn grid_clicks_on_gaps_and_edges_do_nothing() {
        let slots = vec![meta("1", "start"), meta("2", "start")];
        let mut overlay = Overlay::new(&slots, &[], 960.0, 600.0);
        overlay.step(&click(220.0));
        // Cells start at x = 164, y = 235; the gap between cells 0 and 1,
        // the window edge, and the area below the grid are dead space.
        assert_eq!(overlay.step(&click_xy(372.0, 300.0)), Action::None);
        assert_eq!(overlay.step(&click_xy(10.0, 10.0)), Action::None);
        assert_eq!(overlay.step(&click_xy(264.0, 373.0)), Action::None);
    }

    // --- Rollback screen ---

    #[test]
    fn the_rollback_screen_lists_journal_entries() {
        let mut overlay = Overlay::new(
            &[],
            &[
                JournalEntry::narrator("Once upon a time."),
                JournalEntry::say("mei", "Hello."),
            ],
            960.0,
            600.0,
        );
        // Row 2 of the main screen ("Rollback") spans y = 300..360.
        let action = overlay.step(&click(320.0));
        assert_eq!(action, Action::None);
        assert_eq!(overlay.screen(), Screen::Rollback);
        assert_eq!(texts(overlay.rows()), ["Once upon a time.", "mei: Hello."]);
    }

    #[test]
    fn clicking_a_rollback_row_rewinds_to_that_entry() {
        let mut overlay = Overlay::new(
            &[],
            &[
                JournalEntry::narrator("One."),
                JournalEntry::pause(),
                JournalEntry::say("mei", "Two."),
            ],
            960.0,
            600.0,
        );
        overlay.step(&click(320.0));
        // Three rows center in 600px: the band starts at y = 210, so y = 280
        // hits row 1, the pause.
        assert_eq!(overlay.step(&click(280.0)), Action::Rollback(1));
    }

    #[test]
    fn esc_from_the_rollback_screen_returns_to_main() {
        let mut overlay = Overlay::new(&[], &[JournalEntry::narrator("One.")], 960.0, 600.0);
        overlay.step(&click(320.0));
        let action = overlay.step(&esc());
        assert_eq!(action, Action::None);
        assert_eq!(overlay.screen(), Screen::Main);
        assert_eq!(
            texts(overlay.rows()),
            ["Save", "Load", "Rollback", "Resume"]
        );
        assert_eq!(overlay.selected(), None);
    }

    #[test]
    fn an_empty_rollback_screen_offers_a_placeholder_row() {
        let mut overlay = Overlay::new(&[], &[], 960.0, 600.0);
        overlay.step(&click(320.0));
        assert_eq!(overlay.rows().len(), 1);
        assert_eq!(overlay.rows()[0].text, "Nothing to roll back to");
        assert!(overlay.rows()[0].entry.is_none());
        // The single placeholder row centers at y = 270..330; clicking it is
        // inert.
        assert_eq!(overlay.step(&click(300.0)), Action::None);
    }

    #[test]
    fn a_long_rollback_list_opens_on_the_latest_page() {
        let entries: Vec<JournalEntry> = (0..15)
            .map(|index| JournalEntry::narrator(&format!("Line {index}.")))
            .collect();
        let mut overlay = Overlay::new(&[], &entries, 960.0, 600.0);
        overlay.step(&click(320.0));
        // 600px fits nine rows, two of which the nav cells reserve: seven
        // entries per page, so 15 entries span three pages — and the overlay
        // opens on the last one, where the newest entries live.
        assert_eq!(overlay.page_info(), Some((3, 3)));
        assert_eq!(texts(overlay.rows()), ["Line 14.", "< Prev"]);
        // Keyboard navigation works inside the visible window: Down selects
        // the newest entry and Enter rewinds to it.
        overlay.step(&nav(Nav::Down));
        assert_eq!(overlay.selected(), Some(0));
        assert_eq!(overlay.step(&nav(Nav::Enter)), Action::Rollback(14));
    }

    #[test]
    fn rollback_pages_walk_back_and_forward() {
        let entries: Vec<JournalEntry> = (0..15)
            .map(|index| JournalEntry::narrator(&format!("Line {index}.")))
            .collect();
        let mut overlay = Overlay::new(&[], &entries, 960.0, 600.0);
        overlay.step(&click(320.0));
        // Last page: two rows center in 600px, so "< Prev" spans 300..360.
        overlay.step(&click(320.0));
        assert_eq!(overlay.page_info(), Some((2, 3)));
        // Middle page: nine rows start at y = 30; "< Prev" spans 450..510.
        assert_eq!(overlay.rows().len(), 9);
        overlay.step(&click(480.0));
        assert_eq!(overlay.page_info(), Some((1, 3)));
        // First page: eight rows start at y = 60; "Next >" spans 480..540.
        assert_eq!(overlay.rows().len(), 8);
        overlay.step(&click(510.0));
        assert_eq!(overlay.page_info(), Some((2, 3)));
    }

    #[test]
    fn the_rollback_list_pages_only_past_one_page() {
        let nine: Vec<JournalEntry> = (0..9)
            .map(|index| JournalEntry::narrator(&format!("Line {index}.")))
            .collect();
        let mut overlay = Overlay::new(&[], &nine, 960.0, 600.0);
        overlay.step(&click(320.0));
        // Nine entries exactly fill one page: no nav rows, no counter.
        assert_eq!(overlay.page_info(), None);
        assert_eq!(overlay.rows().len(), 9);
        // A tenth entry spills onto a second page.
        let ten: Vec<JournalEntry> = (0..10)
            .map(|index| JournalEntry::narrator(&format!("Line {index}.")))
            .collect();
        let mut overlay = Overlay::new(&[], &ten, 960.0, 600.0);
        overlay.step(&click(320.0));
        assert_eq!(overlay.page_info(), Some((2, 2)));
        assert_eq!(
            texts(overlay.rows()),
            ["Line 7.", "Line 8.", "Line 9.", "< Prev"]
        );
    }

    // --- Gallery screen (the `gallery` statement) ---

    fn gallery_item(
        title: &str,
        path: &str,
        unlocked: bool,
    ) -> fabellum_runtime::render::GalleryItem {
        fabellum_runtime::render::GalleryItem {
            title: (*title).to_string(),
            path: (*path).to_string(),
            unlocked,
        }
    }

    #[test]
    fn the_gallery_screen_shows_every_cg_as_a_tile() {
        let items = vec![
            gallery_item("street", "art/street.png", true),
            gallery_item("office", "art/office.png", false),
        ];
        let overlay = Overlay::new_gallery(&items, 960.0, 600.0);
        assert_eq!(overlay.screen(), Screen::Gallery);
        assert_eq!(texts(overlay.rows()), ["street", "office"]);
        let rows = overlay.rows();
        // Unlocked tiles carry their artwork; locked ones show nothing.
        assert_eq!(rows[0].thumbnail.as_deref(), Some("art/street.png"));
        assert_eq!(rows[1].thumbnail, None);
    }

    #[test]
    fn clicking_an_unlocked_tile_views_the_cg() {
        let items = vec![gallery_item("street", "art/street.png", true)];
        let mut overlay = Overlay::new_gallery(&items, 960.0, 600.0);
        // The single cell centers at (380, 235)–(580, 365).
        assert_eq!(
            overlay.step(&click_xy(480.0, 300.0)),
            Action::View("art/street.png".to_string())
        );
    }

    #[test]
    fn clicking_a_locked_tile_is_inert() {
        let items = vec![gallery_item("street", "art/street.png", false)];
        let mut overlay = Overlay::new_gallery(&items, 960.0, 600.0);
        assert_eq!(overlay.step(&click_xy(480.0, 300.0)), Action::None);
    }

    #[test]
    fn esc_from_the_gallery_closes_it() {
        let items = vec![gallery_item("street", "art/street.png", true)];
        let mut overlay = Overlay::new_gallery(&items, 960.0, 600.0);
        assert_eq!(overlay.step(&esc()), Action::Close);
    }

    #[test]
    fn an_empty_gallery_offers_a_placeholder_row() {
        let mut overlay = Overlay::new_gallery(&[], 960.0, 600.0);
        assert_eq!(overlay.rows().len(), 1);
        assert_eq!(overlay.rows()[0].text, "No artwork yet");
        // The single placeholder cell centers at (380, 235)–(580, 365);
        // clicking it is inert.
        assert_eq!(overlay.step(&click_xy(480.0, 300.0)), Action::None);
    }

    #[test]
    fn the_gallery_pages_when_tiles_overflow() {
        let items: Vec<_> = (0..13)
            .map(|index| gallery_item(&format!("cg {index}"), &format!("art/{index}.png"), true))
            .collect();
        let mut overlay = Overlay::new_gallery(&items, 960.0, 600.0);
        // Thirteen tiles span two full pages of twelve; the gallery opens
        // on the first.
        assert_eq!(overlay.page_info(), Some((1, 2)));
        assert_eq!(texts(overlay.rows()).len(), 12);
        // The footer's Next button — right of the centered counter —
        // reaches the overflow tile.
        assert_eq!(overlay.step(&click_xy(548.0, 575.0)), Action::None);
        assert_eq!(overlay.page_info(), Some((2, 2)));
        assert_eq!(texts(overlay.rows()), ["cg 12"]);
    }

    #[test]
    fn rollback_rows_carry_their_journal_index() {
        let mut overlay = Overlay::new(
            &[],
            &[
                JournalEntry::narrator("One."),
                JournalEntry::menu("Go. / Stay."),
            ],
            960.0,
            600.0,
        );
        overlay.step(&click(320.0));
        let rows = overlay.rows();
        assert_eq!(rows[0].entry, Some(0));
        assert_eq!(rows[1].entry, Some(1));
        assert_eq!(rows[1].text, "Go. / Stay.");
    }
}
