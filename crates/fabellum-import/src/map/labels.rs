// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The label names a script defines, collected before mapping starts: the
//! analyzer accepts a `jump`/`call` to every `label NAME:` and every named
//! `menu NAME:` (spec §3), so a transfer whose target is in no script's set
//! gets an empty stub label instead of a dangling reference.

use std::collections::HashSet;

use crate::scan::Line;
use crate::text::{is_label_name, split_first_word};

/// Every label name the script's lines define. The name extraction mirrors
/// the mapper's handlers (`statement.rs`): a `label` header must end with
/// `:`, a `menu` header's colon is optional, and a parameter list
/// (`label x(v=1):`) names the bare label. An unnamed `menu:` is not a
/// label, and neither is a Python `label = …` line.
pub(crate) fn label_names(lines: &[Line]) -> HashSet<String> {
    let mut out = HashSet::new();
    for line in lines {
        let (keyword, tail) = split_first_word(&line.text);
        let name = match keyword {
            "label" => tail.strip_suffix(':'),
            "menu" => Some(tail.strip_suffix(':').unwrap_or(tail)),
            _ => None,
        };
        let Some(name) = name else { continue };
        let name = name.split_once('(').map_or(name, |(bare, _)| bare);
        let name = name.trim();
        if !name.is_empty() && is_label_name(name) {
            out.insert(name.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::label_names;
    use crate::scan::scan;

    #[test]
    fn collects_labels_and_named_menus() {
        let lines = scan("label start:\nlabel x(a=1):\nmenu again:\nmenu:\n").unwrap();
        let names = label_names(&lines);
        assert!(names.contains("start"));
        assert!(names.contains("x"));
        assert!(names.contains("again"));
        // An unnamed menu is not a label, and neither is a Python line.
        assert_eq!(names.len(), 3, "{names:?}");
    }

    #[test]
    fn ignores_label_lookalikes() {
        let lines = scan("label = compute()\nmenu_choice = 1\nlabel\n").unwrap();
        assert!(label_names(&lines).is_empty());
    }
}
