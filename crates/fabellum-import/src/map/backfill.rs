// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Empty block backfill: a Ren'Py branch whose whole body is skipped (a `$`
//! call, a dynamic `play`, …) would leave a Fabellum block with no
//! statements, which the compiler rejects with "expected an indented block".
//! This pass inserts `pass` — the no-op statement — into every empty
//! `if`/`elif`/`else`/`while`/`label` body and every empty `menu` choice
//! body, keeping the block valid without changing its meaning. A `menu`
//! header itself is left alone: its body is choices, not a statement list,
//! so `pass` is not a valid filler there — but a choice's body is one.

/// True for a line that opens a statement-body block: it ends with `:` and
/// its first word is a control-flow or label keyword, or it is a `menu`
/// choice header (a quoted caption — its body is a statement list). A
/// `menu` header does not qualify (choice body). A dialogue line does not
/// end with `:` either (the closing quote is the last character).
fn is_block_header(line: &str) -> bool {
    // Strip the trailing `:` first: `else:` is one word (`else:`), while
    // `if x:` splits to a standalone `if`.
    let Some(head) = line.trim_end().strip_suffix(':') else {
        return false;
    };
    if head.trim_start().starts_with('"') {
        return true;
    }
    matches!(
        head.split_whitespace().next(),
        Some("if" | "elif" | "else" | "while" | "label")
    )
}

/// The number of leading spaces of a mapped line.
fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Inserts `pass` into every empty block body of `out`, in place. A body is
/// empty when the next non-blank mapped line is no deeper than the header
/// (or the header ends the input); the filler sits one level below it.
pub(super) fn backfill_empty_bodies(out: &mut Vec<String>) {
    let mut result = Vec::with_capacity(out.len());
    for (index, line) in out.iter().enumerate() {
        result.push(line.clone());
        if !is_block_header(line) {
            continue;
        }
        let header = indent_of(line);
        let next = out[index + 1..].iter().find(|l| !l.trim().is_empty());
        if next.is_none_or(|next| indent_of(next) <= header) {
            result.push(format!("{}pass", " ".repeat(header + 4)));
        }
    }
    *out = result;
}
