// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Literal scanners for [`Scan`]: operators, strings, numbers, words, comments.

use crate::lexer::error::LexError;
use crate::lexer::tokens::{Token, keyword};

use super::Scan;

impl Scan<'_> {
    /// Consumes an operator character plus an optional `=` suffix and pushes the
    /// corresponding token: `single` without the suffix, `compound` with it.
    pub(super) fn push_operator(&mut self, single: Token, compound: Token) {
        self.next_char();
        if self.chars.peek() == Some(&'=') {
            self.next_char();
            self.tokens.push(compound);
        } else {
            self.tokens.push(single);
        }
    }

    /// Consumes a quoted string literal, including both quotes, and pushes `Str`.
    /// Decodes \a, \b, \v, \f and the escapes `\n`, `\t`, `\r`, `\"`, `\'`, `\\`.
    ///
    /// # Errors
    ///
    /// Returns [`LexError`] on an unterminated literal or an unknown escape.
    pub(super) fn push_string(&mut self, quote: char) -> Result<(), LexError> {
        let start = self.pos();
        self.next_char();
        let mut text = String::new();
        loop {
            let at = self.pos();
            let Some(ch) = self.next_char() else {
                return Err(Self::error_at(start, "unterminated string literal"));
            };
            if ch == quote {
                break;
            }
            if ch != '\\' {
                text.push(ch);
                continue;
            }
            let Some(escaped) = self.next_char() else {
                return Err(Self::error_at(start, "unterminated string literal"));
            };
            match escaped {
                'a' => text.push('\u{7}'),
                'b' => text.push('\u{8}'),
                'v' => text.push('\u{b}'),
                'f' => text.push('\u{c}'),
                'n' => text.push('\n'),
                't' => text.push('\t'),
                'r' => text.push('\r'),
                '"' => text.push('"'),
                '\'' => text.push('\''),
                '\\' => text.push('\\'),
                other => {
                    return Err(Self::error_at(at, format!("unknown escape `\\{other}`")));
                }
            }
        }
        self.tokens.push(Token::Str(text));
        Ok(())
    }

    /// Consumes an integer or float literal, `_` allowed as a digit separator,
    /// and pushes `Int` or `Float`.
    ///
    /// # Errors
    ///
    /// Returns [`LexError`] when the literal does not fit its type.
    pub(super) fn push_number(&mut self) -> Result<(), LexError> {
        let start = self.pos();
        let mut digits = String::new();
        let mut is_float = false;
        while let Some(&ch) = self.chars.peek() {
            if ch.is_ascii_digit() {
                digits.push(ch);
                self.next_char();
            } else if ch == '_' {
                self.next_char();
            } else if ch == '.' && !is_float {
                digits.push('.');
                is_float = true;
                self.next_char();
            } else {
                break;
            }
        }
        if self.push_exponent(&mut digits) {
            is_float = true;
        }
        if is_float {
            match digits.parse::<f64>() {
                Ok(value) => self.tokens.push(Token::Float(value)),
                Err(_) => {
                    return Err(Self::error_at(
                        start,
                        format!("invalid float literal `{digits}`"),
                    ));
                }
            }
        } else {
            match digits.parse::<i64>() {
                Ok(value) => self.tokens.push(Token::Int(value)),
                Err(_) => {
                    return Err(Self::error_at(
                        start,
                        format!("integer literal `{digits}` out of range"),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Consumes an `e`/`E` exponent with an optional sign and digits, appending
    /// it to `digits`, and reports whether one was consumed. A malformed
    /// exponent (no digits) is left for the following tokens.
    fn push_exponent(&mut self, digits: &mut String) -> bool {
        if !matches!(self.chars.peek(), Some('e' | 'E')) {
            return false;
        }
        let mut probe = self.chars.clone();
        probe.next();
        if probe.peek().is_some_and(|&c| c == '+' || c == '-') {
            probe.next();
        }
        if !probe.peek().is_some_and(|&c| c.is_ascii_digit()) {
            return false;
        }
        digits.push('e');
        self.next_char();
        if let Some(sign) = self.next_char_if(|c| c == '+' || c == '-') {
            digits.push(sign);
        }
        while let Some(&ch) = self.chars.peek() {
            if ch.is_ascii_digit() {
                digits.push(ch);
                self.next_char();
            } else {
                break;
            }
        }
        true
    }

    /// Skips a `#` comment up to, but not including, the newline or end of input.
    pub(super) fn skip_comment(&mut self) {
        while let Some(&ch) = self.chars.peek() {
            if matches!(ch, '\n' | '\r') {
                break;
            }
            self.next_char();
        }
    }

    /// Consumes a bare word and pushes its keyword token or an `Ident`.
    pub(super) fn push_word(&mut self) {
        let mut word = String::new();
        while let Some(&ch) = self.chars.peek() {
            if ch.is_alphanumeric() || ch == '_' {
                word.push(ch);
                self.next_char();
            } else {
                break;
            }
        }
        match keyword(&word) {
            Some(token) => self.tokens.push(token),
            None => self.tokens.push(Token::Ident(word)),
        }
    }
}
