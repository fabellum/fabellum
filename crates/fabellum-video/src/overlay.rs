// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The save/load overlay: a pure state machine over screens and rows.
//!
//! The overlay has three screens — Main (Save / Load / Resume), Save (slot
//! list), Load (existing slots) — and turns player input into [`Action`]s
//! the GPU backend applies. Keeping the machine pure lets the whole flow be
//! tested without a graphics context.

use fabellum_runtime::save::SlotMeta;

use crate::menu::row_index_at;

/// Which screen the overlay shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    /// Save / Load / Resume.
    Main,
    /// Fixed slots 1–10 plus any existing slot beyond them.
    Save,
    /// Existing slots only.
    Load,
}

/// One clickable row; navigation rows carry no `slot`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) text: String,
    pub(crate) slot: Option<String>,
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
}

/// Keyboard navigation for one frame; at most one key fires per frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Nav {
    #[default]
    None,
    Up,
    Down,
    Enter,
}

/// One frame's worth of player input for [`Overlay::step`].
#[derive(Default)]
pub(crate) struct Input {
    pub(crate) mouse_y: f32,
    pub(crate) screen_h: f32,
    pub(crate) esc: bool,
    pub(crate) click: bool,
    pub(crate) nav: Nav,
}

/// The overlay state machine: current screen, rows, and keyboard selection.
pub(crate) struct Overlay {
    screen: Screen,
    slots: Vec<SlotMeta>,
    rows: Vec<Row>,
    selected: Option<usize>,
}

impl Overlay {
    /// Opens on the main screen with the game's existing slots. Nothing is
    /// selected until the player presses an arrow key or hovers a row.
    #[must_use]
    pub(crate) fn new(slots: &[SlotMeta]) -> Self {
        Self {
            screen: Screen::Main,
            slots: slots.to_vec(),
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

    /// Advances the machine with one frame of player input.
    pub(crate) fn step(&mut self, input: &Input) -> Action {
        if input.esc {
            return self.escape();
        }
        let count = self.rows.len();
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
            Nav::None => {}
            Nav::Enter => {
                let hovered = row_index_at(input.mouse_y, input.screen_h, count);
                let index = self.selected.or(hovered);
                return index.map_or(Action::None, |index| self.activate(index));
            }
        }
        if input.click {
            let index = row_index_at(input.mouse_y, input.screen_h, count);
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
            Screen::Save | Screen::Load => {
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
        }
    }

    /// Main-screen rows are fixed: 0 saves, 1 loads, anything else resumes.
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
            _ => return Action::Close,
        }
        self.selected = None;
        Action::None
    }
}

fn main_rows() -> Vec<Row> {
    ["Save", "Load", "Resume"]
        .iter()
        .map(|text| Row {
            text: (*text).to_string(),
            slot: None,
        })
        .collect()
}

/// Fixed slots 1–10, plus any existing slot not among them.
fn save_rows(slots: &[SlotMeta]) -> Vec<Row> {
    let mut rows: Vec<Row> = (1..=10)
        .map(|number| Row {
            text: number.to_string(),
            slot: Some(number.to_string()),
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
        }];
    }
    slots
        .iter()
        .map(|meta| Row {
            text: meta.slot.clone(),
            slot: Some(meta.slot.clone()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Action, Input, Nav, Overlay};
    use fabellum_runtime::save::SlotMeta;

    fn meta(slot: &str, label: &str) -> SlotMeta {
        SlotMeta {
            slot: slot.to_string(),
            label: label.to_string(),
            saved_at: None,
            thumbnail: None,
        }
    }

    // Rows center in 600px: three rows start at y = 210, each 60px tall.
    fn input(mouse_y: f32) -> Input {
        Input {
            mouse_y,
            screen_h: 600.0,
            ..Input::default()
        }
    }

    fn click(y: f32) -> Input {
        Input {
            click: true,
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
    fn the_main_screen_offers_save_load_and_resume() {
        let overlay = Overlay::new(&[]);
        assert_eq!(texts(overlay.rows()), ["Save", "Load", "Resume"]);
        assert!(overlay.rows().iter().all(|row| row.slot.is_none()));
    }

    #[test]
    fn clicking_save_opens_the_save_screen() {
        let mut overlay = Overlay::new(&[]);
        let action = overlay.step(&click(220.0));
        assert_eq!(action, Action::None);
        assert_eq!(
            texts(overlay.rows()),
            ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"]
        );
    }

    #[test]
    fn clicking_a_save_row_saves_to_its_slot() {
        let mut overlay = Overlay::new(&[]);
        overlay.step(&click(220.0));
        // The save screen lists ten rows: the band fills the screen from y=0.
        let action = overlay.step(&click(30.0));
        assert_eq!(action, Action::Save("1".to_string()));
    }

    #[test]
    fn the_save_screen_keeps_existing_slots_beyond_ten() {
        let slots = vec![
            meta("3", "start"),
            meta("auto", "start"),
            meta("11", "start"),
        ];
        let mut overlay = Overlay::new(&slots);
        overlay.step(&click(220.0));
        let shown = texts(overlay.rows());
        assert_eq!(shown.len(), 12);
        assert!(shown.contains(&"auto".to_string()));
        assert!(shown.contains(&"11".to_string()));
    }

    #[test]
    fn esc_returns_from_the_save_screen_to_main() {
        let mut overlay = Overlay::new(&[]);
        overlay.step(&click(220.0));
        let action = overlay.step(&esc());
        assert_eq!(action, Action::None);
        assert_eq!(texts(overlay.rows()), ["Save", "Load", "Resume"]);
        assert_eq!(overlay.selected(), None);
    }

    #[test]
    fn esc_on_the_main_screen_closes_the_overlay() {
        let mut overlay = Overlay::new(&[]);
        assert_eq!(overlay.step(&esc()), Action::Close);
    }

    #[test]
    fn the_load_screen_lists_existing_slots() {
        let slots = vec![meta("1", "start"), meta("2", "two")];
        let mut overlay = Overlay::new(&slots);
        overlay.step(&click(280.0));
        assert_eq!(texts(overlay.rows()), ["1", "2"]);
        // Two rows center at y = 240, so row 0 spans 240..300.
        let action = overlay.step(&click(250.0));
        assert_eq!(action, Action::Load("1".to_string()));
    }

    #[test]
    fn an_empty_load_screen_offers_a_placeholder_row() {
        let mut overlay = Overlay::new(&[]);
        overlay.step(&click(280.0));
        assert_eq!(overlay.rows().len(), 1);
        assert_eq!(overlay.rows()[0].text, "No saves yet");
        assert!(overlay.rows()[0].slot.is_none());
        // The single placeholder row centers at 270..330; clicking it is inert.
        assert_eq!(overlay.step(&click(280.0)), Action::None);
    }

    #[test]
    fn nothing_is_selected_when_the_overlay_opens() {
        let overlay = Overlay::new(&[]);
        assert_eq!(overlay.selected(), None);
    }

    #[test]
    fn arrows_move_the_selection_and_enter_activates() {
        let mut overlay = Overlay::new(&[]);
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
        let mut overlay = Overlay::new(&[]);
        // Row 2 ("Resume") spans y = 330..390 with rows centered in 600px.
        let action = overlay.step(&Input {
            nav: Nav::Enter,
            ..input(350.0)
        });
        assert_eq!(action, Action::Close);
    }

    #[test]
    fn up_wraps_the_selection_to_the_last_row() {
        let mut overlay = Overlay::new(&[]);
        overlay.step(&Input {
            nav: Nav::Up,
            ..input(0.0)
        });
        assert_eq!(overlay.selected(), Some(2));
        overlay.step(&Input {
            nav: Nav::Up,
            ..input(0.0)
        });
        assert_eq!(overlay.selected(), Some(1));
    }

    #[test]
    fn clicks_outside_the_band_do_nothing() {
        let mut overlay = Overlay::new(&[]);
        assert_eq!(overlay.step(&click(100.0)), Action::None);
        assert_eq!(overlay.step(&click(500.0)), Action::None);
        assert_eq!(texts(overlay.rows()), ["Save", "Load", "Resume"]);
    }
}
