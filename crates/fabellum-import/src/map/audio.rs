// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Audio and timing statements: `play`, `voice`, `stop`, and `pause`.

use crate::scan::Line;
use crate::text::{find_string_span, is_fbl_number, is_ident_start, normalize_string};

use super::{Mapper, condition};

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
            self.play_dynamic(line, kind, tail);
            return;
        };
        let before: Vec<&str> = tail[..start].split_whitespace().skip(1).collect();
        let after: Vec<&str> = tail[end..].split_whitespace().collect();
        let fades = if kind == "sound" {
            if !after.is_empty() {
                self.warn(line, "extra `play` details dropped");
            }
            String::new()
        } else {
            self.fades(line, &after, true)
        };
        if !before.is_empty() {
            self.warn(line, "extra `play` details dropped");
        }
        self.emit(line, &format!("{kind} {}{fades}", normalize_string(string)));
    }

    /// Maps a Ren'Py audio name that is not a string literal — a variable
    /// or expression, typically set in a `python:` block the import skips —
    /// onto a Fabellum computed name (spec §4.11). The names it reads
    /// become phantom `let` declarations when nothing introduces them, the
    /// same way an undeclared condition read does.
    fn play_dynamic(&mut self, line: &Line, kind: &str, tail: &str) {
        let words: Vec<&str> = tail.split_whitespace().skip(1).collect();
        let split = words
            .iter()
            .position(|word| matches!(*word, "fadein" | "fadeout"))
            .unwrap_or(words.len());
        let expr = words[..split].join(" ");
        let after = &words[split..];
        if expr.is_empty() || !is_ident_start(&expr) || !condition::is_fabellum(&expr) {
            self.warn(
                line,
                "`play` skipped; only literal file paths and Fabellum expressions map",
            );
            return;
        }
        let found = condition::reads(&expr, &self.kinds);
        for (name, _) in &found {
            self.remember_kind(name, condition::ReadKind::Str);
        }
        self.reads.extend(
            found
                .into_iter()
                .map(|(name, _)| (name, condition::ReadKind::Str)),
        );
        let fades = if kind == "sound" {
            if !after.is_empty() {
                self.warn(line, "extra `play` details dropped");
            }
            String::new()
        } else {
            self.fades(line, after, true)
        };
        self.emit(line, &format!("{kind} {expr}{fades}"));
    }

    fn fades(&mut self, line: &Line, mut words: &[&str], playing: bool) -> String {
        use std::fmt::Write as _;
        let mut result = String::new();
        let (mut incoming, mut outgoing) = (false, false);
        while let Some((&name, rest)) = words.split_first() {
            let seen = match name {
                "fadein" if playing => &mut incoming,
                "fadeout" => &mut outgoing,
                _ => {
                    self.warn(
                        line,
                        &format!("extra audio details dropped starting at {name}"),
                    );
                    break;
                }
            };
            words = rest;
            let Some((&value, tail)) = words.split_first() else {
                self.warn(line, &format!("{name} needs a duration"));
                break;
            };
            if matches!(value, "fadein" | "fadeout") {
                self.warn(line, &format!("{name} needs a duration"));
                continue;
            }
            words = tail;
            let literal = value.replace('_', "");
            if *seen
                || !is_fbl_number(value)
                || !value.starts_with(|c: char| c.is_ascii_digit())
                || !literal.parse::<f64>().is_ok_and(|seconds| {
                    seconds <= f64::from(std::time::Duration::MAX.as_secs_f32().next_down())
                })
            {
                self.warn(
                    line,
                    &format!("invalid or duplicate {name} {value} dropped"),
                );
                continue;
            }
            *seen = true;
            write!(result, " {name} {value}").unwrap();
        }
        result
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
            Some(channel @ ("music" | "ambient" | "sound")) => {
                let fadeout = self.fades(line, &words.collect::<Vec<_>>(), false);
                self.emit(line, &format!("{channel} stop{fadeout}"));
            }
            Some(other) => self.warn(
                line,
                &format!("`stop {other}` skipped, expected music, ambient or sound"),
            ),
            None => self.warn(line, "`stop` skipped, expected music, ambient or sound"),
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
