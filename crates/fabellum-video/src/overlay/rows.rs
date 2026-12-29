// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Row construction for the overlay: which rows each screen shows, how new
//! save slots are numbered, and how overflowing screens split into pages.
//!
//! Save screens show filled slots plus a `+` cell that saves to the first
//! free number; load screens show only what exists. Grid screens (save,
//! load, gallery) page at full capacity — every tile stays clickable — and
//! paginate through the footer bar below the tiles. The rollback list
//! reserves two cells per page for its in-list `Next >` / `< Prev` buttons.

use fabellum_runtime::journal::{JournalEntry, JournalKind};
use fabellum_runtime::render::GalleryItem;
use fabellum_runtime::save::SlotMeta;

use crate::grid::format_saved_at;

/// What a row does when activated; grid navigation rows carry no slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowKind {
    /// A save slot, journal entry, or main-menu row.
    Item,
    /// The `+` cell: save to the first free slot number.
    NewSave,
    /// `Next >` page button.
    PageNext,
    /// `< Prev` page button.
    PagePrev,
    /// The `Yes` row of the confirm-quit dialog: leaves the game.
    Quit,
    /// Inert informational row (empty load, empty rollback, dialog prompt).
    Placeholder,
}

/// One clickable row or grid cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) text: String,
    pub(crate) kind: RowKind,
    pub(crate) slot: Option<String>,
    /// Journal index this row rewinds to, for rollback rows.
    pub(crate) entry: Option<usize>,
    /// Formatted save date, for grid cells of existing slots.
    pub(crate) subtitle: Option<String>,
    /// Thumbnail image path, for grid cells of existing slots.
    pub(crate) thumbnail: Option<String>,
}

/// Cells reserved for in-list page navigation on every multi-page list.
const NAV_CELLS: usize = 2;

/// Main-screen rows: fixed, always the same four.
#[must_use]
pub(crate) fn main_rows() -> Vec<Row> {
    ["Save", "Load", "Rollback", "Resume"]
        .iter()
        .map(|text| Row {
            text: (*text).to_string(),
            kind: RowKind::Item,
            slot: None,
            entry: None,
            subtitle: None,
            thumbnail: None,
        })
        .collect()
}

/// Confirm-quit dialog rows (main-menu mode): an inert prompt, the `Yes`
/// row that quits, and the `No` row that closes the dialog.
#[must_use]
pub(crate) fn confirm_rows() -> Vec<Row> {
    vec![
        placeholder("Quit the game?"),
        nav_row("Yes", RowKind::Quit),
        nav_row("No", RowKind::Item),
    ]
}

/// Save screen: the filled slots oldest first, then the new-slot cell last.
#[must_use]
pub(crate) fn save_rows(slots: &[SlotMeta]) -> Vec<Row> {
    let mut rows = slot_rows(slots);
    rows.push(Row {
        text: "+".to_string(),
        kind: RowKind::NewSave,
        slot: None,
        entry: None,
        subtitle: None,
        thumbnail: None,
    });
    rows
}

/// Load screen: existing slots only; a single inert placeholder when there
/// are none.
#[must_use]
pub(crate) fn load_rows(slots: &[SlotMeta]) -> Vec<Row> {
    if slots.is_empty() {
        return vec![placeholder("No saves yet")];
    }
    slot_rows(slots)
}

/// Rollback screen: one row per journal entry, oldest first; a single inert
/// placeholder when the journal is empty.
#[must_use]
fn rollback_rows(entries: &[JournalEntry], start: usize) -> Vec<Row> {
    if entries.is_empty() {
        return vec![placeholder("Nothing to roll back to")];
    }
    entries
        .iter()
        .enumerate()
        .map(|(index, entry)| Row {
            text: utterance_text(entry),
            kind: RowKind::Item,
            slot: None,
            entry: Some(start + index),
            subtitle: None,
            thumbnail: None,
        })
        .collect()
}

/// Gallery screen: one tile per CG entry. Unlocked tiles carry their artwork
/// path as a thumbnail; locked tiles are inert placeholders showing the title.
#[must_use]
pub(crate) fn gallery_rows(items: &[GalleryItem]) -> Vec<Row> {
    if items.is_empty() {
        return vec![placeholder("No artwork yet")];
    }
    items
        .iter()
        .map(|item| Row {
            text: item.title.clone(),
            kind: if item.unlocked {
                RowKind::Item
            } else {
                RowKind::Placeholder
            },
            slot: None,
            entry: None,
            subtitle: None,
            thumbnail: item.unlocked.then(|| item.path.clone()),
        })
        .collect()
}

fn slot_rows(slots: &[SlotMeta]) -> Vec<Row> {
    // Display order is save time, oldest first; untimed slots count as the
    // oldest. Ties keep the listing (slot-name) order — a stable sort.
    let mut ordered: Vec<&SlotMeta> = slots.iter().collect();
    ordered.sort_by_key(|meta| meta.saved_at);
    ordered
        .into_iter()
        .map(|meta| Row {
            text: meta.slot.clone(),
            kind: RowKind::Item,
            slot: Some(meta.slot.clone()),
            entry: None,
            subtitle: meta.saved_at.map(format_saved_at),
            thumbnail: meta.thumbnail.clone(),
        })
        .collect()
}

fn placeholder(text: &str) -> Row {
    Row {
        text: (*text).to_string(),
        kind: RowKind::Placeholder,
        slot: None,
        entry: None,
        subtitle: None,
        thumbnail: None,
    }
}

/// One journal entry as an overlay row label, matching the terminal
/// renderer's line format.
fn utterance_text(entry: &JournalEntry) -> String {
    match entry.kind {
        JournalKind::Narrator | JournalKind::Menu => entry.text.to_string(),
        JournalKind::Say => format!(
            "{}: {}",
            entry.speaker.as_deref().unwrap_or_default(),
            entry.text
        ),
        JournalKind::Pause => "Pause".to_string(),
    }
}

/// The first slot number not taken by an existing save; the `+` cell's
/// target. Non-numeric slots ("auto") never block a number.
#[must_use]
pub(crate) fn next_free_slot(slots: &[SlotMeta]) -> String {
    // At most n distinct positive numbers can be taken by n slots.
    let mut taken = vec![false; slots.len()];
    for meta in slots {
        let name = &meta.slot;
        if name.starts_with(['0', '+']) {
            continue;
        }
        if let Ok(number) = name.parse::<usize>()
            && let Some(index) = number.checked_sub(1)
            && let Some(used) = taken.get_mut(index)
        {
            *used = true;
        }
    }
    (taken.iter().position(|used| !used).unwrap_or(slots.len()) + 1).to_string()
}

/// Slot cells per list page once in-list navigation buttons reserve their
/// cells; never zero, so tiny viewports still page through one slot at a time.
#[must_use]
pub(crate) fn effective_capacity(capacity: usize) -> usize {
    capacity.saturating_sub(NAV_CELLS).max(1)
}

/// Number of pages `len` rows need at `capacity` cells per page; always at
/// least one. List pages reserve their navigation cells.
#[must_use]
pub(crate) fn page_count(len: usize, capacity: usize) -> usize {
    if len <= capacity {
        return 1;
    }
    len.div_ceil(effective_capacity(capacity))
}

/// The rows of one list page: its slice of `all`, plus the `Next >` /
/// `< Prev` buttons when the list spans multiple pages.
#[must_use]
pub(crate) fn page_rows(all: &[JournalEntry], page: usize, capacity: usize) -> Vec<Row> {
    let total = page_count(all.len(), capacity);
    if total == 1 {
        return rollback_rows(all, 0);
    }
    let per_page = effective_capacity(capacity);
    let page = page.min(total - 1);
    let start = page * per_page;
    let mut rows: Vec<Row> = rollback_rows(
        &all[start..start.saturating_add(per_page).min(all.len())],
        start,
    );
    if page > 0 {
        rows.push(nav_row("< Prev", RowKind::PagePrev));
    }
    if page + 1 < total {
        rows.push(nav_row("Next >", RowKind::PageNext));
    }
    rows
}

/// Number of pages `len` cells need on a grid screen; always at least one.
/// Grid pages hold full capacity — the footer bar below the tiles carries
/// the pagination, so no cell is reserved for it.
#[must_use]
pub(crate) fn grid_page_count(len: usize, capacity: usize) -> usize {
    if len <= capacity {
        return 1;
    }
    len.div_ceil(capacity.max(1))
}

/// The cells of one grid page: a full-capacity slice of `all`, clamped to
/// the final page.
#[must_use]
pub(crate) fn grid_page_rows(all: &[Row], page: usize, capacity: usize) -> Vec<Row> {
    let total = grid_page_count(all.len(), capacity);
    if total == 1 {
        return all.to_vec();
    }
    let page = page.min(total - 1);
    let start = page * capacity;
    all[start..start.saturating_add(capacity).min(all.len())].to_vec()
}

fn nav_row(text: &str, kind: RowKind) -> Row {
    Row {
        text: (*text).to_string(),
        kind,
        slot: None,
        entry: None,
        subtitle: None,
        thumbnail: None,
    }
}
