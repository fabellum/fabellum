// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Block-structured statements: `label`, `menu`, and `if`/`elif`/`else`.

use crate::ast::{Branch, Choice, Statement};
use crate::lexer::Token;

use super::{ParseError, Parser};

impl Parser<'_> {
    /// Parses `label name:` followed by an indented block.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed labels or blocks.
    pub(super) fn parse_label(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let name = self.expect_ident()?;
        self.expect(&Token::Colon, "`:`")?;
        let body = self.parse_indented_block(Self::parse_statement)?;
        Ok(Statement::Label { name, body })
    }

    /// Parses an indented block: newline, `Indent`, items, `Dedent`.
    fn parse_indented_block<T>(
        &mut self,
        mut parse_item: impl FnMut(&mut Self) -> Result<T, ParseError>,
    ) -> Result<Vec<T>, ParseError> {
        self.expect(&Token::Newline, "a newline after the block header")?;
        self.expect(&Token::Indent, "an indented block")?;
        let mut items = Vec::new();
        while !self.at_end() && self.peek() != Some(&Token::Dedent) {
            items.push(parse_item(self)?);
        }
        if items.is_empty() {
            return Err(Self::error("expected an indented block"));
        }
        if self.peek() == Some(&Token::Dedent) {
            self.pos += 1;
        }
        Ok(items)
    }

    /// Parses a `menu:` header with `"prompt":` choice blocks.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed menus or choices.
    pub(super) fn parse_menu(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        self.expect(&Token::Colon, "`:`")?;
        let choices = self.parse_indented_block(Self::parse_choice)?;
        Ok(Statement::Menu { choices })
    }

    /// Parses one menu choice: a string prompt, a colon, and a block.
    fn parse_choice(&mut self) -> Result<Choice, ParseError> {
        let prompt = self.expect_str()?;
        self.expect(&Token::Colon, "`:`")?;
        let body = self.parse_indented_block(Self::parse_statement)?;
        Ok(Choice { prompt, body })
    }

    /// Parses an `if`/`elif`/`else` chain into flat branches.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed conditions or blocks.
    pub(super) fn parse_if(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let condition = self.parse_expr()?;
        self.expect(&Token::Colon, "`:`")?;
        let body = self.parse_indented_block(Self::parse_statement)?;
        let mut branches = vec![Branch { condition, body }];
        let mut else_body = None;
        loop {
            match self.peek() {
                Some(Token::Elif) => {
                    self.bump();
                    let condition = self.parse_expr()?;
                    self.expect(&Token::Colon, "`:`")?;
                    let body = self.parse_indented_block(Self::parse_statement)?;
                    branches.push(Branch { condition, body });
                }
                Some(Token::Else) => {
                    self.bump();
                    self.expect(&Token::Colon, "`:`")?;
                    else_body = Some(self.parse_indented_block(Self::parse_statement)?);
                    break;
                }
                _ => break,
            }
        }
        Ok(Statement::If {
            branches,
            else_body,
        })
    }
}
