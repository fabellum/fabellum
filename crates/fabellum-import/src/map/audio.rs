// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Audio and timing statements: `play`, `voice`, `stop`, and `pause`.

use crate::scan::Line;
use crate::text::{find_string_span, normalize_string};

use super::Mapper;

impl Mapper {
    pub(super) fn play(&mut self, line: &Line, tail: &str) {
        let mut words = tail.split_whitespace();
        let Some(kind) = words.next() else {
            self.error(line, "`play` needs music or sound");
            return;
        };
        if kind != "music" && kind != "sound" {
            self.warn(line, "`play` skipped; only music and sound are supported");
            return;
        }
        let Some((string, start, end)) = find_string_span(tail) else {
            self.warn(
                line,
                "`play` skipped; only literal file paths map, dynamic audio names do not",
            );
            return;
        };
        let before: Vec<&str> = tail[..start].split_whitespace().skip(1).collect();
        let after: Vec<&str> = tail[end..].split_whitespace().collect();
        if !before.is_empty() || !after.is_empty() {
            self.warn(line, "extra `play` details dropped");
        }
        self.emit(line, &format!("{kind} {}", normalize_string(string)));
    }

    pub(super) fn voice_(&mut self, line: &Line, tail: &str) {
        let Some((string, start, end)) = find_string_span(tail) else {
            self.error(line, "`voice` needs a file path");
            return;
        };
        let before: Vec<&str> = tail[..start].split_whitespace().collect();
        let after: Vec<&str> = tail[end..].split_whitespace().collect();
        if !before.is_empty() || !after.is_empty() {
            self.warn(line, "extra `voice` details dropped");
        }
        self.emit(line, &format!("voice {}", normalize_string(string)));
    }

    pub(super) fn stop(&mut self, line: &Line, tail: &str) {
        match tail.split_whitespace().next() {
            Some("music") => self.emit(line, "music stop"),
            Some(other) => self.warn(
                line,
                &format!("`stop {other}` skipped; Fabellum sounds are one-shots"),
            ),
            None => self.warn(line, "`stop` skipped; Fabellum sounds are one-shots"),
        }
    }

    /// Maps Ren'Py `pause [duration] [hard]` to the Fabellum pause
    /// (spec §8). `hard` blocks skipping in Ren'Py; Fabellum pauses can
    /// always be skipped, so the modifier is dropped with a warning.
    pub(super) fn pause(&mut self, line: &Line, tail: &str) {
        let mut words = tail.split_whitespace();
        let Some(word) = words.next() else {
            self.emit(line, "pause");
            return;
        };
        if word == "hard" {
            self.warn(line, "`hard` dropped; Fabellum pauses can be skipped");
            self.emit(line, "pause");
            return;
        }
        let Ok(duration) = word.parse::<f64>() else {
            self.warn(
                line,
                &format!("`pause` skipped; `{word}` is not a literal duration"),
            );
            return;
        };
        if !duration.is_finite() || duration <= 0.0 {
            self.error(line, "`pause` needs a positive duration");
            return;
        }
        match words.collect::<Vec<_>>().as_slice() {
            [] => {}
            ["hard"] => self.warn(line, "`hard` dropped; Fabellum pauses can be skipped"),
            _ => self.warn(line, "extra `pause` details dropped"),
        }
        self.emit(line, &format!("pause {word}"));
    }
}
