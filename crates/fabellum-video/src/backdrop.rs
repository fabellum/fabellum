// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Scene backdrops: a name-to-color map until real art assets land (v0.1).

use macroquad::prelude::Color;

/// Placeholder palette for scenes and sprites without art yet.
pub(crate) const PLACEHOLDERS: [Color; 6] = [
    Color::new(0.20, 0.24, 0.30, 1.0),
    Color::new(0.30, 0.22, 0.20, 1.0),
    Color::new(0.18, 0.28, 0.22, 1.0),
    Color::new(0.26, 0.26, 0.18, 1.0),
    Color::new(0.22, 0.18, 0.28, 1.0),
    Color::new(0.16, 0.20, 0.26, 1.0),
];

/// Background color for a scene: fixed map for known scenes, deterministic
/// placeholder otherwise.
pub(crate) fn scene_color(name: &str) -> Color {
    match name {
        "street" => Color::new(0.10, 0.10, 0.20, 1.0),
        "office" => Color::new(0.25, 0.20, 0.15, 1.0),
        "rooftop" => Color::new(0.05, 0.10, 0.25, 1.0),
        _ => placeholder_color(name),
    }
}

/// Deterministic placeholder color (FNV-1a hash over the name).
pub(crate) fn placeholder_color(name: &str) -> Color {
    let mut hash: u32 = 2_166_136_261;
    for byte in name.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    PLACEHOLDERS[usize::try_from(hash).unwrap_or(0) % PLACEHOLDERS.len()]
}

#[cfg(test)]
mod tests {
    use super::{PLACEHOLDERS, placeholder_color, scene_color};
    use macroquad::prelude::Color;

    #[test]
    fn known_scenes_have_fixed_colors() {
        assert_eq!(scene_color("street"), Color::new(0.10, 0.10, 0.20, 1.0));
        assert_eq!(scene_color("office"), Color::new(0.25, 0.20, 0.15, 1.0));
        assert_eq!(scene_color("rooftop"), Color::new(0.05, 0.10, 0.25, 1.0));
    }

    #[test]
    fn unknown_scenes_get_a_deterministic_placeholder() {
        assert_eq!(scene_color("kitchen"), scene_color("kitchen"));
        assert!(PLACEHOLDERS.contains(&scene_color("kitchen")));
        assert_eq!(placeholder_color("mei"), placeholder_color("mei"));
    }
}
