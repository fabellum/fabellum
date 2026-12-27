// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Condition validation. Ren'Py conditions are Python expressions; Fabellum
//! Script conditions only support names, literals, comparison and arithmetic
//! operators, and `and`/`or`/`not`. A condition Fabellum cannot parse is
//! skipped with a warning instead of emitted.

/// Python words that have no Fabellum equivalent inside a condition.
const PYTHON_WORDS: [&str; 7] = ["is", "in", "if", "else", "True", "False", "None"];

/// Returns true when `condition` is a Fabellum Script expression. Member
/// access (`a.b`), calls (`f(x)`), subscripts (`a[i]`), and Python-only
/// words are rejected; characters inside string literals are ignored.
pub(super) fn is_fabellum(condition: &str) -> bool {
    let mut bare = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    // A `.` after a digit is a decimal point; the next character decides.
    let mut dot = false;
    for ch in condition.chars() {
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
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' | ')' | '[' | ']' | '{' | '}' | ',' | ':' => return false,
            // A `.` between digits is a decimal point (`score >= 1.5`); any
            // other `.` is member access, which Fabellum has no equivalent
            // of.
            '.' if bare.ends_with(|c: char| c.is_ascii_digit()) => dot = true,
            c if c.is_alphanumeric() || c == '_' || c.is_whitespace() => bare.push(c),
            '=' | '<' | '>' | '!' | '+' | '-' | '*' | '/' | '%' => {}
            _ => return false,
        }
    }
    quote.is_none() && !dot && !has_python_word(&bare)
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

#[cfg(test)]
mod tests {
    use super::is_fabellum;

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
        assert!(!is_fabellum("(a or b) and c"));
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
