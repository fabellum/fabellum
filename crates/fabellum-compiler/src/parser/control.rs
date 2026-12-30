// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Transfers of control and empty statements.

use super::{ParseError, Parser, Statement, Token};

impl Parser<'_> {
    pub(super) fn parse_jump(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let label = self.expect_name()?;
        self.end_statement()?;
        Ok(Statement::Jump { label })
    }

    /// `call label(args)` — the arguments bind positionally to the target
    /// label's parameters (spec §4.1); the parenthesized list is optional.
    pub(super) fn parse_call(&mut self) -> Result<Statement, ParseError> {
        self.bump();

        // Check for `call screen name(args)`
        if let Some(Token::Screen) = self.peek() {
            return self.parse_call_screen();
        }

        let label = self.expect_name()?;
        let args = if self.peek() == Some(&Token::LParen) {
            self.parse_args()?
        } else {
            Vec::new()
        };
        self.end_statement()?;
        Ok(Statement::Call { label, args })
    }

    /// Parses `call screen name(args)` (spec §4.16).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed call screen statements.
    fn parse_call_screen(&mut self) -> Result<Statement, ParseError> {
        self.bump(); // consume "screen"
        let name = self.expect_ident()?;
        let args = if self.peek() == Some(&Token::LParen) {
            self.parse_args()?
        } else {
            Vec::new()
        };
        self.end_statement()?;
        Ok(Statement::CallScreen { name, args })
    }

    pub(super) fn parse_return(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        self.end_statement()?;
        Ok(Statement::Return)
    }

    pub(super) fn parse_break(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        self.end_statement()?;
        Ok(Statement::Break)
    }

    pub(super) fn parse_continue(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        self.end_statement()?;
        Ok(Statement::Continue)
    }

    pub(super) fn parse_pass(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        self.end_statement()?;
        Ok(Statement::Pass)
    }
}
