// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Character-scanning state machine behind [`tokenize`].

mod literals;

use super::error::LexError;
use super::tokens::Token;
use std::iter::Peekable;
use std::str::Chars;

/// Tokenizes Fabellum Script source into a stream of [`Token`]s.
///
/// # Errors
///
/// Returns [`LexError`] on malformed input: unknown characters, unterminated
/// strings, unknown escapes, out-of-range numbers, or mismatched indentation.
pub fn tokenize(input: &str) -> Result<Vec<Token>, LexError> {
    let mut scan = Scan::new(input);
    scan.run(None)?;
    Ok(scan.tokens)
}

pub(crate) fn located(input: &str) -> Result<(Vec<Token>, Vec<usize>), LexError> {
    let mut scan = Scan::new(input);
    let mut lines = Vec::new();
    scan.run(Some(&mut lines))?;
    Ok((scan.tokens, lines))
}

/// Mutable state of the lexer: the input cursor, emitted tokens, and the
/// indentation context.
struct Scan<'a> {
    chars: Peekable<Chars<'a>>,
    tokens: Vec<Token>,
    indent_stack: Vec<usize>,
    at_line_start: bool,
    line_indent: usize,
    line: usize,
    col: usize,
}

impl<'a> Scan<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            chars: input.chars().peekable(),
            tokens: Vec::new(),
            indent_stack: vec![0],
            at_line_start: true,
            line_indent: 0,
            line: 0,
            col: 0,
        }
    }

    /// Scans the whole input, flushing open indent levels at end of input.
    ///
    /// # Errors
    ///
    /// Propagates errors from token scanning and indent resolution.
    fn run(&mut self, mut lines: Option<&mut Vec<usize>>) -> Result<(), LexError> {
        while let Some(&c) = self.chars.peek() {
            if self.at_line_start && self.skip_line_prefix()? {
                continue;
            }
            let line = self.line + 1;
            self.scan_token(c)?;
            if let Some(list) = lines.as_deref_mut() {
                list.resize(self.tokens.len(), line);
            }
        }
        while self.indent_stack.len() > 1 {
            self.indent_stack.pop();
            self.tokens.push(Token::Dedent);
        }
        self.tokens.push(Token::Eof);
        Ok(())
    }

    /// Consumes the next character, keeping line/column positions up to date.
    fn next_char(&mut self) -> Option<char> {
        let mut ch = self.chars.next()?;
        if ch == '\r' {
            self.chars.next_if_eq(&'\n');
            ch = '\n';
        }
        if ch == '\n' {
            self.line += 1;
            self.col = 0;
        } else {
            self.col += 1;
        }
        Some(ch)
    }

    /// Consumes the next character only if `predicate` accepts it.
    fn next_char_if(&mut self, predicate: impl FnOnce(char) -> bool) -> Option<char> {
        if self.chars.peek().is_some_and(|&c| predicate(c)) {
            self.next_char()
        } else {
            None
        }
    }

    /// The character right after the peeked one, consuming neither.
    fn peeked_next(&self) -> Option<char> {
        let mut probe = self.chars.clone();
        probe.next();
        probe.peek().copied()
    }

    /// 1-based position of the cursor: the next character to be consumed.
    fn pos(&self) -> (usize, usize) {
        (self.line + 1, self.col + 1)
    }

    /// Builds an error at the current cursor position.
    fn error(&self, message: impl Into<String>) -> LexError {
        Self::error_at(self.pos(), message)
    }

    /// Builds an error at an explicit position captured earlier.
    fn error_at(at: (usize, usize), message: impl Into<String>) -> LexError {
        let (line, column) = at;
        LexError {
            message: message.into(),
            line,
            column,
        }
    }

    /// Consumes indentation, blank lines, and comments at the start of a line,
    /// resolving the indent stack once real content appears. Returns `true`
    /// while the next character is still part of the line prefix.
    ///
    /// # Errors
    ///
    /// Propagates indent-mismatch errors from [`Self::resolve_indent`].
    fn skip_line_prefix(&mut self) -> Result<bool, LexError> {
        let Some(&c) = self.chars.peek() else {
            return Ok(false);
        };
        if c == ' ' || c == '\t' {
            self.line_indent += if c == '\t' { 4 } else { 1 };
            self.next_char();
            return Ok(true);
        }
        if c == '\n' || c == '\r' {
            self.next_char();
            self.line_indent = 0;
            return Ok(true);
        }
        if c == '#' {
            self.skip_comment();
            return Ok(true);
        }
        self.resolve_indent(self.line_indent)?;
        self.at_line_start = false;
        Ok(false)
    }

    /// Scans one non-prefix character and pushes the tokens it produces.
    ///
    /// # Errors
    ///
    /// Returns [`LexError`] on unexpected characters or malformed literals.
    fn scan_token(&mut self, c: char) -> Result<(), LexError> {
        match c {
            ' ' | '\t' => {
                self.next_char();
            }
            '\n' | '\r' => {
                self.next_char();
                self.tokens.push(Token::Newline);
                self.at_line_start = true;
                self.line_indent = 0;
            }
            '#' => self.skip_comment(),
            ':' => {
                self.next_char();
                self.tokens.push(Token::Colon);
            }
            quote @ ('"' | '\'') => self.push_string(quote)?,
            _ if c.is_ascii_digit() => self.push_number()?,
            // A `.` followed by a digit opens a Python-style float (`.5`);
            // any other `.` stays an error.
            '.' if self.peeked_next().is_some_and(|next| next.is_ascii_digit()) => {
                self.push_number()?;
            }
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
                let mut probe = self.chars.clone();
                probe.next();
                if probe.peek() != Some(&c) {
                    return Err(self.error(format!("lone `{c}`; expected `{c}{c}`")));
                }
                self.next_char();
                self.next_char();
                self.tokens
                    .push(if c == '&' { Token::And } else { Token::Or });
            }
            '(' => {
                self.next_char();
                self.tokens.push(Token::LParen);
            }
            ')' => {
                self.next_char();
                self.tokens.push(Token::RParen);
            }
            ',' => {
                self.next_char();
                self.tokens.push(Token::Comma);
            }
            '$' => {
                self.next_char();
                self.tokens.push(Token::Dollar);
            }
            _ => return Err(self.error(format!("unexpected character `{c}`"))),
        }
        Ok(())
    }

    /// Emits [`Token::Indent`] / [`Token::Dedent`] tokens that bring the indent
    /// stack to `width`. A dedent must land exactly on an outer level.
    ///
    /// # Errors
    ///
    /// Returns [`LexError`] when `width` matches no open indentation level.
    fn resolve_indent(&mut self, width: usize) -> Result<(), LexError> {
        if self.indent_stack.last().is_some_and(|&top| top < width) {
            self.indent_stack.push(width);
            self.tokens.push(Token::Indent);
            return Ok(());
        }
        while self.indent_stack.len() > 1
            && self.indent_stack.last().is_some_and(|&top| top > width)
        {
            self.indent_stack.pop();
            self.tokens.push(Token::Dedent);
        }
        if self.indent_stack.last().is_none_or(|&top| top != width) {
            return Err(self.error("unindent does not match any outer indentation level"));
        }
        Ok(())
    }
}
