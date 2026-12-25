// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The save/load overlay: a pure state machine over screens and rows.
//!
//! The overlay has four screens — Main (Save / Load / Rollback / Resume),
//! Save (slot grid), Load (existing slots grid), Rollback (journal list) —
//! and turns player input into [`Action`]s the GPU backend applies. Keeping
//! the machine pure lets the whole flow be tested without a graphics context.

use fabellum_runtime::journal::{JournalEntry, JournalKind};
use fabellum_runtime::save::SlotMeta;

use crate::grid::{Grid, format_saved_at};
use crate::menu::row_index_at;

/// Which screen the overlay shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    /// Save / Load / Rollback / Resume.
    Main,
    /// Fixed slots 1–10 plus any existing slot beyond them.
    Save,
    /// Existing slots only.
    Load,
    /// Journal entries to rewind to (spec §4.15).
    Rollback,
}

/// One clickable row or grid cell; navigation rows carry no `slot` or
/// `entry`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) text: String,
    pub(crate) slot: Option<String>,
    /// Journal index this row rewinds to, for rollback rows.
    pub(crate) entry: Option<usize>,
    /// Formatted save date, for grid cells of existing slots.
    pub(crate) subtitle: Option<String>,
    /// Thumbnail image path, for grid cells of existing slots.
    pub(crate) thumbnail: Option<String>,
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
    /// Rewind to journal entry `index`; the story replays from the start.
    Rollback(usize),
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
    rows: Vec<Row>,
    selected: Option<usize>,
}

impl Overlay {
    /// Opens on the main screen with the game's existing slots and the
    /// rollback journal it may rewind through. Nothing is selected until
    /// the player presses an arrow key or hovers a row.
    #[must_use]
    pub(crate) fn new(slots: &[SlotMeta], entries: &[JournalEntry]) -> Self {
        Self {
            screen: Screen::Main,
            slots: slots.to_vec(),
            entries: entries.to_vec(),
            rows: main_rows(),
            selected: None,
        }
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

    /// Advances the machine with one frame of player input.
    pub(crate) fn step(&mut self, input: &Input) -> Action {
        if input.esc {
            return self.escape();
        }
        let count = self.rows.len();
        match self.screen {
            Screen::Main | Screen::Rollback => self.step_list(input, count),
            Screen::Save | Screen::Load => self.step_grid(input, count),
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
    /// Left/Right by one cell; selection wraps in reading order.
    fn step_grid(&mut self, input: &Input, count: usize) -> Action {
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
            Screen::Main => Action::Close,
            Screen::Save | Screen::Load | Screen::Rollback => {
                self.screen = Screen::Main;
                self.rows = main_rows();
                self.selected = None;
                Action::None
            }
        }
    }

    fn activate(&mut self, index: usize) -> Action {
        let Some(row) = self.rows.get(index) else {
            return Action::None;
        };
        match self.screen {
            Screen::Main => self.open_subscreen(index),
            Screen::Save => row.slot.clone().map_or(Action::None, Action::Save),
            Screen::Load => row.slot.clone().map_or(Action::None, Action::Load),
            Screen::Rollback => row.entry.map_or(Action::None, Action::Rollback),
        }
    }

    /// Main-screen rows are fixed: 0 saves, 1 loads, 2 rolls back, anything
    /// else resumes.
    fn open_subscreen(&mut self, index: usize) -> Action {
        match index {
            0 => {
                self.screen = Screen::Save;
                self.rows = save_rows(&self.slots);
            }
            1 => {
                self.screen = Screen::Load;
                self.rows = load_rows(&self.slots);
            }
            2 => {
                self.screen = Screen::Rollback;
                self.rows = rollback_rows(&self.entries);
            }
            _ => return Action::Close,
        }
        self.selected = None;
        Action::None
    }
}

fn main_rows() -> Vec<Row> {
    ["Save", "Load", "Rollback", "Resume"]
        .iter()
        .map(|text| Row {
            text: (*text).to_string(),
            slot: None,
            entry: None,
            subtitle: None,
            thumbnail: None,
        })
        .collect()
}

/// Fixed slots 1–10 (with date and thumbnail when they exist), plus any
/// existing slot not among them.
fn save_rows(slots: &[SlotMeta]) -> Vec<Row> {
    let mut rows: Vec<Row> = (1..=10)
        .map(|number| {
            let slot = number.to_string();
            let found = slots.iter().find(|meta| meta.slot == slot);
            Row {
                text: slot.clone(),
                slot: Some(slot),
                entry: None,
                subtitle: found.and_then(|meta| meta.saved_at).map(format_saved_at),
                thumbnail: found.and_then(|meta| meta.thumbnail.clone()),
            }
        })
        .collect();
    for meta in slots {
        let known = rows
            .iter()
            .any(|row| row.slot.as_deref() == Some(meta.slot.as_str()));
        if !known {
            rows.push(Row {
                text: meta.slot.clone(),
                slot: Some(meta.slot.clone()),
                entry: None,
                subtitle: meta.saved_at.map(format_saved_at),
                thumbnail: meta.thumbnail.clone(),
            });
        }
    }
    rows
}

/// Existing slots only; a single inert placeholder when there are none.
fn load_rows(slots: &[SlotMeta]) -> Vec<Row> {
    if slots.is_empty() {
        return vec![Row {
            text: "No saves yet".to_string(),
            slot: None,
            entry: None,
            subtitle: None,
            thumbnail: None,
        }];
    }
    slots
        .iter()
        .map(|meta| Row {
            text: meta.slot.clone(),
            slot: Some(meta.slot.clone()),
            entry: None,
            subtitle: meta.saved_at.map(format_saved_at),
            thumbnail: meta.thumbnail.clone(),
        })
        .collect()
}

/// One row per journal entry, oldest first; a single inert placeholder
/// when the journal is empty.
fn rollback_rows(entries: &[JournalEntry]) -> Vec<Row> {
    if entries.is_empty() {
        return vec![Row {
            text: "Nothing to roll back to".to_string(),
            slot: None,
            entry: None,
            subtitle: None,
            thumbnail: None,
        }];
    }
    entries
        .iter()
        .enumerate()
        .map(|(index, entry)| Row {
            text: utterance_text(entry),
            slot: None,
            entry: Some(index),
            subtitle: None,
            thumbnail: None,
        })
        .collect()
}

/// One journal entry as an overlay row label, matching the terminal
/// renderer's line format.
fn utterance_text(entry: &JournalEntry) -> String {
    match entry.kind {
        JournalKind::Narrator | JournalKind::Menu => entry.text.clone(),
        JournalKind::Say => format!(
            "{}: {}",
            entry.speaker.as_deref().unwrap_or_default(),
            entry.text
        ),
        JournalKind::Pause => "Pause".to_string(),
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
        let overlay = Overlay::new(&[], &[]);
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
    fn clicking_save_opens_the_save_screen() {
        let mut overlay = Overlay::new(&[], &[]);
        let action = overlay.step(&click(220.0));
        assert_eq!(action, Action::None);
        assert_eq!(
            texts(overlay.rows()),
            ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"]
        );
    }

    #[test]
    fn clicking_a_save_cell_saves_to_its_slot() {
        let mut overlay = Overlay::new(&[], &[]);
        overlay.step(&click(220.0));
        // The save screen is a grid: ten cells, four columns, block centered
        // at left = 56, top = 89; cell 0 spans (56, 89)–(256, 219).
        let action = overlay.step(&click_xy(156.0, 154.0));
        assert_eq!(action, Action::Save("1".to_string()));
    }

    #[test]
    fn the_save_screen_keeps_existing_slots_beyond_ten() {
        let slots = vec![
            meta("3", "start"),
            meta("auto", "start"),
            meta("11", "start"),
        ];
        let mut overlay = Overlay::new(&slots, &[]);
        overlay.step(&click(220.0));
        let shown = texts(overlay.rows());
        assert_eq!(shown.len(), 12);
        assert!(shown.contains(&"auto".to_string()));
        assert!(shown.contains(&"11".to_string()));
    }

    #[test]
    fn esc_returns_from_the_save_screen_to_main() {
        let mut overlay = Overlay::new(&[], &[]);
        overlay.step(&click(220.0));
        let action = overlay.step(&esc());
        assert_eq!(action, Action::None);
        assert_eq!(
            texts(overlay.rows()),
            ["Save", "Load", "Rollback", "Resume"]
        );
        assert_eq!(overlay.selected(), None);
    }

    #[test]
    fn esc_on_the_main_screen_closes_the_overlay() {
        let mut overlay = Overlay::new(&[], &[]);
        assert_eq!(overlay.step(&esc()), Action::Close);
    }

    #[test]
    fn the_load_screen_lists_existing_slots() {
        let slots = vec![meta("1", "start"), meta("2", "two")];
        let mut overlay = Overlay::new(&slots, &[]);
        overlay.step(&click(280.0));
        assert_eq!(texts(overlay.rows()), ["1", "2"]);
        // Two cells center as one row: block 416px wide at left = 272, top = 235.
        let action = overlay.step(&click_xy(372.0, 300.0));
        assert_eq!(action, Action::Load("1".to_string()));
    }

    #[test]
    fn an_empty_load_screen_offers_a_placeholder_row() {
        let mut overlay = Overlay::new(&[], &[]);
        overlay.step(&click(280.0));
        assert_eq!(overlay.rows().len(), 1);
        assert_eq!(overlay.rows()[0].text, "No saves yet");
        assert!(overlay.rows()[0].slot.is_none());
        // The single placeholder cell centers at (380, 235)–(580, 365);
        // clicking it is inert.
        assert_eq!(overlay.step(&click_xy(480.0, 300.0)), Action::None);
    }

    #[test]
    fn nothing_is_selected_when_the_overlay_opens() {
        let overlay = Overlay::new(&[], &[]);
        assert_eq!(overlay.selected(), None);
    }

    #[test]
    fn arrows_move_the_selection_and_enter_activates() {
        let mut overlay = Overlay::new(&[], &[]);
        assert_eq!(overlay.selected(), None);
        overlay.step(&Input {
            nav: Nav::Down,
            ..input(0.0)
        });
        overlay.step(&Input {
            nav: Nav::Down,
            ..input(0.0)
        });
        assert_eq!(overlay.selected(), Some(1));
        // Row 1 is "Load": Enter opens the load screen, whose only row with
        // no saves is the placeholder; the selection resets on the new screen.
        let action = overlay.step(&Input {
            nav: Nav::Enter,
            ..input(0.0)
        });
        assert_eq!(action, Action::None);
        assert_eq!(texts(overlay.rows()), ["No saves yet"]);
        assert_eq!(overlay.selected(), None);
    }

    #[test]
    fn enter_activates_the_hovered_row_when_nothing_is_selected() {
        let mut overlay = Overlay::new(&[], &[]);
        // Row 3 ("Resume") spans y = 360..420 with rows centered in 600px.
        let action = overlay.step(&Input {
            nav: Nav::Enter,
            ..input(400.0)
        });
        assert_eq!(action, Action::Close);
    }

    #[test]
    fn up_wraps_the_selection_to_the_last_row() {
        let mut overlay = Overlay::new(&[], &[]);
        overlay.step(&Input {
            nav: Nav::Up,
            ..input(0.0)
        });
        assert_eq!(overlay.selected(), Some(3));
        overlay.step(&Input {
            nav: Nav::Up,
            ..input(0.0)
        });
        assert_eq!(overlay.selected(), Some(2));
    }

    #[test]
    fn clicks_outside_the_band_do_nothing() {
        let mut overlay = Overlay::new(&[], &[]);
        assert_eq!(overlay.step(&click(100.0)), Action::None);
        assert_eq!(overlay.step(&click(500.0)), Action::None);
        assert_eq!(
            texts(overlay.rows()),
            ["Save", "Load", "Rollback", "Resume"]
        );
    }

    #[test]
    fn grid_arrows_move_by_column_and_wrap() {
        let mut overlay = Overlay::new(&[], &[]);
        overlay.step(&click(220.0));
        let down = Input {
            nav: Nav::Down,
            ..input(0.0)
        };
        overlay.step(&down);
        assert_eq!(overlay.selected(), Some(0));
        overlay.step(&down);
        assert_eq!(overlay.selected(), Some(4));
        overlay.step(&down);
        assert_eq!(overlay.selected(), Some(8));
        overlay.step(&down);
        assert_eq!(overlay.selected(), Some(2));
        let right = Input {
            nav: Nav::Right,
            ..input(0.0)
        };
        overlay.step(&right);
        assert_eq!(overlay.selected(), Some(3));
        let left = Input {
            nav: Nav::Left,
            ..input(0.0)
        };
        overlay.step(&left);
        assert_eq!(overlay.selected(), Some(2));
        let up = Input {
            nav: Nav::Up,
            ..input(0.0)
        };
        overlay.step(&up);
        assert_eq!(overlay.selected(), Some(8));
    }

    #[test]
    fn grid_enter_activates_the_selected_cell() {
        let mut overlay = Overlay::new(&[], &[]);
        overlay.step(&click(220.0));
        overlay.step(&Input {
            nav: Nav::Down,
            ..input(0.0)
        });
        let action = overlay.step(&Input {
            nav: Nav::Enter,
            ..input(0.0)
        });
        assert_eq!(action, Action::Save("1".to_string()));
    }

    #[test]
    fn grid_hover_with_enter_activates_the_cell() {
        let mut overlay = Overlay::new(&[], &[]);
        overlay.step(&click(220.0));
        // Cell 5 (row 1, column 1) centers at (372, 300).
        let action = overlay.step(&Input {
            nav: Nav::Enter,
            ..input_xy(372.0, 300.0)
        });
        assert_eq!(action, Action::Save("6".to_string()));
    }

    #[test]
    fn grid_clicks_on_gaps_and_edges_do_nothing() {
        let mut overlay = Overlay::new(&[], &[]);
        overlay.step(&click(220.0));
        assert_eq!(overlay.step(&click_xy(260.0, 154.0)), Action::None);
        assert_eq!(overlay.step(&click_xy(10.0, 10.0)), Action::None);
    }

    #[test]
    fn save_cells_carry_dates_and_thumbnails_for_existing_slots() {
        let mut existing = meta("3", "start");
        existing.saved_at = Some(1_767_225_600);
        existing.thumbnail = Some("saves/3.png".to_string());
        let mut overlay = Overlay::new(&[existing], &[]);
        overlay.step(&click(220.0));
        let rows = overlay.rows();
        assert_eq!(rows[2].subtitle.as_deref(), Some("2026-01-01 00:00"));
        assert_eq!(rows[2].thumbnail.as_deref(), Some("saves/3.png"));
        assert_eq!(rows[0].subtitle, None);
        assert_eq!(rows[0].thumbnail, None);
    }

    #[test]
    fn load_cells_carry_dates_and_thumbnails() {
        let mut existing = meta("1", "start");
        existing.saved_at = Some(1_767_292_860);
        existing.thumbnail = Some("saves/1.png".to_string());
        let mut overlay = Overlay::new(&[existing], &[]);
        overlay.step(&click(280.0));
        let rows = overlay.rows();
        assert_eq!(rows[0].subtitle.as_deref(), Some("2026-01-01 18:41"));
        assert_eq!(rows[0].thumbnail.as_deref(), Some("saves/1.png"));
    }

    #[test]
    fn the_rollback_screen_lists_journal_entries() {
        let mut overlay = Overlay::new(
            &[],
            &[
                JournalEntry::narrator("Once upon a time."),
                JournalEntry::say("mei", "Hello."),
            ],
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
        );
        overlay.step(&click(320.0));
        // Three rows center in 600px: the band starts at y = 210, so y = 280
        // hits row 1, the pause.
        assert_eq!(overlay.step(&click(280.0)), Action::Rollback(1));
    }

    #[test]
    fn esc_from_the_rollback_screen_returns_to_main() {
        let mut overlay = Overlay::new(&[], &[JournalEntry::narrator("One.")]);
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
        let mut overlay = Overlay::new(&[], &[]);
        overlay.step(&click(320.0));
        assert_eq!(overlay.rows().len(), 1);
        assert_eq!(overlay.rows()[0].text, "Nothing to roll back to");
        assert!(overlay.rows()[0].entry.is_none());
        // The single placeholder row centers at y = 270..330; clicking it is
        // inert.
        assert_eq!(overlay.step(&click(300.0)), Action::None);
    }

    #[test]
    fn keyboard_navigation_reaches_every_rollback_row() {
        let entries: Vec<JournalEntry> = (0..15)
            .map(|index| JournalEntry::narrator(&format!("Line {index}.")))
            .collect();
        let mut overlay = Overlay::new(&[], &entries);
        overlay.step(&click(320.0));
        // No cap: every journal entry gets a row, and a band taller than the
        // screen starts at the top.
        assert_eq!(overlay.rows().len(), 15);
        // The first Down selects row 0, so reaching row 14 takes 15 presses.
        for _ in 0..15 {
            overlay.step(&Input {
                nav: Nav::Down,
                ..input(0.0)
            });
        }
        assert_eq!(overlay.selected(), Some(14));
        let action = overlay.step(&Input {
            nav: Nav::Enter,
            ..input(0.0)
        });
        assert_eq!(action, Action::Rollback(14));
    }

    #[test]
    fn rollback_rows_carry_their_journal_index() {
        let mut overlay = Overlay::new(
            &[],
            &[
                JournalEntry::narrator("One."),
                JournalEntry::menu("Go. / Stay."),
            ],
        );
        overlay.step(&click(320.0));
        let rows = overlay.rows();
        assert_eq!(rows[0].entry, Some(0));
        assert_eq!(rows[1].entry, Some(1));
        assert_eq!(rows[1].text, "Go. / Stay.");
    }
}
