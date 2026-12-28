// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Audio and timing statements: `play`, `voice`, `stop`, and `pause`.

use crate::scan::Line;
use crate::text::{find_string_span, is_fbl_number, normalize_string};

use super::Mapper;

impl Mapper {
    pub(super) fn play(&mut self, line: &Line, tail: &str) {
        let mut words = tail.split_whitespace();
        let Some(kind) = words.next() else {
            self.error(line, "`play` needs music, sound, or ambient");
            return;
        };
        if kind != "music" && kind != "sound" && kind != "ambient" {
            self.warn(
                line,
                "`play` skipped; only music, sound, and ambient are supported",
            );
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
        // `play music "x" fadeout N` crossfades onto the new track; the
        // suffix only maps on the looping channels (Ren'Py has no fading
        // one-shot sounds), and `fadeout_suffix` reports malformed suffixes.
        let mut fadeout = String::new();
        let leftover = if (kind == "music" || kind == "ambient")
            && matches!(after.as_slice(), ["fadeout", ..])
        {
            fadeout = self.fadeout_suffix(line, &after);
            Vec::new()
        } else {
            after
        };
        if !before.is_empty() || !leftover.is_empty() {
            self.warn(line, "extra `play` details dropped");
        }
        self.emit(
            line,
            &format!("{kind} {}{fadeout}", normalize_string(string)),
        );
    }

    /// Reads a `fadeout N` suffix from words that start with `fadeout`:
    /// with a literal `N` it returns the suffix to emit (`" fadeout N"`);
    /// a malformed suffix warns and maps nothing.
    fn fadeout_suffix(&mut self, line: &Line, rest: &[&str]) -> String {
        match rest {
            ["fadeout", number] if is_fbl_number(number) => {
                format!(" fadeout {number}")
            }
            ["fadeout", other] => {
                self.warn(
                    line,
                    &format!("`fadeout {other}` dropped; only literal durations map"),
                );
                String::new()
            }
            ["fadeout"] => {
                self.warn(line, "`fadeout` dropped; it needs a duration");
                String::new()
            }
            _ => {
                self.warn(line, "`fadeout` suffix dropped; only `fadeout N` maps");
                String::new()
            }
        }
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
        let mut words = tail.split_whitespace();
        match words.next() {
            Some(channel) if channel == "music" || channel == "ambient" => {
                // `stop <channel> fadeout N` ramps the track down while it
                // stops; malformed suffixes warn and map a plain stop.
                let rest: Vec<&str> = words.collect();
                let fadeout = if matches!(rest.as_slice(), ["fadeout", ..]) {
                    self.fadeout_suffix(line, &rest)
                } else {
                    if !rest.is_empty() {
                        self.warn(line, &format!("extra `stop {channel}` details dropped"));
                    }
                    String::new()
                };
                self.emit(line, &format!("{channel} stop{fadeout}"));
            }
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
