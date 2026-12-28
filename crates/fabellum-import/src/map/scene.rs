// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! `scene X:` blocks: a Ren'Py scene with an indented body of transform
//! properties and animation commands.

use crate::scan::Line;

use super::Mapper;

/// Transform properties Fabellum Script v0.1 supports (spec §4.3b).
const SUPPORTED_PROPS: [&str; 5] = ["xalign", "yalign", "zoom", "rotate", "alpha"];

impl Mapper {
    /// One line inside a `scene X:` block: collects transform properties
    /// (xalign, yalign, zoom, rotate, alpha) for later use. Animation
    /// commands (`linear`, `easein`, …) are not in Fabellum Script v0.1 and
    /// are warned about.
    pub(super) fn scene_block_prop(&mut self, line: &Line, keyword: &str, tail: &str) {
        // `truecenter` is Ren'Py's sub-position for the exact center of the
        // screen: xalign 0.5 yalign 0.5.
        if keyword == "truecenter" {
            self.scene_block_set_prop("xalign", "0.5");
            self.scene_block_set_prop("yalign", "0.5");
            return;
        }
        if !SUPPORTED_PROPS.contains(&keyword) {
            self.warn(
                line,
                &format!("`{keyword}` skipped; animation commands are not in Fabellum Script"),
            );
            return;
        }
        let value = tail.trim();
        // The value must be a finite number; the source spelling is kept.
        if !value.parse::<f64>().is_ok_and(f64::is_finite) {
            self.warn(line, &format!("`{keyword}` needs a numeric value"));
            return;
        }
        self.scene_block_set_prop(keyword, value);
    }

    /// Records one `keyword value` property line in the open `scene` block;
    /// a repeated property keeps its last value.
    fn scene_block_set_prop(&mut self, keyword: &str, value: &str) {
        if let Some((_, _, _, props)) = self.scene_block.as_mut() {
            let entry = format!("    {keyword} {value}");
            let prefix = format!("    {keyword} ");
            match props.iter().position(|prop| prop.starts_with(&prefix)) {
                Some(index) => props[index] = entry,
                None => props.push(entry),
            }
        }
    }

    /// Closes an open `scene X:` block: creates a transform from the
    /// collected properties and emits the scene statement with
    /// `at transform_name`.
    pub(super) fn close_scene_block(&mut self) {
        let Some((number, indent, image, props)) = self.scene_block.take() else {
            return;
        };
        // The closed block emits a scene: the simulated display list resets.
        self.depth.clear();
        let line = Line {
            number,
            indent,
            text: String::new(),
        };
        if props.is_empty() {
            // No supported properties found, emit scene without transform
            self.emit_display(&line, &format!("scene {image}"), false);
            return;
        }
        // Generate a unique transform name based on the index
        let transform_name = format!("scene_transform_{}", self.transforms.len());
        let mut transform_lines = vec![format!("transform {transform_name}:")];
        transform_lines.extend(props);
        self.transforms.push(transform_lines.join("\n"));
        // Emit scene with the transform
        self.emit_display(&line, &format!("scene {image} at {transform_name}"), false);
    }
}
