// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Condition validation and analysis. Ren'Py conditions are Python
//! expressions; Fabellum Script conditions only support names, literals,
//! comparison and arithmetic operators, and `and`/`or`/`not`. A condition
//! Fabellum cannot parse is skipped with a warning instead of emitted.
//!
//! [`reads`] also tells what a condition reads: Ren'Py games set some
//! globals inside `python:` blocks, which the import skips, yet the mapped
//! conditions still read them. [`phantoms`] pairs those never-introduced
//! names with the fresh-game value to declare them as.

use std::collections::{BTreeMap, HashMap, HashSet};

/// Python words that have no Fabellum equivalent inside a condition.
const PYTHON_WORDS: [&str; 7] = ["is", "in", "if", "else", "True", "False", "None"];

/// Words that are operators or Fabellum literals inside a condition, never
/// a variable read.
const CONDITION_WORDS: [&str; 5] = ["and", "or", "not", "true", "false"];

/// What a variable's read sites say about its value: a bare truth test says
/// a boolean, a comparison with a number an integer, a comparison with a
/// string (or with another variable) a string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadKind {
    Bool,
    Int,
    Str,
}

/// The order kinds override each other in: numeric beats string beats
/// boolean, because `false > 1` would not compile while a bare `if x:`
/// accepts whatever the variable holds.
pub(super) fn rank(kind: ReadKind) -> u8 {
    match kind {
        ReadKind::Bool => 0,
        ReadKind::Str => 1,
        ReadKind::Int => 2,
    }
}

/// One token of a condition. [`Token::Word`] is an operator word (`and`,
/// `or`, `not`) or a Fabellum literal — it neighbors a name but never
/// classifies it and is never a read itself.
#[derive(Debug)]
enum Token<'a> {
    Name(&'a str),
    Number,
    Str,
    Op,
    Word,
}

/// Normalize Python booleans only outside strings. Permit unknown globals
/// here so the mapper can hoist their declarations after validation.
pub(super) fn choice(raw: &str, kinds: &HashMap<String, ReadKind>) -> Option<String> {
    let names = reads(raw, kinds)
        .into_iter()
        .map(|(name, _)| name)
        .filter(|name| !PYTHON_WORDS.contains(&name.as_str()))
        .collect();
    let expr = crate::text::map_expression(raw, &names)?;
    (!expr.is_empty()).then_some(expr)
}

/// Returns true when `condition` is a Fabellum Script expression. Member
/// access (`a.b`), calls (`f(x)`), subscripts (`a[i]`), and Python-only
/// words are rejected; characters inside string literals are ignored.
pub(super) fn is_fabellum(condition: &str) -> bool {
    let chars: Vec<char> = condition.chars().collect();
    let mut bare = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    // A `.` after a digit is a decimal point; the next character decides.
    let mut dot = false;
    let mut depth = 0i32;
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        if dot {
            dot = false;
            if !ch.is_ascii_digit() {
                return false;
            }
            bare.push('.');
        }
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == open {
                quote = None;
            }
            index += 1;
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            // `(` groups when it opens an operand; right after a value it is
            // a call, which Fabellum has no equivalent of.
            '(' => {
                if opens_a_call(&chars, index) {
                    return false;
                }
                depth += 1;
            }
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            '[' | ']' | '{' | '}' | ',' | ':' => return false,
            // A `.` between digits is a decimal point (`score >= 1.5`); any
            // other `.` is member access, which Fabellum has no equivalent
            // of.
            '.' if bare.ends_with(|c: char| c.is_ascii_digit()) => dot = true,
            c if c.is_alphanumeric() || c == '_' || c.is_whitespace() => bare.push(c),
            '=' | '<' | '>' | '!' | '+' | '-' | '*' | '/' | '%' => {}
            _ => return false,
        }
        index += 1;
    }
    quote.is_none() && depth == 0 && !dot && !has_python_word(&bare)
}

/// True when the `(` at `open` calls the token before it (`f(x)`) rather than
/// grouping an operand (`(a or b)`, `not (a)`, `2 * (3 + 4)`). A name, number,
/// string, or `)` before the paren makes it a call; `and`/`or`/`not` are
/// operators, so a paren after them groups.
fn opens_a_call(chars: &[char], open: usize) -> bool {
    let mut index = open;
    loop {
        if index == 0 {
            return false;
        }
        index -= 1;
        if !chars[index].is_whitespace() {
            break;
        }
    }
    let prev = chars[index];
    if prev == ')' || prev == '"' || prev == '\'' || prev.is_ascii_digit() {
        return true;
    }
    if prev.is_alphanumeric() || prev == '_' {
        let mut start = index;
        while start > 0 && (chars[start - 1].is_alphanumeric() || chars[start - 1] == '_') {
            start -= 1;
        }
        let word: String = chars[start..=index].iter().collect();
        return !matches!(word.as_str(), "and" | "or" | "not");
    }
    false
}

fn has_python_word(bare: &str) -> bool {
    PYTHON_WORDS
        .iter()
        .any(|word| contains_whole_word(bare, word))
}

fn contains_whole_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(start, found)| {
        let before = text[..start].chars().next_back();
        let after = text[start + found.len()..].chars().next();
        !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char)
    })
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// The variables `condition` reads, in order of first appearance, each with
/// the kind its read sites imply. A name read several ways keeps the
/// strongest kind. `kinds` holds what the rest of the script already says
/// about each name — a `define` literal or an earlier condition — so a name
/// compared with a name of known kind takes that kind instead of the
/// string default.
pub(super) fn reads(condition: &str, kinds: &HashMap<String, ReadKind>) -> Vec<(String, ReadKind)> {
    let tokens = tokenize(condition);
    let mut out: Vec<(String, ReadKind)> = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let Token::Name(name) = token else {
            continue;
        };
        let mut kind = neighbor_kind(&tokens, index, kinds);
        // What the script already knows about the name outranks a guess from
        // this one condition.
        if let Some(known) = kinds.get(*name)
            && rank(*known) > rank(kind)
        {
            kind = *known;
        }
        match out.iter_mut().find(|(seen, _)| seen == name) {
            Some((_, seen)) if rank(*seen) < rank(kind) => *seen = kind,
            Some((_, _)) => {}
            None => out.push(((*name).to_owned(), kind)),
        }
    }
    out
}

/// Splits a condition into tokens. String literals are one token; a `-`
/// before a digit, at the start or after an operator, belongs to the number
/// (`x == -1`). Anything outside the shared subset ends the scan —
/// [`is_fabellum`] rejected those conditions before [`reads`] ever sees
/// them.
fn tokenize(condition: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut rest = condition;
    while let Some(first) = rest.chars().next() {
        if first.is_whitespace() || matches!(first, '(' | ')') {
            rest = &rest[first.len_utf8()..];
        } else if first == '"' || first == '\'' {
            let Some(end) = string_span(rest) else {
                break;
            };
            tokens.push(Token::Str);
            rest = &rest[end..];
        } else if first.is_ascii_digit() {
            tokens.push(Token::Number);
            rest = &rest[number_span(rest)..];
        } else if first == '-' && is_negative(rest, tokens.last()) {
            tokens.push(Token::Number);
            rest = &rest[1 + number_span(&rest[1..])..];
        } else if first.is_alphabetic() || first == '_' {
            let end = word_span(rest);
            let word = &rest[..end];
            tokens.push(if CONDITION_WORDS.contains(&word) {
                Token::Word
            } else {
                Token::Name(word)
            });
            rest = &rest[end..];
        } else if "=<>!+-*/%".contains(first) {
            tokens.push(Token::Op);
            rest = &rest[op_span(rest)..];
        } else {
            break;
        }
    }
    tokens
}

/// True when `-` at the start of `rest` opens a negative number: a digit
/// follows and no value token precedes it.
fn is_negative(rest: &str, previous: Option<&Token<'_>>) -> bool {
    rest.chars().nth(1).is_some_and(|ch| ch.is_ascii_digit())
        && previous.is_none_or(|token| matches!(token, Token::Op))
}

/// The length of the string literal at the start of `text`, escapes
/// included.
fn string_span(text: &str) -> Option<usize> {
    let quote = text.chars().next()?;
    let mut escaped = false;
    for (offset, ch) in text.char_indices().skip(1) {
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == quote {
            return Some(offset + ch.len_utf8());
        }
    }
    None
}

/// The length of the number at the start of `text`: digits and at most one
/// decimal point between digits.
fn number_span(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut end = 0;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    if end < bytes.len() && bytes[end] == b'.' {
        let mut dot = end + 1;
        while dot < bytes.len() && bytes[dot].is_ascii_digit() {
            dot += 1;
        }
        if dot > end + 1 {
            end = dot;
        }
    }
    end
}

/// The length of the word at the start of `text`.
fn word_span(text: &str) -> usize {
    text.char_indices()
        .find(|&(_, ch)| !is_word_char(ch))
        .map_or(text.len(), |(offset, _)| offset)
}

/// The length of the operator run at the start of `text` (`==`, `>=`, …).
fn op_span(text: &str) -> usize {
    text.char_indices()
        .find(|&(_, ch)| !"=<>!+-*/%".contains(ch))
        .map_or(text.len(), |(offset, _)| offset)
}

/// The kind the name at `index` takes from its neighbors: an operator next
/// to a number says integer, next to a string or another name says string;
/// anything else (bare, `and`/`or`/`not`) says boolean. Both sides count,
/// strongest wins.
fn neighbor_kind(
    tokens: &[Token<'_>],
    index: usize,
    kinds: &HashMap<String, ReadKind>,
) -> ReadKind {
    let right = side_kind(tokens.get(index + 1), tokens.get(index + 2), kinds);
    let left = index.checked_sub(1).and_then(|i| {
        side_kind(
            tokens.get(i),
            i.checked_sub(1).and_then(|j| tokens.get(j)),
            kinds,
        )
    });
    match (right, left) {
        (Some(x), Some(y)) => Some(if rank(x) >= rank(y) { x } else { y }),
        // One side says nothing (bare, or an `and`/`or`/`not` neighbor);
        // `(None, None)` is covered by the or-pattern with `kind = None`.
        (kind, None) | (None, kind) => kind,
    }
    .unwrap_or(ReadKind::Bool)
}

/// The kind implied when `between` is an operator and `other` the token
/// beyond it. A name neighbor takes the kind the script already knows it
/// holds, falling back to string — the two sides of a comparison must
/// agree.
fn side_kind(
    between: Option<&Token<'_>>,
    other: Option<&Token<'_>>,
    kinds: &HashMap<String, ReadKind>,
) -> Option<ReadKind> {
    match (between?, other?) {
        (Token::Op, Token::Number) => Some(ReadKind::Int),
        (Token::Op, Token::Str) => Some(ReadKind::Str),
        (Token::Op, Token::Name(name)) => Some(kinds.get(*name).copied().unwrap_or(ReadKind::Str)),
        _ => None,
    }
}

/// The variables read in conditions but never introduced — Ren'Py globals
/// set in `python:` blocks, which the import skips — each paired with the
/// fresh-game value to declare it as. Sorted by name, so imports are stable.
pub(crate) fn phantoms(
    reads: &[(String, ReadKind)],
    declared: &HashSet<String>,
) -> Vec<(String, &'static str)> {
    let mut merged: BTreeMap<String, ReadKind> = BTreeMap::new();
    for (name, kind) in reads {
        let slot = merged.entry(name.clone()).or_insert(*kind);
        if rank(*kind) > rank(*slot) {
            *slot = *kind;
        }
    }
    merged
        .into_iter()
        .filter(|(name, _)| !declared.contains(name))
        .map(|(name, kind)| {
            let value = match kind {
                ReadKind::Bool => "false",
                ReadKind::Int => "0",
                ReadKind::Str => "\"\"",
            };
            (name, value)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{ReadKind, is_fabellum};
    use std::collections::HashMap;

    /// Reads with no known kinds — what a condition says on its own.
    fn reads(condition: &str) -> Vec<(String, ReadKind)> {
        super::reads(condition, &HashMap::new())
    }

    #[test]
    fn reads_take_a_known_kind_from_a_name_neighbor() {
        let kinds = HashMap::from([("DRAW".to_owned(), ReadKind::Int)]);
        // `_return` takes the integer kind of `DRAW`; `DRAW` keeps its own.
        assert_eq!(
            super::reads("_return == DRAW", &kinds),
            [
                ("_return".to_owned(), ReadKind::Int),
                ("DRAW".to_owned(), ReadKind::Int),
            ]
        );
    }

    #[test]
    fn reads_spread_a_known_kind_to_a_name_compared_with_it() {
        let kinds = HashMap::from([("_return".to_owned(), ReadKind::Int)]);
        assert_eq!(
            super::reads("_return == player_color", &kinds),
            [
                ("_return".to_owned(), ReadKind::Int),
                ("player_color".to_owned(), ReadKind::Int),
            ]
        );
    }

    #[test]
    fn reads_classify_bare_names_as_bool() {
        assert_eq!(
            reads("not tc_text or playthroughflag"),
            [
                ("tc_text".to_owned(), ReadKind::Bool),
                ("playthroughflag".to_owned(), ReadKind::Bool),
            ]
        );
    }

    #[test]
    fn reads_classify_compared_names() {
        assert_eq!(reads("score > 1"), [("score".to_owned(), ReadKind::Int)]);
        assert_eq!(
            reads("end_id == \"bad\""),
            [("end_id".to_owned(), ReadKind::Str)]
        );
        assert_eq!(reads("x != -1.5"), [("x".to_owned(), ReadKind::Int)]);
        // A name compared with another name is a string: the two must agree.
        assert_eq!(
            reads("_return == m1"),
            [
                ("_return".to_owned(), ReadKind::Str),
                ("m1".to_owned(), ReadKind::Str)
            ]
        );
    }

    #[test]
    fn reads_keep_the_strongest_kind() {
        // Bare in one place, numeric in another: the numeric compare wins,
        // because `false > 1` would not compile.
        assert_eq!(reads("x or x > 1"), [("x".to_owned(), ReadKind::Int)]);
    }

    #[test]
    fn reads_ignore_literals_keywords_and_arithmetic_only_numbers() {
        assert_eq!(reads("1 + 2 > 3"), Vec::new());
        assert_eq!(reads("true and false"), Vec::new());
        assert_eq!(reads("x % 2 == 0"), [("x".to_owned(), ReadKind::Int)]);
    }

    #[test]
    fn accepts_plain_expressions() {
        assert!(is_fabellum("trust > 3"));
        assert!(is_fabellum("a and b or not c"));
        assert!(is_fabellum("x == 5"));
        assert!(is_fabellum("x != -1.5"));
        assert!(is_fabellum("x % 2 == 0"));
        assert!(is_fabellum("trust and score >= 10"));
    }

    #[test]
    fn rejects_member_access_and_calls() {
        assert!(!is_fabellum("persistent.hdisabled"));
        assert!(!is_fabellum("renpy.ios"));
        assert!(!is_fabellum("seen_scene(\"R9a\")"));
        assert!(!is_fabellum("f(a, b)"));
        assert!(!is_fabellum("x[0]"));
    }

    #[test]
    fn grouping_parens_group_expressions_but_calls_do_not() {
        assert!(is_fabellum("(2 + 7) * 2"));
        assert!(is_fabellum("x == (a or b)"));
        assert!(is_fabellum("not (a and b)"));
        assert!(is_fabellum("(a)"));
        assert!(is_fabellum("((a or b) and c) or d"));
        assert!(!is_fabellum("f(a)"));
        assert!(!is_fabellum("f()"));
        assert!(!is_fabellum("(a)(b)"));
        assert!(!is_fabellum("x (1)"));
        assert!(!is_fabellum("(a"));
        assert!(!is_fabellum("a)"));
    }

    #[test]
    fn rejects_python_only_words() {
        assert!(!is_fabellum("x is None"));
        assert!(!is_fabellum("x in items"));
        assert!(!is_fabellum("a if b else c"));
        assert!(!is_fabellum("x == True"));
        assert!(!is_fabellum("x == False"));
        assert!(!is_fabellum("x == None"));
    }

    #[test]
    fn dots_and_parens_inside_strings_are_fine() {
        assert!(is_fabellum("choice == \"a.b\""));
        assert!(is_fabellum("x == 'it\\'s (fine)'"));
        assert!(!is_fabellum("\"unclosed"));
    }

    #[test]
    fn word_boundaries_are_respected() {
        // `in`/`is` inside longer names are ordinary variables.
        assert!(is_fabellum("training > 0"));
        assert!(is_fabellum("island > 0"));
        assert!(is_fabellum("x == int"));
    }
}
