// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! `transform` block mapping (spec §4.3b, §8): Ren'Py's reusable placements
//! become Fabellum's static `transform` definitions. Blocks are hoisted to
//! the top of the output like image definitions, because Fabellum allows
//! transform definitions only at the top level.

use std::collections::HashSet;

use crate::Diagnostic;
use crate::scan::Line;
use crate::text::{is_definition_name, split_first_word};

use super::Mapper;

/// The transform properties Fabellum Script v0.1 supports (spec §4.3b).
const SUPPORTED_PROPS: [&str; 9] = [
    "xalign", "yalign", "xpos", "xanchor", "ypos", "yanchor", "zoom", "rotate", "alpha",
];

/// Ren'Py's built-in placements (`renpy/common/00definitions.rpy`): the
/// static positions, each as the property lines its `transform` block
/// emits. Fabellum's placement properties follow Ren'Py semantics
/// (spec §4.3b), so each placement has an exact equivalent as a static
/// `transform` block; [`Mapper::place_builtin`] hoists one the first time
/// a statement references the name.
///
/// The eight aligning placements use Fabellum's `xalign`/`yalign`
/// convention. The two off-screen placements carry Ren'Py's off-edge
/// geometry verbatim — `offscreenleft` anchors the sprite's right edge
/// (`xanchor 1`) at `xpos 0`, so the sprite sits fully outside the left
/// screen edge; `offscreenright` mirrors it — with the same centered
/// vertical alignment as `left`/`right`, so a sprite slides in without
/// a vertical jump.
const BUILTIN_PLACEMENTS: [(&str, &[(&str, f64)]); 10] = [
    ("left", &[("xalign", 0.0), ("yalign", 0.5)]),
    ("right", &[("xalign", 1.0), ("yalign", 0.5)]),
    ("center", &[("xalign", 0.5), ("yalign", 0.5)]),
    ("truecenter", &[("xalign", 0.5), ("yalign", 0.5)]),
    ("topleft", &[("xalign", 0.0), ("yalign", 0.0)]),
    ("topright", &[("xalign", 1.0), ("yalign", 0.0)]),
    ("bottomleft", &[("xalign", 0.0), ("yalign", 1.0)]),
    ("bottomright", &[("xalign", 1.0), ("yalign", 1.0)]),
    (
        "offscreenleft",
        &[("xanchor", 1.0), ("xpos", 0.0), ("yalign", 0.5)],
    ),
    (
        "offscreenright",
        &[("xanchor", 0.0), ("xpos", 1.0), ("yalign", 0.5)],
    ),
];

/// True when `name` is one of Ren'Py's built-in placements.
pub(super) fn is_builtin_placement(name: &str) -> bool {
    BUILTIN_PLACEMENTS.iter().any(|(placed, _)| *placed == name)
}

/// Names of the `transform` blocks that emit at least one property.
///
/// `show ... at NAME` maps only names from this set: a block whose properties
/// are all unsupported is skipped, so referencing it would leave a dangling
/// name. (Ren'Py's built-in placements are not in this set — they are not
/// project blocks; [`Mapper::place_builtin`] covers them at reference time.)
/// The scan mirrors [`Mapper::line`]: config bodies that Mapper skips
/// (python, screen, style, `init python`) are not scanned either, while
/// plain `init` bodies are.
pub(crate) fn emitted_transform_names(lines: &[Line]) -> HashSet<String> {
    let mut names = HashSet::new();
    let mut skip_from: Option<usize> = None;
    let mut skip_init = false;
    let mut index = 0;
    while index < lines.len() {
        let line = &lines[index];
        index += 1;
        if let Some(header) = skip_from
            && line.indent > header
        {
            if !skip_init {
                continue;
            }
            // Inside a plain `init` block: Mapper maps transforms there, so
            // this pre-pass must see them too.
        } else {
            skip_from = None;
            skip_init = false;
        }
        let (keyword, tail) = split_first_word(&line.text);
        match keyword {
            "transform" => {
                let name = transform_name(tail);
                if !is_definition_name(&name) {
                    continue;
                }
                // The block emits iff it holds at least one supported
                // property line; its body is every line indented deeper
                // than the header.
                let mut emitted = false;
                while index < lines.len() && lines[index].indent > line.indent {
                    let (prop, rest) = split_first_word(&lines[index].text);
                    if is_supported_prop(prop, rest) {
                        emitted = true;
                    }
                    index += 1;
                }
                if emitted {
                    names.insert(name);
                }
            }
            "python" | "screen" | "style" | "init" if line.text.ends_with(':') => {
                skip_from = Some(line.indent);
                let sub = tail
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_end_matches(':');
                skip_init = keyword == "init" && sub != "python";
            }
            _ => {}
        }
    }
    names
}

/// Extracts the name from everything after the `transform` keyword,
/// dropping an optional trailing colon and surrounding spaces.
fn transform_name(tail: &str) -> String {
    let trimmed = tail.trim();
    trimmed
        .strip_suffix(':')
        .unwrap_or(trimmed)
        .trim()
        .to_string()
}

/// Splits a transform property line into `(name, value)` pairs.
///
/// Ren'Py packs several properties onto one line (`xpos 0.3 xanchor 0.5`),
/// while Fabellum Script takes one per line, so the importer expands a line
/// into its pairs. A line is a property list only when every word alternates
/// name and value, every name is supported, and every value is a finite
/// number; anything else — an ATL command (`linear 1.0 xalign 0.5`), an
/// expression (`xpos 0.5 + 0.1`), or a malformed line — yields `None` and is
/// skipped whole, so a partial or wrong value never leaks into the output.
fn property_list(keyword: &str, tail: &str) -> Option<Vec<(String, f64)>> {
    if !SUPPORTED_PROPS.contains(&keyword) {
        return None;
    }
    let mut words = std::iter::once(keyword).chain(tail.split_whitespace());
    let mut pairs = Vec::new();
    while let Some(name) = words.next() {
        // An odd word count leaves a name without a value: not a property list.
        let value = words.next()?;
        if !SUPPORTED_PROPS.contains(&name) {
            return None;
        }
        let number = value.parse::<f64>().ok().filter(|n| n.is_finite())?;
        pairs.push((name.to_string(), number));
    }
    Some(pairs)
}

/// True when `keyword` + `tail` contributes at least one property — the same
/// acceptance test [`Mapper::transform_prop`] applies when emitting the line.
fn is_supported_prop(keyword: &str, tail: &str) -> bool {
    property_list(keyword, tail).is_some()
}

impl Mapper {
    /// Hoists a built-in placement the first time a statement references it:
    /// later references reuse the definition. A name that is not a built-in
    /// placement does nothing — a project-defined transform of the same name
    /// never reaches this method, because its own block already emits.
    pub(super) fn place_builtin(&mut self, name: &str) {
        let Some(&(_, props)) = BUILTIN_PLACEMENTS
            .iter()
            .find(|(placed, _)| *placed == name)
        else {
            return;
        };
        if !self.placed_builtins.insert(name.to_string()) {
            return;
        }
        self.transforms.push(format!("transform {name}:"));
        for (prop, value) in props {
            self.transforms.push(format!("    {prop} {value}"));
        }
    }

    /// `transform NAME:` — a reusable placement (spec §4.3b). Property lines
    /// are collected into a buffer; the block is hoisted with the image
    /// definitions when at least one property maps. Malformed headers and
    /// aliases are skipped with a warning; a trailing colon opens a block,
    /// so the body is skipped with it.
    pub(super) fn transform(&mut self, line: &Line, tail: &str) {
        let name = transform_name(tail);
        if !is_definition_name(&name) {
            self.warn(line, "`transform` skipped; expected `transform NAME:`");
            if tail.trim().ends_with(':') {
                self.skip_from = Some(line.indent);
            }
            return;
        }
        self.transform_block = Some((line.indent, line.number, name, Vec::new()));
    }

    /// One line inside a `transform` block: expands it into its static
    /// Fabellum properties (a line may pack several, Ren'Py-style), warns
    /// about anything that is not a clean property list. Values are
    /// normalized through `f64`'s Display, so `2.0` becomes `2` and `1e3`
    /// becomes `1000` — both lex fine in Fabellum Script.
    pub(super) fn transform_prop(&mut self, line: &Line, keyword: &str, tail: &str) {
        if let Some(pairs) = property_list(keyword, tail) {
            for (name, number) in pairs {
                self.push_transform_prop(&name, number);
            }
        } else {
            let message = if SUPPORTED_PROPS.contains(&keyword) {
                format!("transform property `{keyword}` skipped; expected a numeric value")
            } else {
                format!(
                    "transform property `{keyword}` skipped; only {} are supported",
                    SUPPORTED_PROPS.join(", ")
                )
            };
            self.warn(line, &message);
        }
    }

    /// Records one property in the block being collected, replacing an
    /// earlier property of the same name in place. A property set more than
    /// once — most often by an `on show:` and an `on hide:` sub-block both
    /// naming `alpha` — must not produce a duplicated field (Rust E0062);
    /// Ren'Py lets the later property win, so the last value is the sprite's
    /// resting state.
    fn push_transform_prop(&mut self, keyword: &str, number: f64) {
        let Some((_, _, _, props)) = self.transform_block.as_mut() else {
            return;
        };
        let entry = format!("    {keyword} {number}");
        let prefix = format!("    {keyword} ");
        match props.iter().position(|prop| prop.starts_with(&prefix)) {
            Some(index) => props[index] = entry,
            None => props.push(entry),
        }
    }

    /// Ends the `transform` block being collected: hoists it when at least
    /// one property mapped, warns otherwise (Fabellum rejects empty blocks,
    /// and animated properties are not in Fabellum Script yet).
    pub(super) fn close_transform_block(&mut self) {
        let Some((_, number, name, props)) = self.transform_block.take() else {
            return;
        };
        if props.is_empty() {
            self.warnings.push(Diagnostic {
                file: None,
                line: number,
                message: format!(
                    "`transform {name}` skipped; no supported properties \
                     (animated transforms are not in Fabellum Script yet)"
                ),
            });
            return;
        }
        self.transforms.push(format!("transform {name}:"));
        self.transforms.extend(props);
    }
}
