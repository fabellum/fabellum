// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Static display-list simulation behind `behind`/`before` placements and
//! `onlayer` layer bands.
//!
//! Ren'Py stacks sprites in a display list and places a newly shown sprite
//! relative to one already on screen (`show X behind Y`), on a layer
//! (`show X onlayer screens`). Fabellum Script carries only an absolute
//! `zorder` per sprite, so the importer simulates the display list while
//! mapping: every mapped `show` takes the depth it would carry on screen,
//! emitted as a `zorder` clause. The runtime paints by a stable sort on
//! depth with show-order tiebreak, so the simulated depths reproduce the
//! intended stacking without runtime changes.

use crate::scan::Line;
use crate::text::normalize_display_name;

use super::Mapper;

/// Depth of the first plain `show`, and the gap between stacked sprites.
/// The gap leaves room for the midpoint a `behind`/`before` insertion
/// computes, so a relative placement between two neighbours never
/// collides with either.
const BASE: i64 = 0;
const GAP: i64 = 8;

/// Ren'Py layers and the depth bands they map to: `master` stays on the
/// base stack, `screens` and `transient` rise one band each, and an unknown
/// layer name (a game's custom layer) rises above all known ones. The bands
/// dominate any plausible stack depth — a file would need over 125000 plain
/// shows to reach the first band — so layer membership always beats stack
/// order.
const BAND: i64 = 1_000_000;
const KNOWN_LAYERS: [(&str, i64); 3] = [("master", 0), ("screens", BAND), ("transient", 2 * BAND)];
/// The band an unknown layer name maps to: above every known layer.
const UNKNOWN_BAND: i64 = 3 * BAND;

/// The depth band a layer name rises above the base stack.
fn layer_band(name: &str) -> i64 {
    KNOWN_LAYERS
        .iter()
        .find(|(layer, _)| *layer == name)
        .map_or(UNKNOWN_BAND, |(_, band)| *band)
}

/// The sprites mapped so far, bottom to top by depth, each with the depth
/// its `show` carries. Ties keep mapping order — the runtime's stable sort
/// paints the later show on top, exactly as the simulation orders them.
#[derive(Default)]
pub(super) struct Depth {
    entries: Vec<(String, i64)>,
    /// Candidate depth for the next plain `show`; kept above every depth
    /// already mapped so a plain show always lands on top.
    next: i64,
}

impl Depth {
    /// A plain `show`: a re-show keeps the sprite's depth (the runtime
    /// replaces it in place); a new sprite goes on top of all of them.
    pub(super) fn show(&mut self, name: &str) -> i64 {
        if let Some(&(_, depth)) = self.entries.iter().find(|(shown, _)| shown == name) {
            return depth;
        }
        let depth = self.top();
        self.insert(name, depth);
        depth
    }

    /// A `show` with an explicit `zorder`: the game's absolute depth wins,
    /// and the plain-show counter moves above it so later shows still stack
    /// on top.
    pub(super) fn show_with(&mut self, name: &str, depth: i64) -> i64 {
        self.entries.retain(|(shown, _)| shown != name);
        self.next = self.next.max(depth + GAP);
        self.insert(name, depth);
        depth
    }

    /// `show X behind/before Y`: X lands between its new below-neighbour
    /// and Y (or between Y and its above-neighbour). A target that is not
    /// on the list places X where Ren'Py would: at the bottom for
    /// `behind`, on top for `before`.
    pub(super) fn place(&mut self, name: &str, target: &str, behind: bool) -> i64 {
        self.entries.retain(|(shown, _)| shown != name);
        let depth = if let Some(index) = self.entries.iter().position(|(shown, _)| shown == target)
        {
            let target_depth = self.entries[index].1;
            if behind {
                let below = if index == 0 {
                    target_depth - GAP
                } else {
                    self.entries[index - 1].1
                };
                midpoint(below, target_depth)
            } else {
                let above = if index + 1 == self.entries.len() {
                    target_depth + GAP
                } else {
                    self.entries[index + 1].1
                };
                midpoint(target_depth, above)
            }
        } else if behind {
            self.entries.first().map_or(BASE, |(_, depth)| depth - GAP)
        } else {
            self.top()
        };
        self.insert(name, depth);
        depth
    }

    /// A `hide` takes the sprite off the list.
    pub(super) fn hide(&mut self, name: &str) {
        self.entries.retain(|(shown, _)| shown != name);
    }

    /// A `scene` clears the list: the runtime starts every scene with an
    /// empty stage.
    pub(super) fn clear(&mut self) {
        self.entries.clear();
        self.next = BASE;
    }

    /// The depth of a plain `show`: above every sprite mapped so far.
    fn top(&mut self) -> i64 {
        let last = self.entries.last().map_or(i64::MIN, |(_, depth)| *depth);
        let depth = self.next.max(last + GAP);
        self.next = depth + GAP;
        depth
    }

    /// Keeps the list sorted by depth; equal depths keep mapping order.
    fn insert(&mut self, name: &str, depth: i64) {
        let position = self.entries.partition_point(|(_, shown)| *shown <= depth);
        self.entries.insert(position, (name.to_owned(), depth));
    }
}

/// The depth between two neighbours, floored so a collision resolves
/// downward: a tie keeps mapping order, putting the newly shown sprite
/// above the one it moved below.
fn midpoint(lower: i64, upper: i64) -> i64 {
    (lower + upper).div_euclid(2)
}

impl Mapper {
    /// Extracts a `behind`/`before` clause into its normalized target and
    /// direction. A clause whose target is not a plain name is dropped
    /// with a warning.
    pub(super) fn take_relative(
        &mut self,
        line: &Line,
        words: &mut Vec<&str>,
    ) -> Option<(String, bool)> {
        let index = words
            .iter()
            .position(|word| *word == "behind" || *word == "before")?;
        let behind = words[index] == "behind";
        if let Some(target) = words
            .get(index + 1)
            .and_then(|word| normalize_display_name(word))
        {
            words.drain(index..index + 2);
            Some((target, behind))
        } else {
            let taken = usize::from(words.get(index + 1).is_some());
            words.drain(index..index + 1 + taken);
            let keyword = if behind { "behind" } else { "before" };
            self.warn(
                line,
                &format!("`{keyword}` dropped; expected a character name"),
            );
            None
        }
    }

    /// Extracts the `onlayer` clause into its layer name. A clause whose
    /// target is not a plain name is dropped with a warning; an unknown
    /// layer name warns once per name and maps above every known layer.
    pub(super) fn take_layer(&mut self, line: &Line, words: &mut Vec<&str>) -> Option<String> {
        let index = words.iter().position(|word| *word == "onlayer")?;
        if let Some(name) = words
            .get(index + 1)
            .and_then(|word| normalize_display_name(word))
        {
            let known = KNOWN_LAYERS.iter().any(|(layer, _)| *layer == name);
            if !known && !self.warned_layers.contains(&name) {
                self.warned_layers.push(name.clone());
                self.warn(
                    line,
                    &format!("`{name}` is an unknown layer; mapped above the known layers"),
                );
            }
            words.drain(index..index + 2);
            Some(name)
        } else {
            let taken = usize::from(words.get(index + 1).is_some());
            words.drain(index..index + 1 + taken);
            self.warn(line, "`onlayer` dropped; expected a layer name");
            None
        }
    }

    /// The `zorder` clause a mapped `show` carries: the depth the sprite
    /// takes on the simulated display list, raised by its layer's band.
    /// Zero is the runtime default and is omitted; a depth outside the
    /// signed 32-bit range clamps with a warning.
    pub(super) fn depth_suffix(
        &mut self,
        line: &Line,
        character: &str,
        explicit: Option<i32>,
        relative: Option<(String, bool)>,
        layer: Option<String>,
    ) -> String {
        let depth = match (explicit, relative) {
            (Some(value), _) => self.depth.show_with(character, i64::from(value)),
            (None, Some((target, behind))) => self.depth.place(character, &target, behind),
            (None, None) => self.depth.show(character),
        };
        let depth = depth + layer.map_or(0, |name| layer_band(&name));
        let Ok(depth) = i32::try_from(depth) else {
            self.warn(line, "`zorder` clamped to the signed 32-bit range");
            return if depth > 0 {
                " zorder 2147483647".to_string()
            } else {
                " zorder -2147483648".to_string()
            };
        };
        if depth == 0 {
            String::new()
        } else {
            format!(" zorder {depth}")
        }
    }
}
