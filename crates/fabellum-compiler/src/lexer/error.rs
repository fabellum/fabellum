// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Lexical errors with source positions.

use std::fmt;

/// A lexical error together with its 1-based position in the source.
#[derive(Debug, Clone, PartialEq)]
pub struct LexError {
    /// Human-readable description of the problem.
    pub message: String,
    /// 1-based line number where the error was detected.
    pub line: usize,
    /// 1-based column number where the error was detected.
    pub column: usize,
}

impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at {}:{}", self.message, self.line, self.column)
    }
}

impl std::error::Error for LexError {}
