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
        let Some((path, names, options)) = audio_path(tail[kind.len()..].trim_start()) else {
            self.warn(
                line,
                "play skipped, expected a string path or Fabellum expression",
            );
            return;
        };
        for name in names {
            self.remember_kind(name, condition::ReadKind::Str);
            self.reads.push((name.to_owned(), condition::ReadKind::Str));
        }
        let fades = if kind == "sound" {
            if !options.is_empty() {
                self.warn(line, "extra `play` details dropped");
            }
            String::new()
        } else {
            let words = options
                .split_whitespace()
                .filter(|w| *w != "loop")
                .collect::<Vec<_>>();
            self.fades(line, &words, true)
        };
        self.emit(line, &format!("{kind} {path}{fades}"));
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

/// Parse the full path before recording any reads. A quote inside a lookup
/// or a conditional expression must never become a standalone file name.
fn audio_path(mut rest: &str) -> Option<(String, Vec<&str>, &str)> {
    let mut path = String::new();
    let mut names = Vec::new();
    let mut depth = 0;
    loop {
        while let Some(tail) = rest.strip_prefix('(') {
            depth += 1;
            path.push('(');
            rest = tail.trim_start();
        }
        if rest.starts_with(['"', '\'']) {
            let (literal, _, end) = find_string_span(rest)?;
            path.push_str(&normalize_string(literal));
            rest = &rest[end..];
        } else if is_ident_start(rest) {
            let end = rest
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            let name = &rest[..end];
            if matches!(
                name,
                "True" | "False" | "None" | "stop" | "if" | "else" | "not" | "and" | "or"
            ) {
                return None;
            }
            path.push_str(name);
            names.push(name);
            rest = &rest[end..];
        } else {
            return None;
        }
        rest = rest.trim_start();
        while let Some(tail) = rest.strip_prefix(')') {
            if depth == 0 {
                return None;
            }
            depth -= 1;
            path.push(')');
            rest = tail.trim_start();
        }
        if let Some(tail) = rest.strip_prefix('+') {
            path.push_str(" + ");
            rest = tail.trim_start();
            continue;
        }
        let option = rest.split_whitespace().next();
        return (depth == 0
            && matches!(
                option,
                None | Some(
                    "fadein"
                        | "fadeout"
                        | "loop"
                        | "noloop"
                        | "volume"
                        | "if_changed"
                        | "synchro"
                        | "relative"
                )
            ))
        .then_some((path, names, rest));
    }
}
