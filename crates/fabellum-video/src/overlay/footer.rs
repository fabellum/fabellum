//! The footer navigation bar for paginated grid screens (save, load,
//! gallery). Pages hold full tile capacity; the bar sits below the tiles
//! and offers only the jumps that actually move: First / Prev on the left
//! of the page counter, Next / Last on the right, plus midpoint jumps
//! when they would not repeat an endpoint already offered. The rollback
//! list screen keeps its navigation inside the list and never shows this
//! bar.

use super::Overlay;

/// One button of the footer bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FooterButton {
    /// Jump to the first page.
    First,
    /// Jump halfway toward the first page.
    MidToFirst,
    /// One page back.
    Prev,
    /// One page forward.
    Next,
    /// Jump halfway toward the last page.
    MidToLast,
    /// Jump to the last page.
    Last,
}

/// The bar's button labels, rendered left to right.
impl FooterButton {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::First => "|<",
            Self::MidToFirst => "<<",
            Self::Prev => "< Prev",
            Self::Next => "Next >",
            Self::MidToLast => ">>",
            Self::Last => ">|",
        }
    }
}

impl std::fmt::Display for FooterButton {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.label())
    }
}

impl FooterButton {
    /// The page a button jumps to, given the current page and the page count.
    #[must_use]
    pub(crate) fn target(self, page: usize, total: usize) -> usize {
        match self {
            Self::First => 0,
            Self::MidToFirst => page / 2,
            Self::Prev => page.saturating_sub(1),
            Self::Next => (page + 1).min(total - 1),
            Self::MidToLast => (page + total - 1) / 2,
            Self::Last => total - 1,
        }
    }
}

/// The buttons the bar offers on `page` of `total` pages (zero-based).
///
/// Midpoint buttons appear only when their target differs from every
/// endpoint already offered on the same side, so the bar never carries two
/// buttons that land on the same page.
fn buttons(page: usize, total: usize) -> Vec<FooterButton> {
    let last = total - 1;
    let mut buttons = Vec::new();
    if page > 0 {
        buttons.push(FooterButton::First);
        let mid = page / 2;
        if mid > 0 && mid + 1 < page {
            buttons.push(FooterButton::MidToFirst);
        }
        buttons.push(FooterButton::Prev);
    }
    if page < last {
        buttons.push(FooterButton::Next);
        let mid = page.midpoint(last);
        if mid > page + 1 && mid < last {
            buttons.push(FooterButton::MidToLast);
        }
        buttons.push(FooterButton::Last);
    }
    buttons
}

/// Where the bar draws: one rectangle per button plus the counter's center.
#[derive(Debug)]
pub struct FooterLayout {
    /// Each button's label and its rectangle (x, y, width, height).
    pub buttons: Vec<(FooterButton, f32, f32, f32, f32)>,
    /// The page counter's center point.
    pub counter: (f32, f32),
}

impl Default for FooterLayout {
    fn default() -> Self {
        Self {
            buttons: Vec::new(),
            counter: (0.0, 0.0),
        }
    }
}

const BUTTON_WIDTH: f32 = 56.0;
const BUTTON_HEIGHT: f32 = 30.0;
const BUTTON_GAP: f32 = 8.0;
const COUNTER_GAP: f32 = 40.0;
const BOTTOM_MARGIN: f32 = 10.0;

/// Lays the bar out at the bottom of a `screen_w`×`screen_h` window: the
/// left group hugs the counter from the left, the right group from the
/// right. Buttons arrive in bar order, so the left group places
/// right-to-left (Prev closest to the counter) and the right group
/// left-to-right (Next closest to it).
fn layout(buttons: &[FooterButton], screen_w: f32, screen_h: f32) -> FooterLayout {
    let pitch = BUTTON_WIDTH + BUTTON_GAP;
    let band_y = screen_h - BOTTOM_MARGIN - BUTTON_HEIGHT;
    let counter = (screen_w / 2.0, band_y + BUTTON_HEIGHT / 2.0);
    let counter_left = screen_w / 2.0 - COUNTER_GAP - BUTTON_WIDTH;
    let counter_right = screen_w / 2.0 + COUNTER_GAP;
    // Each side's buttons occupy fixed slots measured from the counter:
    // Prev / Next sit closest (slot 0), MidToFirst / MidToLast slot 1,
    // First / Last slot 2. Slots stay put when a midpoint button joins
    // or leaves, so the bar never shifts under the player's cursor.
    let mut placed = Vec::with_capacity(buttons.len());
    for button in buttons {
        let slot = slot_of(*button);
        let x = if is_left(*button) {
            counter_left - f32::from(slot) * pitch
        } else {
            counter_right + f32::from(slot) * pitch
        };
        placed.push((*button, x, band_y, BUTTON_WIDTH, BUTTON_HEIGHT));
    }
    FooterLayout {
        buttons: placed,
        counter,
    }
}

fn is_left(button: FooterButton) -> bool {
    matches!(
        button,
        FooterButton::First | FooterButton::MidToFirst | FooterButton::Prev
    )
}

/// The button's slot from the counter: Prev / Next at 0, the midpoints
/// at 1, First / Last at 2.
fn slot_of(button: FooterButton) -> u16 {
    match button {
        FooterButton::Prev | FooterButton::Next => 0,
        FooterButton::MidToFirst | FooterButton::MidToLast => 1,
        FooterButton::First | FooterButton::Last => 2,
    }
}

/// The button under the point, if any.
pub(crate) fn button_at(layout: &FooterLayout, x: f32, y: f32) -> Option<FooterButton> {
    layout
        .buttons
        .iter()
        .find_map(|(button, bx, by, width, height)| {
            let inside = x >= *bx && x < *bx + *width && y >= *by && y < *by + *height;
            inside.then_some(*button)
        })
}

impl Overlay {
    /// The footer bar's buttons for the current screen: only grid screens
    /// with more than one page show a bar.
    #[must_use]
    pub(crate) fn footer_buttons(&self) -> Vec<FooterButton> {
        if !matches!(
            self.screen,
            super::Screen::Save | super::Screen::Load | super::Screen::Gallery
        ) {
            return Vec::new();
        }
        let total = super::grid_page_count(self.full.len(), self.capacity);
        if total <= 1 {
            return Vec::new();
        }
        buttons(self.page.min(total - 1), total)
    }

    /// The footer bar's layout for the current screen; empty when the bar
    /// is hidden.
    #[must_use]
    pub(crate) fn footer_layout(&self, screen_w: f32, screen_h: f32) -> FooterLayout {
        let buttons = self.footer_buttons();
        if buttons.is_empty() {
            return FooterLayout::default();
        }
        layout(&buttons, screen_w, screen_h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_page_bar_offers_no_redundant_jumps() {
        // From page 1: Next and Last — a midpoint would repeat an endpoint.
        assert_eq!(buttons(0, 2), [FooterButton::Next, FooterButton::Last]);
        // From page 2: First and Prev.
        assert_eq!(buttons(1, 2), [FooterButton::First, FooterButton::Prev]);
    }

    #[test]
    fn the_midpoint_appears_only_when_it_moves_somewhere_new() {
        // Page 1 of 5: Next, MidToLast (lands on page 3), Last.
        assert_eq!(
            buttons(0, 5),
            [
                FooterButton::Next,
                FooterButton::MidToLast,
                FooterButton::Last
            ]
        );
        // Page 3 of 5: MidToLast would land on page 4… no wait — (2+4)/2 = 3,
        // its own page, so it is hidden; First, Prev, Next, Last.
        assert_eq!(
            buttons(2, 5),
            [
                FooterButton::First,
                FooterButton::Prev,
                FooterButton::Next,
                FooterButton::Last
            ]
        );
        // Page 5 of 5: First, MidToFirst (page 3), Prev.
        assert_eq!(
            buttons(4, 5),
            [
                FooterButton::First,
                FooterButton::MidToFirst,
                FooterButton::Prev
            ]
        );
        // Page 4 of 9: both midpoints land on new pages (1 and 6).
        assert_eq!(
            buttons(3, 9),
            [
                FooterButton::First,
                FooterButton::MidToFirst,
                FooterButton::Prev,
                FooterButton::Next,
                FooterButton::MidToLast,
                FooterButton::Last
            ]
        );
    }

    #[test]
    fn the_targets_respect_the_page_bounds() {
        assert_eq!(FooterButton::First.target(3, 5), 0);
        assert_eq!(FooterButton::MidToFirst.target(3, 5), 1);
        assert_eq!(FooterButton::Prev.target(0, 5), 0);
        assert_eq!(FooterButton::Prev.target(3, 5), 2);
        assert_eq!(FooterButton::Next.target(3, 5), 4);
        assert_eq!(FooterButton::Next.target(4, 5), 4);
        assert_eq!(FooterButton::MidToLast.target(0, 5), 2);
        assert_eq!(FooterButton::MidToLast.target(3, 5), 3);
        assert_eq!(FooterButton::Last.target(2, 5), 4);
    }

    #[test]
    fn the_bar_centers_on_a_960_by_600_window() {
        let layout = layout(&[FooterButton::Prev, FooterButton::Next], 960.0, 600.0);
        // The band sits one bottom margin below the tiles: y 560..590.
        assert_eq!(layout.counter, (480.0, 575.0));
        for (_, _, by, width, height) in &layout.buttons {
            assert_eq!(*by, 560.0);
            assert_eq!(*width, BUTTON_WIDTH);
            assert_eq!(*height, BUTTON_HEIGHT);
        }
        // Prev hugs the counter's left; Next hugs its right.
        let prev = &layout.buttons[0];
        let next = &layout.buttons[1];
        assert_eq!((prev.1, prev.2), (384.0, 560.0));
        assert_eq!((next.1, next.2), (520.0, 560.0));
    }

    #[test]
    fn the_left_group_grows_away_from_the_counter() {
        let layout = layout(
            &[
                FooterButton::First,
                FooterButton::MidToFirst,
                FooterButton::Prev,
            ],
            960.0,
            600.0,
        );
        // Bar order runs First..Prev; placement runs right-to-left, so
        // Prev lands nearest the counter and First farthest.
        assert_eq!(layout.buttons[0].1, 256.0);
        assert_eq!(layout.buttons[1].1, 320.0);
        assert_eq!(layout.buttons[2].1, 384.0);
    }

    #[test]
    fn a_point_hits_only_the_button_under_it() {
        let layout = layout(
            &[FooterButton::Prev, FooterButton::Next, FooterButton::Last],
            960.0,
            600.0,
        );
        assert_eq!(button_at(&layout, 412.0, 575.0), Some(FooterButton::Prev));
        assert_eq!(button_at(&layout, 548.0, 575.0), Some(FooterButton::Next));
        // Last keeps its slot even with no midpoint beside it.
        assert_eq!(button_at(&layout, 676.0, 575.0), Some(FooterButton::Last));
        // The counter itself, the empty midpoint slot, and the margins
        // are inert.
        assert_eq!(button_at(&layout, 480.0, 575.0), None);
        assert_eq!(button_at(&layout, 612.0, 575.0), None);
        assert_eq!(button_at(&layout, 412.0, 550.0), None);
        assert_eq!(button_at(&layout, 300.0, 575.0), None);
    }

    #[test]
    fn the_labels_read_left_to_right() {
        assert_eq!(FooterButton::First.to_string(), "|<");
        assert_eq!(FooterButton::MidToFirst.to_string(), "<<");
        assert_eq!(FooterButton::Prev.to_string(), "< Prev");
        assert_eq!(FooterButton::Next.to_string(), "Next >");
        assert_eq!(FooterButton::MidToLast.to_string(), ">>");
        assert_eq!(FooterButton::Last.to_string(), ">|");
    }
}
