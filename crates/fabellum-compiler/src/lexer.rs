// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Lexer for Fabellum Script: source text → token stream.

/// A lexical token of Fabellum Script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    /// The `label` keyword.
    Label,
    /// An identifier: character, variable, or label name.
    Ident(String),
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
            ':' => {
                chars.next();
                tokens.push(Token::Colon);
            }
            c if c.is_alphabetic() || c == '_' => {
                let mut word = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_alphanumeric() || c == '_' {
                        word.push(c);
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
}
