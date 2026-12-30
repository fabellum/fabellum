// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Displayable statements: `scene`, `show`, `hide` — sprites, placements,
//! and transitions (spec §4.3, §6).

use crate::scan::Line;
use crate::text::{delim_balance, is_definition_name, normalize_display_name, take_transition};

use super::tags::TagClause;
use super::transform::is_builtin_placement;
use super::{Mapper, POSITION_WORDS};

/// Lowercases Ren'Py's capitalized `None` instant-switch transition to
/// Fabellum's standard lowercase `none` name (spec §6); any other
/// transition name is kept as written.
fn standard_transition(name: &str) -> String {
    if name == "None" {
        "none".to_string()
    } else {
        name.to_string()
    }
}

/// Splits a `scene` header's words into the image-name words and the
/// clause remainder. Ren'Py joins every word of a scene name into one
/// image key, so the name runs up to the first `at`/`with` clause; the
/// `bg`/`cg` prefix is dropped the same way `image` definitions drop it.
fn split_scene_words<'a, 'b>(words: &'b [&'a str]) -> (&'b [&'a str], &'b [&'a str]) {
    let split = words
        .iter()
        .position(|word| *word == "at" || *word == "with")
        .unwrap_or(words.len());
    let name = &words[..split];
    let name = match name.first() {
        Some(&"bg" | &"cg") => &name[1..],
        _ => name,
    };
    (name, &words[split..])
}

impl Mapper {
    pub(super) fn scene(&mut self, line: &Line, tail: &str) {
        // `scene X:` opens a block of transform properties; collect them and
        // create a transform when the block closes.
        if tail.trim_end().ends_with(':') {
            let mut words: Vec<&str> = tail.split_whitespace().collect();
            if let Some(last) = words.last_mut() {
                *last = last.trim_end_matches(':');
            }
            let (name, _) = split_scene_words(&words);
            if name.is_empty() {
                self.error(line, "`scene` needs an image");
                return;
            }
            let image: Option<String> = name
                .iter()
                .map(|word| normalize_display_name(word))
                .collect::<Option<Vec<String>>>()
                .map(|words| words.join(" "));
            let Some(image) = image else {
                self.warn(
                    line,
                    "`scene` block skipped; the image name must be plain identifier words",
                );
                self.skip_from = Some(line.indent);
                return;
            };
            self.scene_block = Some((line.number, line.indent, image, Vec::new()));
            return;
        }
        let words: Vec<&str> = tail.split_whitespace().collect();
        let (name, clauses) = split_scene_words(&words);
        if name.is_empty() {
            self.error(line, "`scene` needs an image");
            return;
        }
        let image: Option<String> = name
            .iter()
            .map(|word| normalize_display_name(word))
            .collect::<Option<Vec<String>>>()
            .map(|words| words.join(" "));
        let Some(image) = image else {
            self.warn(
                line,
                "`scene` skipped; the image name must be plain identifier words",
            );
            return;
        };
        let rest: Vec<&str> = clauses.to_vec();
        let mut at = None;
        let mut with = None;
        let mut dropped = false;
        let mut index = 0;
        while index < rest.len() {
            match rest[index] {
                "at" => {
                    // A placement is a name or a parameterized call
                    // (`Fullpan(15.0)`); the call is captured whole as one
                    // opaque string, like a parameterized transition. A
                    // built-in placement (`scene bg at left`) resolves
                    // like on `show`: hoist its static definition. A
                    // project-defined transform is already hoisted by its
                    // own block, so it must not be replaced here; a
                    // parameterized call names neither and passes through.
                    let after = rest[index + 1..].join(" ");
                    if let Some(captured) = take_transition(&after) {
                        at = Some(captured.to_string());
                        if !captured.contains('(') && !self.emitted_transforms.contains(captured) {
                            self.place_builtin(captured);
                        }
                        index += 1 + captured.split_whitespace().count();
                    } else {
                        self.warn(line, "`at` dropped; unsupported placement expression");
                        index += 1;
                    }
                }
                "with" => {
                    let after = rest[index + 1..].join(" ");
                    if let Some(captured) = take_transition(&after) {
                        // A parameterized transition (`Dissolve(0.1, 0.2)`)
                        // is kept as one opaque string (spec §6).
                        with = Some(captured.to_string());
                        index += 1 + captured.split_whitespace().count();
                    } else {
                        self.warn(line, "`with` dropped; unsupported transition expression");
                        index += 1;
                    }
                }
                _ => {
                    dropped = true;
                    index += 1;
                }
            }
        }
        if dropped {
            self.warn(line, "extra `scene` details dropped");
        }
        // A scene empties the stage: the simulated display list resets.
        self.depth.clear();
        let variant = at.map_or_default(|v| format!(" at {v}"));
        let has_with = with.is_some();
        let transition = with.map_or_default(|t| format!(" with {}", standard_transition(&t)));
        self.emit_display(
            line,
            &format!("scene {image}{variant}{transition}"),
            has_with,
        );
    }

    pub(super) fn show(&mut self, line: &Line, tail: &str) {
        // `show X:` opens a block of animation commands; animation is not in
        // Fabellum Script, so the whole block is skipped.
        if tail.trim_end().ends_with(':') {
            self.warn(
                line,
                "`show` block skipped; animation commands are not in Fabellum Script",
            );
            self.skip_from = Some(line.indent);
            return;
        }
        // `show screen NAME` shows a native screen definition (spec §4.16).
        // The word-boundary check keeps `show screenfoo` a character show.
        if let Some(rest) = tail
            .strip_prefix("screen")
            .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            self.screen_statement(line, "show", rest.trim_start());
            return;
        }
        let mut words = tail.split_whitespace();
        let Some(character) = words.next() else {
            self.error(line, "`show` needs a character");
            return;
        };
        // `show expression <expr>` shows a dynamically computed displayable;
        // Fabellum Script has no equivalent, so the statement is skipped. When
        // the expression spans several lines, the open delimiter balance is
        // tracked so the whole statement is skipped, not just its first line.
        if character == "expression" {
            self.warn(
                line,
                "`show expression` skipped; dynamic expressions are not in Fabellum Script",
            );
            let balance = delim_balance(&line.text);
            if balance > 0 {
                self.skip_expression(line);
            }
            return;
        }
        let Some(character) = normalize_display_name(character) else {
            self.warn(
                line,
                "`show` skipped; the sprite name must be plain identifier words",
            );
            return;
        };
        let mut rest: Vec<&str> = words.collect();
        // The `as` clause names the sprite instance (spec §4.3); a malformed
        // clause skips the statement rather than mis-keying the sprite.
        let tag = match self.take_tag(line, &mut rest) {
            TagClause::Invalid => return,
            tag => tag,
        };
        let with = self.take_with(line, &mut rest);
        let explicit = self.take_zorder(line, &mut rest);
        let relative = self.take_relative(line, &mut rest);
        let layer = self.take_layer(line, &mut rest);
        // Depth is keyed by the instance: the tag when present, else the
        // character name (spec §4.3).
        let key = match &tag {
            TagClause::Tag(name) => name.as_str(),
            TagClause::Absent | TagClause::Invalid => character.as_str(),
        };
        let depth = self.depth_suffix(line, key, explicit, relative, layer);
        // `at` introduces the placement; everything before it is the sprite
        // expression and extra details, everything after it is the placement.
        let at = rest.iter().position(|word| *word == "at");
        let head: &[&str] = match at {
            Some(index) => &rest[..index],
            None => rest.as_slice(),
        };
        // The expression is the first word before `at`, but only when it is a
        // plain name: Ren'Py also allows digit-leading tags (`4p`), string
        // literals (`"_"`), and dynamic expressions, none of which Fabellum
        // Script can lex as a sprite name. Those are dropped with a warning.
        let first_word = head.first().copied();
        let expression = first_word
            .filter(|word| !POSITION_WORDS.contains(word))
            .filter(|word| is_definition_name(word));
        if let Some(word) =
            first_word.filter(|word| !POSITION_WORDS.contains(word) && !is_definition_name(word))
        {
            self.warn(
                line,
                &format!(
                    "`show` expression `{word}` dropped; sprite names must be plain identifier words"
                ),
            );
        }
        let mut dropped: Vec<&str> = head.iter().copied().skip(1).collect();
        let (transform, extra_from) =
            at.map_or((None, rest.len()), |index| self.placement(&rest, index));
        dropped.extend_from_slice(&rest[extra_from..]);
        if !dropped.is_empty() {
            self.warn(line, "extra `show` details dropped");
        }
        let expr = expression.map_or_default(|e| format!(" {e}"));
        let tag_clause = match &tag {
            TagClause::Tag(name) => format!(" as {name}"),
            TagClause::Absent | TagClause::Invalid => String::new(),
        };
        let placed = transform.map_or_default(|t| format!(" at {t}"));
        let has_with = with.is_some();
        let with_clause = with.map_or_default(|t| format!(" with {}", standard_transition(&t)));
        self.emit_display(
            line,
            &format!("show {character}{expr}{tag_clause}{placed}{with_clause}{depth}"),
            has_with,
        );
    }

    /// Only a complete integer literal can be carried into the script.
    /// Returns the parsed depth; the clause is removed from `words` either
    /// way, and an unsupported value warns.
    fn take_zorder(&mut self, line: &Line, words: &mut Vec<&str>) -> Option<i32> {
        let index = words.iter().position(|word| *word == "zorder")?;
        let end = words[index + 1..]
            .iter()
            .position(|word| POSITION_WORDS.contains(word) || *word == "onlayer")
            .map_or(words.len(), |offset| index + 1 + offset);
        let value = match &words[index + 1..end] {
            [literal] => literal.parse::<i32>().ok(),
            _ => None,
        };
        words.drain(index..end);
        if value.is_none() {
            self.warn(line, "`zorder` dropped; expected a signed 32-bit integer");
        }
        value
    }

    /// The `with` clause is kept: Fabellum Script carries transitions on
    /// `show` and `hide` as well (spec §4.3). A parameterized transition
    /// (`Dissolve(0.1, 0.2)`) is captured whole as one opaque string
    /// (spec §6); whatever follows the clause stays a dropped extra.
    fn take_with(&mut self, line: &Line, words: &mut Vec<&str>) -> Option<String> {
        let index = words.iter().position(|word| *word == "with")?;
        let after = words[index + 1..].join(" ");
        let mut with = None;
        if let Some(captured) = take_transition(&after) {
            with = Some(captured.to_string());
            words.splice(index..index + 1 + captured.split_whitespace().count(), []);
        } else {
            self.warn(line, "`with` dropped; unsupported transition expression");
            words.splice(index..=index, []);
        }
        with
    }

    /// Resolves the `at` clause starting at `index` in `rest` into a
    /// placement and the index where dropped extras resume.
    ///
    /// A placement is a name or a parameterized call (`Fullpan(15.0)`); the
    /// call is captured whole as one opaque string, like a parameterized
    /// transition (spec §6). A user-defined transform maps when its block
    /// emitted at least one property; Ren'Py's built-in placements (`left`,
    /// `truecenter`, …) map by hoisting their static equivalent. A dynamic
    /// placement (`foo[1]`) or the name of a skipped block has no
    /// equivalent — the compiler rejects a dangling bare name — so the
    /// whole clause becomes a dropped extra.
    fn placement(&mut self, rest: &[&str], index: usize) -> (Option<String>, usize) {
        let after = rest[index + 1..].join(" ");
        let mut extra_from = index;
        let transform = match take_transition(&after) {
            // A parameterized call has no static equivalent: it passes
            // through as one opaque string and the runtime shows the
            // sprite at the default placement.
            Some(captured) if captured.contains('(') => {
                extra_from = index + 1 + captured.split_whitespace().count();
                Some(captured.to_string())
            }
            Some(captured) if self.emitted_transforms.contains(captured) => {
                extra_from = index + 2;
                Some(captured.to_string())
            }
            Some(captured) if is_builtin_placement(captured) => {
                self.place_builtin(captured);
                extra_from = index + 2;
                Some(captured.to_string())
            }
            _ => None,
        };
        (transform, extra_from)
    }

    pub(super) fn hide(&mut self, line: &Line, tail: &str) {
        // `hide screen NAME` removes a native screen definition (spec §4.16).
        if let Some(rest) = tail
            .strip_prefix("screen")
            .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            self.screen_statement(line, "hide", rest.trim_start());
            return;
        }
        let mut words = tail.split_whitespace();
        let Some(character) = words.next() else {
            self.error(line, "`hide` needs a character");
            return;
        };
        let Some(character) = normalize_display_name(character) else {
            self.warn(
                line,
                "`hide` skipped; the sprite name must be plain identifier words",
            );
            return;
        };
        self.depth.hide(&character);
        let mut extras: Vec<&str> = words.collect();
        let with = self.take_with(line, &mut extras);
        // `hide` carries no depth, but the clause still names the layer the
        // sprite left; consuming it keeps it out of the dropped extras.
        self.take_layer(line, &mut extras);
        if !extras.is_empty() {
            self.warn(line, "extra `hide` details dropped");
        }
        let has_with = with.is_some();
        let with_clause = with.map_or_default(|t| format!(" with {}", standard_transition(&t)));
        self.emit_display(line, &format!("hide {character}{with_clause}"), has_with);
    }
}
