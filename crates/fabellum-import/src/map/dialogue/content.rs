// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Player-facing text. Asset paths and identifiers have no text tags.

use super::{Line, Mapper};
use crate::text::normalize_string;

impl Mapper {
    pub(super) fn speech(&mut self, line: &Line, speaker: &str, text: &str) {
        self.speech_indent = Some(line.indent);
        self.emit(line, &format!("{speaker} {text}"));
    }

    pub(super) fn extend_speech(&mut self, line: &Line, text: &str) {
        if self.speech_indent != Some(line.indent) {
            self.warn(
                line,
                "extend skipped without adjacent dialogue in the same block",
            );
            return;
        }
        let Some(previous) = self.out.last_mut() else {
            return;
        };
        let Some(quote) = previous.pop() else { return };
        // Keep the first literal's delimiter. Existing escape pairs are
        // already valid inside either kind of quoted Fabellum string.
        let mut chars = text[1..text.len() - 1].chars();
        while let Some(ch) = chars.next() {
            if ch == quote {
                previous.push('\\');
            }
            previous.push(ch);
            if ch == '\\'
                && let Some(next) = chars.next()
            {
                previous.push(next);
            }
        }
        previous.push(quote);
    }

    pub(in crate::map) fn text_literal(&mut self, line: &Line, text: &str) -> String {
        if !text.contains(['\\', '[', '{']) {
            return text.to_owned();
        }
        let mut out = String::with_capacity(text.len());
        let mut chars = text.chars().peekable();
        let mut markup = false;
        let mut interpolation = false;
        let mut named = false;
        while let Some(ch) = chars.next() {
            match ch {
                '\\' => match chars.next() {
                    Some('a') => out.push('\u{7}'),
                    Some('b') => out.push('\u{8}'),
                    Some('f') => out.push('\u{c}'),
                    Some('v') => out.push('\u{b}'),
                    Some('N') if chars.peek() == Some(&'{') => {
                        let mut name = String::new();
                        for c in chars.by_ref() {
                            name.push(c);
                            if c == '}' {
                                break;
                            }
                        }
                        if name == "{SPACE}" {
                            out.push(' ');
                        } else {
                            named = true;
                            out.push_str("\\N");
                            out.push_str(&name);
                        }
                    }
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                },
                '[' | '{' => {
                    if chars.next_if_eq(&ch).is_none() {
                        markup |= ch == '{';
                        interpolation |= ch == '[';
                    }
                    out.push(ch);
                }
                _ => out.push(ch),
            }
        }
        if markup {
            self.warn(line, "unsupported text markup kept literally");
        }
        if interpolation {
            self.warn(line, "unsupported interpolation kept literally");
        }
        if named {
            self.warn(line, "unsupported Unicode name kept literally");
        }
        normalize_string(&out)
    }
}
