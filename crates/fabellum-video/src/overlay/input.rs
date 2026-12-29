// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{
    Action, Grid, Input, Nav, Overlay, RowKind, Screen, footer, next_free_slot, row_index_at,
};

impl Overlay {
    /// Main screen: a vertical list of fixed rows.
    pub(super) fn step_list(&mut self, input: &Input, count: usize) -> Action {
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
    pub(super) fn step_grid(&mut self, input: &Input, count: usize) -> Action {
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

    pub(super) fn escape(&mut self) -> Action {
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
}
