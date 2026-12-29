// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Dialogue lines: bare strings (narration and menu captions) and
//! `speaker "text"` lines.

use crate::scan::Line;
use crate::text::{
    find_string_span, is_definition_name, is_ident_start, normalize_strings, quote_open,
    split_first_word,
};

use super::Mapper;
use super::condition;

mod content;

impl Mapper {
    pub(super) fn other(&mut self, line: &Line) {
        if line.text.starts_with('"') || line.text.starts_with('\'') {
            self.string_line(line);
        } else if is_ident_start(&line.text) {
            self.dialogue(line);
        } else {
            self.error(line, &format!("unsupported statement `{}`", line.text));
        }
    }

    fn string_line(&mut self, line: &Line) {
        let Some((string, _, end)) = find_string_span(&line.text) else {
            if quote_open(&line.text) {
                // The string continues on the next line; `line` joins the
                // pair before dispatch.
                self.join_dialogue(line);
                return;
            }
            self.error(line, "expected a string");
            return;
        };
        // Ren'Py escapes that Fabellum cannot lex raw (`\%` and friends) are
        // rewritten to their Fabellum form before the string is emitted.
        let string = self.text_literal(line, string);
        let after = line.text[end..].trim();
        if after.is_empty() {
            // A bare string deeper than the innermost menu's child level
            // sits inside a choice body: there it is narration, not the
            // caption (AUD-07).
            if self
                .menus
                .last()
                .is_some_and(|menu| menu.child_indent.is_some_and(|child| line.indent > child))
            {
                self.clear_last_display();
                self.speech(line, "narrator", &string);
                return;
            }
            if let Some(menu) = self.menus.last_mut() {
                // A bare string at the menu's child level is its caption
                // above the choices (spec §4.5); a menu carries at most one,
                // like the say menuitem, so a second one is dropped with a
                // warning.
                if menu.caption_taken {
                    self.warn(line, "extra menu caption dropped; a menu has one caption");
                    return;
                }
                menu.caption_taken = true;
                self.emit(line, &string);
                return;
            }
            self.clear_last_display();
            self.speech(line, "narrator", &string);
        } else if after == ":" {
            self.emit(line, &format!("{string}:"));
        } else if after.starts_with('"') || after.starts_with('\'') {
            // Ren'Py's `"character" "dialogue"` syntax: the character name
            // is quoted. Map it to the same `character "dialogue"` as the
            // unquoted form. Ren'Py allows any string as a speaker name, but
            // Fabellum requires a valid identifier; skip with a warning if
            // the name is not a valid identifier.
            let speaker = &string[1..string.len() - 1]; // Remove quotes
            if is_definition_name(speaker) {
                self.clear_last_display();
                if let Some((literal, _, end)) = find_string_span(after) {
                    let text = self.text_literal(line, literal);
                    if !after[end..].trim().is_empty() {
                        self.warn(line, "trailing content dropped from dialogue");
                    }
                    self.speech(line, speaker, &text);
                } else {
                    self.error(line, "unterminated quoted dialogue");
                }
            } else {
                self.warn(
                    line,
                    "line skipped; quoted speaker is not a valid identifier",
                );
            }
        } else {
            let after = normalize_strings(after);
            let (word, rest) = split_first_word(&after);
            if word == "if" && rest.ends_with(':') {
                // `after` is already normalized above; the condition is
                // extracted from it as-is (spec §4.5).
                let condition = rest.strip_suffix(':').unwrap_or(rest).trim();
                if condition.is_empty() {
                    self.warn(
                        line,
                        "choice condition dropped; the choice is always available",
                    );
                    self.emit(line, &format!("{string}:"));
                } else if condition::is_fabellum(condition) {
                    self.emit(line, &format!("{string} if {condition}:"));
                    self.note_reads(condition);
                } else {
                    self.warn(
                        line,
                        "choice condition dropped; the condition is not a Fabellum expression",
                    );
                    self.emit(line, &format!("{string}:"));
                }
            } else if word == "with" {
                self.warn(line, "`with` dropped from narration");
                self.clear_last_display();
                self.speech(line, "narrator", &string);
            } else {
                self.error(line, &format!("unsupported `{after}` after a string"));
            }
        }
    }

    fn dialogue(&mut self, line: &Line) {
        let Some((string, start, end)) = find_string_span(&line.text) else {
            if quote_open(&line.text) {
                self.join_dialogue(line);
                return;
            }
            self.error(line, &format!("unsupported statement `{}`", line.text));
            return;
        };
        // The speaker and any attributes are everything before the string.
        // Slicing the prefix at the string's start (rather than at the first
        // token's length) keeps multi-line continuations such as
        // `yes_action=ShowMenu('save')` — whose first token runs past the
        // opening quote — from panicking on an inverted byte range.
        let string = self.text_literal(line, string);
        let before = &line.text[..start];
        let mut words = before.split_whitespace();
        let Some(character) = words.next() else {
            self.error(line, &format!("unsupported statement `{}`", line.text));
            return;
        };
        if !character.chars().all(|c| c.is_alphanumeric() || c == '_') {
            self.warn(line, "line skipped; not a dialogue speaker");
            return;
        }
        let mut extras: Vec<&str> = words.collect();
        // Ren'Py's `speaker @ attribute "text"` syntax: `@` separates the
        // speaker from the sprite attributes; Fabellum `show` takes the
        // attribute directly (spec §4.3a), so the separator is dropped.
        if extras.first().copied() == Some("@") {
            extras.remove(0);
        }
        let tail = line.text[end..].trim();
        if character == "extend" {
            if !extras.is_empty() || !tail.is_empty() {
                self.warn(line, "extend attributes dropped");
            }
            self.extend_speech(line, &string);
            return;
        }
        if let Some(expr) = extras.first() {
            // The attribute becomes the sprite expression in `show`. Fabellum
            // Script can only lex plain identifier names, so a digit-leading
            // or otherwise invalid attribute (DDLC's `4p`, `5c`) is dropped
            // and the sprite is shown without it, rather than emitted as
            // output that would not compile.
            if is_definition_name(expr) {
                if extras.len() > 1 || !tail.is_empty() {
                    self.warn(line, "extra dialogue attributes dropped");
                }
                self.emit(line, &format!("show {character} {expr}"));
            } else {
                self.warn(
                    line,
                    &format!(
                        "`show` attribute `{expr}` dropped; sprite names must be plain identifiers"
                    ),
                );
                self.emit(line, &format!("show {character}"));
            }
        } else if !tail.is_empty() {
            self.warn(line, "`with` dropped from dialogue");
        }
        self.clear_last_display();
        self.speech(line, character, &string);
    }
}

#[cfg(test)]
mod tests {
    use crate::import;

    #[test]
    fn extend_only_joins_an_adjacent_line_in_the_same_block() {
        let result = import(
            r#"label start:
    extend "orphan"
    "a"
    pause
    extend "after pause"
    if 1 == 1:
        "branch"
    extend "outside"
    "mei" 'say'
    extend " it's"
    extend ' done'
"#,
        )
        .unwrap();
        assert_eq!(
            result.script,
            "label start:\n    narrator \"a\"\n    pause\n    if 1 == 1:\n        narrator \"branch\"\n    mei 'say it\\'s done'\n"
        );
        assert_eq!(
            result
                .warnings
                .iter()
                .filter(|w| w.message.contains("extend"))
                .map(|w| w.line)
                .collect::<Vec<_>>(),
            [2, 5, 8]
        );
    }

    #[test]
    fn literal_markers_and_backslashes_do_not_raise_warnings() {
        let result = import(
            r#"label start:
    "escaped [[name] {{b} \\b \\N plain"
"#,
        )
        .unwrap();
        assert_eq!(
            result.script,
            r#"label start:
    narrator "escaped [name] {b} \\b \\N plain"
"#
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn unsupported_names_and_markup_are_visible_in_diagnostics() {
        let result = import(
            r#"translate ru strings:
    old "hi"
    new "[who] {b}hi{/b}"
label start:
    menu:
        "\N{UNKNOWN NAME}":
            pass
"#,
        )
        .unwrap();
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.line == 3 && w.message.contains("interpolation"))
        );
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.line == 6 && w.message.contains("Unicode"))
        );
        assert!(result.script.contains(r"\\N{UNKNOWN NAME}"));
    }

    #[test]
    fn a_fabellum_menu_choice_condition_is_kept() {
        let result = import(
            r#"label start:
    $ trust = 0
    menu:
        "go" if trust > 5:
            pass
"#,
        )
        .unwrap();
        assert_eq!(
            result.script,
            "label start:\n    let trust = 0\n    menu:\n        \"go\" if trust > 5:\n            pass\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_non_fabellum_menu_choice_condition_is_dropped() {
        let result = import(
            r#"label start:
    menu:
        "go" if trust is None:
            pass
"#,
        )
        .unwrap();
        assert_eq!(
            result.script,
            "label start:\n    menu:\n        \"go\":\n            pass\n"
        );
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.line == 3 && w.message.contains("not a Fabellum expression")),
            "{:?}",
            result.warnings
        );
    }
}

#[test]
fn imported_control_characters_remain_readable_in_source() {
    let source = r#"image bg room = "art\bg.png"
label start:
    "a\a\b\f\v"
"#;
    let result = crate::import(source).unwrap();
    assert_eq!(
        result.script,
        r#"image room = "art\\bg.png"
label start:
    narrator "a\a\b\f\v"
"#
    );
}
