// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Splitting `define`/`default`/`$` statements into name and value parts.

use super::{is_fbl_number, is_fbl_string};

/// Reads the leading identifier of `text`, returning it with the text that
/// follows. The identifier must start with a letter or `_`; later characters
/// may also be digits. Returns `None` when `text` does not start with one.
fn read_ident(text: &str) -> Option<(&str, &str)> {
    let mut chars = text.char_indices().peekable();
    let (start, first) = chars.next()?;
    if !first.is_alphabetic() && first != '_' {
        return None;
    }
    let mut end = start + first.len_utf8();
    while let Some(&(index, c)) = chars.peek() {
        if c.is_alphanumeric() || c == '_' {
            end = index + c.len_utf8();
            chars.next();
        } else {
            break;
        }
    }
    Some((&text[..end], &text[end..]))
}

/// If `text` (everything after `define`/`default`) is a plain `name = rhs`
/// assignment — not a comparison (`==`) — returns the variable name and the
/// right-hand side.
pub(crate) fn simple_assign(text: &str) -> Option<(String, String)> {
    let (name, rest) = read_ident(text)?;
    let rest = rest.trim_start();
    if !rest.starts_with('=') || rest.starts_with("==") || rest.starts_with("=>") {
        return None;
    }
    let rhs = rest[1..].trim();
    if rhs.is_empty() {
        return None;
    }
    Some((name.to_string(), rhs.to_string()))
}

/// The assignment operator of a `$` statement: a plain `=` or a compound
/// operator (`+=`, `-=`, `*=`, `/=`, `%=`) that desugars to a full
/// assignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AssignOp {
    Set,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

impl AssignOp {
    /// The infix operator the assignment maps to: `=` for a plain
    /// assignment, the arithmetic symbol for a compound one.
    pub(crate) fn infix(self) -> &'static str {
        match self {
            Self::Set => "=",
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Mod => "%",
        }
    }
}

/// If `text` (everything after a `$`) is an assignment — `name = rhs` or a
/// compound form (`name += rhs`, …) — returns the target name, the operator,
/// and the right-hand side. Comparisons (`==`) and targets that are not a
/// plain identifier (`persistent.x = …`, `random()`) do not split.
pub(crate) fn split_assign(text: &str) -> Option<(String, AssignOp, String)> {
    let (name, rest) = read_ident(text)?;
    let rest = rest.trim_start();
    let (op, width) = match rest.as_bytes().first() {
        Some(b'=') if rest.starts_with("==") || rest.starts_with("=>") => return None,
        Some(b'=') => (AssignOp::Set, 1),
        Some(b'+') if rest.starts_with("+=") => (AssignOp::Add, 2),
        Some(b'-') if rest.starts_with("-=") => (AssignOp::Sub, 2),
        Some(b'*') if rest.starts_with("*=") => (AssignOp::Mul, 2),
        Some(b'/') if rest.starts_with("/=") => (AssignOp::Div, 2),
        Some(b'%') if rest.starts_with("%=") => (AssignOp::Mod, 2),
        _ => return None,
    };
    let rhs = rest[width..].trim();
    if rhs.is_empty() {
        return None;
    }
    Some((name.to_string(), op, rhs.to_string()))
}

/// Drops a Ren'Py init priority (`-2`, `100`) from the start of a
/// `define`/`default` tail. Fabellum Script has no init priorities — `let`s
/// run in source order — and only literal values map, so the priority only
/// loses ordering and the definition still maps.
pub(crate) fn strip_priority(tail: &str) -> &str {
    let mut rest = tail.trim_start();
    if let Some(after_sign) = rest.strip_prefix('-') {
        rest = after_sign;
    }
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return tail;
    }
    let after = &rest[digits..];
    match after.chars().next() {
        Some(c) if c.is_whitespace() => after.trim_start(),
        _ => tail,
    }
}

/// Normalizes a `define`/`default` value to a Fabellum Script literal:
/// `True`/`False` become `true`/`false`, and number and string literals
/// pass through when Fabellum can lex them — the same number grammar
/// (`_` digit separators, fraction, `e`/`E` exponent) and string escapes
/// limited to `\n`, `\t`, `\r`, `\"`, `\'`, `\\`. Returns `None` for values
/// a `let` cannot carry — lists, dicts, calls, `None`, variable references,
/// arithmetic — which the importer skips with a warning rather than emits
/// verbatim (the output would not compile).
pub(crate) fn map_literal_value(rhs: &str) -> Option<String> {
    let rhs = rhs.trim();
    match rhs {
        "True" | "true" => return Some("true".to_string()),
        "False" | "false" => return Some("false".to_string()),
        _ => {}
    }
    (is_fbl_string(rhs) || is_fbl_number(rhs)).then(|| rhs.to_string())
}

#[cfg(test)]
mod tests {
    use super::{AssignOp, map_literal_value, split_assign, strip_priority};

    #[test]
    fn priorities_are_dropped_from_the_front_of_a_tail() {
        assert_eq!(strip_priority("-2 x = 1"), "x = 1");
        assert_eq!(strip_priority("100 x = 1"), "x = 1");
        assert_eq!(strip_priority("x = 1"), "x = 1");
        assert_eq!(strip_priority("-2x = 1"), "-2x = 1");
        assert_eq!(strip_priority("-"), "-");
    }

    #[test]
    fn literal_values_map_to_themselves_and_booleans_lower_case() {
        assert_eq!(map_literal_value("42").as_deref(), Some("42"));
        assert_eq!(map_literal_value("-3.5").as_deref(), Some("-3.5"));
        assert_eq!(map_literal_value("1e5").as_deref(), Some("1e5"));
        assert_eq!(map_literal_value("1_000").as_deref(), Some("1_000"));
        assert_eq!(map_literal_value("\"a\"").as_deref(), Some("\"a\""));
        assert_eq!(map_literal_value("'a'").as_deref(), Some("'a'"));
        assert_eq!(map_literal_value("True").as_deref(), Some("true"));
        assert_eq!(map_literal_value("False").as_deref(), Some("false"));
        assert_eq!(map_literal_value("true").as_deref(), Some("true"));
        assert_eq!(map_literal_value("false").as_deref(), Some("false"));
    }

    #[test]
    fn values_a_let_cannot_carry_do_not_map() {
        assert_eq!(map_literal_value("[1, 2]"), None);
        assert_eq!(map_literal_value("{\"a\": 1}"), None);
        assert_eq!(map_literal_value("fn(1)"), None);
        assert_eq!(map_literal_value("None"), None);
        assert_eq!(map_literal_value("other"), None);
        assert_eq!(map_literal_value(".5"), None);
        assert_eq!(map_literal_value("0x10"), None);
        assert_eq!(map_literal_value("1."), None);
        assert_eq!(map_literal_value("1e"), None);
        assert_eq!(map_literal_value("+5"), None);
        assert_eq!(map_literal_value("99999999999999999999"), None);
    }

    #[test]
    fn only_the_escapes_fbl_decodes_pass_the_string_check() {
        assert_eq!(map_literal_value("\"a\\nb\"").as_deref(), Some("\"a\\nb\""));
        assert_eq!(map_literal_value("\"\\\"\"").as_deref(), Some("\"\\\"\""));
        assert_eq!(map_literal_value("\"\\\\\"").as_deref(), Some("\"\\\\\""));
        assert_eq!(map_literal_value("'\\''").as_deref(), Some("'\\''"));
        assert_eq!(map_literal_value("\"a\\tb\"").as_deref(), Some("\"a\\tb\""));
        assert_eq!(map_literal_value("\"a\\rb\"").as_deref(), Some("\"a\\rb\""));
        assert_eq!(map_literal_value("\"a\\qb\""), None);
        assert_eq!(map_literal_value("\"\\u0436\""), None);
    }

    #[test]
    fn split_assign_reads_plain_and_compound_assignments() {
        assert_eq!(
            split_assign("trust = 5"),
            Some(("trust".to_string(), AssignOp::Set, "5".to_string()))
        );
        assert_eq!(
            split_assign("trust += 1"),
            Some(("trust".to_string(), AssignOp::Add, "1".to_string()))
        );
        assert_eq!(
            split_assign("n -= 2"),
            Some(("n".to_string(), AssignOp::Sub, "2".to_string()))
        );
        assert_eq!(
            split_assign("n *= 3"),
            Some(("n".to_string(), AssignOp::Mul, "3".to_string()))
        );
        assert_eq!(
            split_assign("n /= 2"),
            Some(("n".to_string(), AssignOp::Div, "2".to_string()))
        );
        assert_eq!(
            split_assign("n %= 2"),
            Some(("n".to_string(), AssignOp::Mod, "2".to_string()))
        );
    }

    #[test]
    fn split_assign_rejects_comparisons_calls_and_dotted_names() {
        assert_eq!(split_assign("x == 5"), None);
        assert_eq!(split_assign("persistent.x = 1"), None);
        assert_eq!(split_assign("random()"), None);
        assert_eq!(split_assign("x ="), None);
        assert_eq!(split_assign(""), None);
    }
}
