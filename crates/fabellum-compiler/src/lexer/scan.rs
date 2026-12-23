// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Character-scanning state machine behind [`tokenize`].

use super::tokens::{Token, keyword};
use std::iter::Peekable;
use std::str::Chars;

/// Tokenizes Fabellum Script source into a stream of [`Token`]s.
#[must_use]
pub fn tokenize(input: &str) -> Vec<Token> {
    let mut scan = Scan::new(input);
    scan.run();
    scan.tokens
}

/// Mutable state of the lexer: the input cursor, emitted tokens, and the
/// indentation context.
struct Scan<'a> {
    chars: Peekable<Chars<'a>>,
    tokens: Vec<Token>,
    indent_stack: Vec<usize>,
    at_line_start: bool,
    line_indent: usize,
}

impl<'a> Scan<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            chars: input.chars().peekable(),
            tokens: Vec::new(),
            indent_stack: vec![0],
            at_line_start: true,
            line_indent: 0,
        }
    }

    /// Scans the whole input, flushing open indent levels at end of input.
    fn run(&mut self) {
        while let Some(&c) = self.chars.peek() {
            if self.at_line_start && self.skip_line_prefix() {
                continue;
            }
            self.scan_token(c);
        }
        while self.indent_stack.len() > 1 {
            self.indent_stack.pop();
            self.tokens.push(Token::Dedent);
        }
        self.tokens.push(Token::Eof);
    }

    /// Consumes indentation, blank lines, and comments at the start of a line,
    /// resolving the indent stack once real content appears. Returns `true`
    /// while the next character is still part of the line prefix.
    fn skip_line_prefix(&mut self) -> bool {
        let Some(&c) = self.chars.peek() else {
            return false;
        };
        if c == ' ' || c == '\t' {
            self.line_indent += if c == '\t' { 4 } else { 1 };
            self.chars.next();
            return true;
        }
        if c == '\n' || c == '\r' {
            self.chars.next();
            if c == '\n' {
                self.line_indent = 0;
            }
            return true;
        }
        if c == '#' {
            self.skip_comment();
            return true;
        }
        self.resolve_indent(self.line_indent);
        self.at_line_start = false;
        false
    }

    /// Scans one non-prefix character and pushes the tokens it produces.
    fn scan_token(&mut self, c: char) {
        match c {
            ' ' | '\t' | '\r' => {
                self.chars.next();
            }
            '\n' => {
                self.chars.next();
                self.tokens.push(Token::Newline);
                self.at_line_start = true;
                self.line_indent = 0;
            }
            '#' => self.skip_comment(),
            ':' => {
                self.chars.next();
                self.tokens.push(Token::Colon);
            }
            quote @ ('"' | '\'') => self.push_string(quote),
            _ if c.is_ascii_digit() => self.push_number(),
            _ if c.is_alphabetic() || c == '_' => self.push_word(),
            '+' => self.push_operator(Token::Plus, Token::PlusEq),
            '-' => self.push_operator(Token::Minus, Token::MinusEq),
            '*' => self.push_operator(Token::Star, Token::StarEq),
            '/' => self.push_operator(Token::Slash, Token::SlashEq),
            '%' => self.push_operator(Token::Percent, Token::PercentEq),
            '=' => self.push_operator(Token::Assign, Token::EqEq),
            '<' => self.push_operator(Token::Lt, Token::Le),
            '>' => self.push_operator(Token::Gt, Token::Ge),
            '!' => self.push_operator(Token::Not, Token::NotEq),
            '&' | '|' => {
                self.chars.next();
                if self.chars.peek() == Some(&c) {
                    self.chars.next();
                    self.tokens
                        .push(if c == '&' { Token::And } else { Token::Or });
                }
            }
            '(' => {
                self.chars.next();
                self.tokens.push(Token::LParen);
            }
            ')' => {
                self.chars.next();
                self.tokens.push(Token::RParen);
            }
            ',' => {
                self.chars.next();
                self.tokens.push(Token::Comma);
            }
            '$' => {
                self.chars.next();
                self.tokens.push(Token::Dollar);
            }
            _ => {
                self.chars.next();
            }
        }
    }

    /// Consumes an operator character plus an optional `=` suffix and pushes the
    /// corresponding token: `single` without the suffix, `compound` with it.
    fn push_operator(&mut self, single: Token, compound: Token) {
        self.chars.next();
        if self.chars.peek() == Some(&'=') {
            self.chars.next();
            self.tokens.push(compound);
        } else {
            self.tokens.push(single);
        }
    }

    /// Consumes a quoted string literal, including both quotes, and pushes `Str`.
    /// Decodes the escapes `\n`, `\"`, `\'`, `\\`; unknown escapes keep the
    /// backslash verbatim (the error cycle will reject them).
    fn push_string(&mut self, quote: char) {
        self.chars.next();
        let mut text = String::new();
        while let Some(&ch) = self.chars.peek() {
            if ch == quote {
                self.chars.next();
                break;
            }
            if ch == '\\' {
                self.chars.next();
                match self.chars.next() {
                    Some('n') => text.push('\n'),
                    Some('"') => text.push('"'),
                    Some('\'') => text.push('\''),
                    Some('\\') => text.push('\\'),
                    Some(other) => {
                        text.push('\\');
                        text.push(other);
                    }
                    None => break,
                }
                continue;
            }
            text.push(ch);
            self.chars.next();
        }
        self.tokens.push(Token::Str(text));
    }

    /// Consumes an integer or float literal, `_` allowed as a digit separator,
    /// and pushes `Int` or `Float`.
    fn push_number(&mut self) {
        let mut digits = String::new();
        let mut is_float = false;
        while let Some(&ch) = self.chars.peek() {
            if ch.is_ascii_digit() {
                digits.push(ch);
                self.chars.next();
            } else if ch == '_' {
                self.chars.next();
            } else if ch == '.' && !is_float {
                digits.push('.');
                is_float = true;
                self.chars.next();
            } else {
                break;
            }
        }
        if self.push_exponent(&mut digits) {
            is_float = true;
        }
        if is_float {
            self.tokens
                .push(Token::Float(digits.parse().unwrap_or(0.0)));
        } else {
            self.tokens.push(Token::Int(digits.parse().unwrap_or(0)));
        }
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
        self.chars.next();
        if let Some(sign) = self.chars.next_if(|&c| c == '+' || c == '-') {
            digits.push(sign);
        }
        while let Some(&ch) = self.chars.peek() {
            if ch.is_ascii_digit() {
                digits.push(ch);
                self.chars.next();
            } else {
                break;
            }
        }
        true
    }

    /// Skips a `#` comment up to, but not including, the newline or end of input.
    fn skip_comment(&mut self) {
        while let Some(&ch) = self.chars.peek() {
            if ch == '\n' {
                break;
            }
            self.chars.next();
        }
    }

    /// Emits [`Token::Indent`] / [`Token::Dedent`] tokens that bring the indent
    /// stack to `width`. Mismatched indentation is handled leniently for now;
    /// a later error cycle will reject it.
    fn resolve_indent(&mut self, width: usize) {
        while self.indent_stack.len() > 1
            && self.indent_stack.last().is_some_and(|&top| top > width)
        {
            self.indent_stack.pop();
            self.tokens.push(Token::Dedent);
        }
        if self.indent_stack.last().is_some_and(|&top| top < width) {
            self.indent_stack.push(width);
            self.tokens.push(Token::Indent);
        }
    }

    /// Consumes a bare word and pushes its keyword token or an `Ident`.
    fn push_word(&mut self) {
        let mut word = String::new();
        while let Some(&ch) = self.chars.peek() {
            if ch.is_alphanumeric() || ch == '_' {
                word.push(ch);
                self.chars.next();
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
