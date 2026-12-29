// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The `as` tag clause of a `show` statement (spec §4.3): the tag names the
//! sprite instance, so a re-show replaces that instance while other tags of
//! the same character coexist.

use crate::scan::Line;
use crate::text::normalize_display_name;

use super::Mapper;

/// The state of the `as` clause on a mapped `show` line.
pub(super) enum TagClause {
    /// No `as` clause: the instance is keyed by the character name.
    Absent,
    /// A plain identifier tag names the instance.
    Tag(String),
    /// A malformed clause: the statement is skipped with a warning.
    Invalid,
}

impl Mapper {
    /// Extracts the `as` clause into the instance tag. Ren'Py allows at most
    /// one `as` per `show`; a repeated or malformed clause skips the whole
    /// statement, because a silently mis-keyed sprite would replace the wrong
    /// instance on stage.
    pub(super) fn take_tag(&mut self, line: &Line, words: &mut Vec<&str>) -> TagClause {
        let Some(index) = words.iter().position(|word| *word == "as") else {
            return TagClause::Absent;
        };
        if words[index + 1..].contains(&"as") {
            self.warn(line, "`show` skipped; repeated `as` tag");
            return TagClause::Invalid;
        }
        if let Some(tag) = words
            .get(index + 1)
            .and_then(|word| normalize_display_name(word))
        {
            words.drain(index..index + 2);
            TagClause::Tag(tag)
        } else {
            self.warn(line, "`show` skipped; `as` needs a plain identifier tag");
            TagClause::Invalid
        }
    }
}
