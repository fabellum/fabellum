// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Normalization of screen bodies into Fabellum Script (spec §4.16).
//!
//! Every body line is checked against the supported element subset — `add`,
//! `text`, `textbutton`, the containers, and `if`/`elif`/`else` — and
//! re-emitted canonically: translation wrappers dropped, expressions mapped,
//! indentation rebuilt from the line's own indent. A single unsupported
//! element makes the whole definition unsupported.

use std::collections::HashSet;

use super::closing_paren;
use crate::scan::Line;
use crate::text::{
    find_string_span, is_label_name, map_expression, normalize_string, split_first_word,
};

/// What a body line opens: a leaf statement or a block header.
#[derive(Clone, Copy, PartialEq)]
enum BlockKind {
    Leaf,
    Container,
    If,
    Elif,
    Else,
}

/// Normalizes a screen body; `None` when any element is unsupported or the
/// block structure is broken (empty block, dangling `elif`/`else`).
pub(super) fn parse_body(lines: &[Line], allowed: &HashSet<String>) -> Option<Vec<String>> {
    // One entry per open block: its indent, kind, and whether a child was
    // seen (an empty block is unsupported).
    let mut stack: Vec<(usize, BlockKind, bool)> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        let (kind, canonical) = canonical_line(line, allowed)?;
        // Close every block this line ends. A popped block without a child
        // is empty; `elif`/`else` must continue an `if` chain at the same
        // indent.
        let mut chained = false;
        while let Some((indent, open, has_child)) = stack.last().copied() {
            if indent < line.indent {
                break;
            }
            stack.pop();
            if !has_child {
                return None;
            }
            chained |= indent == line.indent && matches!(open, BlockKind::If | BlockKind::Elif);
        }
        if matches!(kind, BlockKind::Elif | BlockKind::Else) && !chained {
            return None;
        }
        if let Some(top) = stack.last_mut() {
            top.2 = true;
        }
        if kind != BlockKind::Leaf {
            stack.push((line.indent, kind, false));
        }
        out.push(format!("{}{canonical}", " ".repeat(line.indent)));
    }
    // Only the innermost open block can lack a child: any element that
    // closed it would have marked it first.
    stack
        .last()
        .is_none_or(|&(_, _, has_child)| has_child)
        .then_some(out)
}

/// Maps one body line to its canonical text, or `None` when the element is
/// outside the subset.
fn canonical_line(line: &Line, allowed: &HashSet<String>) -> Option<(BlockKind, String)> {
    let (head, tail) = split_first_word(&line.text);
    match head {
        "vbox" | "hbox" | "frame" => (tail.is_empty() && line.text.ends_with(':'))
            .then(|| (BlockKind::Container, format!("{head}:"))),
        "add" | "text" => {
            let (literal, clauses, rest) = string_with_clauses(tail, allowed, None)?;
            if rest.is_empty() {
                Some((
                    BlockKind::Leaf,
                    format!("{head} {literal}{}", clause_suffix(&clauses)),
                ))
            } else {
                None
            }
        }
        "textbutton" => {
            let (literal, clauses, rest) = string_with_clauses(tail, allowed, Some("action"))?;
            let (word, after) = split_first_word(&rest);
            if word != "action" {
                return None;
            }
            let action = parse_action(after, allowed)?;
            Some((
                BlockKind::Leaf,
                format!(
                    "textbutton {literal}{} action {action}",
                    clause_suffix(&clauses)
                ),
            ))
        }
        "if" | "elif" => {
            let condition = tail.strip_suffix(':')?.trim();
            let mapped = map_expression(condition, allowed)?;
            let kind = if head == "if" {
                BlockKind::If
            } else {
                BlockKind::Elif
            };
            Some((kind, format!("{head} {mapped}:")))
        }
        "else" => tail
            .is_empty()
            .then(|| (BlockKind::Else, "else:".to_owned())),
        _ => None,
    }
}

/// Joins position clauses into the tail of an `add`/`text` line.
fn clause_suffix(clauses: &str) -> String {
    if clauses.is_empty() {
        String::new()
    } else {
        format!(" {clauses}")
    }
}

/// Splits a line's tail into its leading string literal (translation wrapper
/// dropped, quotes normalized), its `xpos`/`ypos` clauses, and what remains.
/// `stop` ends clause collection at that word (`action` for textbuttons).
fn string_with_clauses(
    tail: &str,
    allowed: &HashSet<String>,
    stop: Option<&str>,
) -> Option<(String, String, String)> {
    let (literal, rest) = literal_with_wrapper(tail)?;
    let (clauses, rest) = position_clauses(rest, allowed, stop)?;
    Some((literal, clauses, rest.to_owned()))
}

/// The leading string literal of a line's tail, peeling any `_(`/`_p(`
/// translation wrapper around it — the wrapper may cover only the literal
/// (`_("Go") action …`), so it is peeled before the clause scan. Returns
/// the normalized literal and the text after it.
fn literal_with_wrapper(tail: &str) -> Option<(String, &str)> {
    let mut current = tail.trim();
    loop {
        let Some(after) = current
            .strip_prefix("_(")
            .or_else(|| current.strip_prefix("_p("))
        else {
            // Unwrapped: the literal must open the tail.
            let (span, start, end) = find_string_span(current)?;
            if start != 0 {
                return None;
            }
            return Some((normalize_string(span), current[end..].trim_start()));
        };
        let close = closing_paren(after)?;
        let inner = after[..close].trim();
        if let Some((span, 0, end)) = find_string_span(inner)
            && end == inner.len()
        {
            return Some((normalize_string(span), after[close + 1..].trim_start()));
        }
        // The wrapper holds another expression; peel into it.
        current = inner;
    }
}

/// Collects `xpos`/`ypos` clauses; values are integer literals or names the
/// screen may use (parameters, declared names).
fn position_clauses<'a>(
    rest: &'a str,
    allowed: &HashSet<String>,
    stop: Option<&str>,
) -> Option<(String, &'a str)> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = rest;
    loop {
        if rest.is_empty() || Some(split_first_word(rest).0) == stop {
            return Some((out.join(" "), rest));
        }
        let (word, after) = split_first_word(rest);
        let value = match word {
            "xpos" | "ypos" => after.split_whitespace().next(),
            _ => return None,
        };
        let value = value?;
        if !is_integer_literal(value) && !allowed.contains(value) {
            return None;
        }
        out.push(format!("{word} {value}"));
        rest = after[value.len()..].trim_start();
    }
}

/// Whether a position clause value is an integer literal (`42`, `-3`).
fn is_integer_literal(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Maps a button action to its canonical text: `Return(...)`,
/// `Jump("label")`, or `Call("label")`.
fn parse_action(text: &str, allowed: &HashSet<String>) -> Option<String> {
    let text = text.trim();
    let (keyword, inner) = action_keyword(text)?;
    // A bare action name (`Return`) carries no parentheses at all.
    if inner.is_empty() {
        return Some(format!("{keyword}()"));
    }
    let close = closing_paren(inner)?;
    if close + 1 != inner.len() {
        return None;
    }
    let inner = inner[..close].trim();
    if keyword == "Return" {
        let mapped = if inner.is_empty() {
            None
        } else {
            Some(map_expression(inner, allowed)?)
        };
        return Some(match mapped {
            Some(mapped) => format!("Return({mapped})"),
            None => "Return()".to_owned(),
        });
    }
    // A literal label keeps its quote style; anything dynamic is trusted to
    // the compiler after substitution.
    if let Some((span, 0, end)) = find_string_span(inner)
        && end == inner.len()
        && is_label_name(&span[1..span.len() - 1])
    {
        return Some(format!("{keyword}({span})"));
    }
    Some(format!("{}({})", keyword, map_expression(inner, allowed)?))
}

/// Splits an action text into its keyword and the text after the opening
/// parenthesis.
fn action_keyword(text: &str) -> Option<(&'static str, &str)> {
    if text == "Return" {
        return Some(("Return", ""));
    }
    for keyword in ["Return", "Jump", "Call"] {
        let Some(rest) = text.strip_prefix(keyword) else {
            continue;
        };
        let rest = rest.trim_start();
        let rest = rest.strip_prefix('(')?;
        return Some((keyword, rest));
    }
    None
}

/// Finds the content of the first quoted string in `rest` (no closing-quote
/// validation beyond finding the next unescaped quote).
pub(super) fn quoted_label(rest: &str) -> Option<&str> {
    let quote_at = rest.find(['"', '\''])?;
    let quote = rest.as_bytes()[quote_at];
    let content = &rest[quote_at + 1..];
    let mut escaped = false;
    for (index, &byte) in content.as_bytes().iter().enumerate() {
        if escaped {
            escaped = false;
        } else if byte == b'\\' {
            escaped = true;
        } else if byte == quote {
            return Some(&content[..index]);
        }
    }
    None
}
