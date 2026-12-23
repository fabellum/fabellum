// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Lexer for Fabellum Script: source text → token stream.

/// A lexical token of Fabellum Script.
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    /// The `label` keyword.
    Label,
    /// An identifier: character, variable, or label name.
    Ident(String),
    /// A string literal: `"text"` or `'text'`.
    Str(String),
    /// An integer literal: `42`, `1_000`.
    Int(i64),
    /// A float literal: `3.14`.
    Float(f64),
    /// The `:` character.
    Colon,
    /// End of input.
    Eof,
}

/// Tokenizes Fabellum Script source into a stream of [`Token`]s.
#[must_use]
pub fn tokenize(input: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();

    while let Some(&c) = chars.peek() {
        match c {
            ' ' | '\t' => {
                chars.next();
            }
            '#' => {
                // Line comment: skip until end of line or end of input.
                while let Some(&ch) = chars.peek() {
                    if ch == '\n' {
                        break;
                    }
                    chars.next();
                }
            }
            ':' => {
                chars.next();
                tokens.push(Token::Colon);
            }
            '"' | '\'' => {
                let quote = c;
                chars.next();
                let mut text = String::new();
                while let Some(&ch) = chars.peek() {
                    if ch == quote {
                        chars.next();
                        break;
                    }
                    text.push(ch);
                    chars.next();
                }
                tokens.push(Token::Str(text));
            }
            c if c.is_ascii_digit() => {
                let mut digits = String::new();
                let mut is_float = false;
                while let Some(&ch) = chars.peek() {
                    if ch.is_ascii_digit() {
                        digits.push(ch);
                        chars.next();
                    } else if ch == '_' {
                        chars.next();
                    } else if ch == '.' && !is_float {
                        digits.push('.');
                        is_float = true;
                        chars.next();
                    } else {
                        break;
                    }
                }
                if is_float {
                    tokens.push(Token::Float(digits.parse().unwrap_or(0.0)));
                } else {
                    tokens.push(Token::Int(digits.parse().unwrap_or(0)));
                }
            }
            c if c.is_alphabetic() || c == '_' => {
                let mut word = String::new();
                while let Some(&ch) = chars.peek() {
                    if ch.is_alphanumeric() || ch == '_' {
                        word.push(ch);
                        chars.next();
                    } else {
                        break;
                    }
                }
                if word == "label" {
                    tokens.push(Token::Label);
                } else {
                    tokens.push(Token::Ident(word));
                }
            }
            _ => {
                chars.next();
            }
        }
    }

    tokens.push(Token::Eof);
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexes_a_label_header() {
        let tokens = tokenize("label start:");
        assert_eq!(
            tokens,
            vec![
                Token::Label,
                Token::Ident("start".to_owned()),
                Token::Colon,
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_a_double_quoted_string() {
        let tokens = tokenize("mei \"hello\"");
        assert_eq!(
            tokens,
            vec![
                Token::Ident("mei".to_owned()),
                Token::Str("hello".to_owned()),
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_a_single_quoted_string() {
        let tokens = tokenize("mei 'hi'");
        assert_eq!(
            tokens,
            vec![
                Token::Ident("mei".to_owned()),
                Token::Str("hi".to_owned()),
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_an_integer() {
        assert_eq!(tokenize("123"), vec![Token::Int(123), Token::Eof]);
    }

    #[test]
    fn lexes_an_integer_with_underscores() {
        assert_eq!(tokenize("1_000"), vec![Token::Int(1000), Token::Eof]);
    }

    #[test]
    fn lexes_a_float() {
        assert_eq!(tokenize("2.5"), vec![Token::Float(2.5), Token::Eof]);
    }

    #[test]
    fn skips_a_line_comment() {
        assert_eq!(tokenize("# a comment"), vec![Token::Eof]);
    }
}
