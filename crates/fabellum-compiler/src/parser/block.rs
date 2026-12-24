// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Block-structured statements: `label`, `menu`, `transform`, and
//! `if`/`elif`/`else`.

use crate::ast::{Branch, Choice, Statement};
use crate::lexer::Token;

use super::{ParseError, Parser};

/// The transform properties accepted in v0.1 (spec §4.3b).
const TRANSFORM_PROPS: &[&str] = &["xalign", "yalign", "zoom", "rotate", "alpha"];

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

    /// Parses `transform name:` followed by an indented block of
    /// `property value` lines (spec §4.3b).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed transforms or properties.
    pub(super) fn parse_transform(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let name = self.expect_ident()?;
        self.expect(&Token::Colon, "`:`")?;
        let props = self.parse_indented_block(Self::parse_transform_prop)?;
        Ok(Statement::Transform { name, props })
    }

    /// Parses one `property value` line inside a transform block.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on unknown properties or non-numeric values.
    fn parse_transform_prop(&mut self) -> Result<(String, f64), ParseError> {
        let name = self.expect_ident()?;
        if !TRANSFORM_PROPS.contains(&name.as_str()) {
            return Err(Self::error(format!("unknown transform property `{name}`")));
        }
        let negative = self.peek() == Some(&Token::Minus);
        if negative {
            self.bump();
        }
        let value = match self.bump() {
            Some(Token::Int(number)) => int_as_f64(*number),
            Some(Token::Float(value)) => *value,
            _ => return Err(Self::error("expected a numeric value")),
        };
        self.end_statement()?;
        Ok((name, if negative { -value } else { value }))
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

    /// Parses a `while` loop: a condition, a colon, and an indented body.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed conditions or blocks.
    pub(super) fn parse_while(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let condition = self.parse_expr()?;
        self.expect(&Token::Colon, "`:`")?;
        let body = self.parse_indented_block(Self::parse_statement)?;
        Ok(Statement::While { condition, body })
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

/// Converts an integer literal to `f64` for a transform value.
///
/// A direct `i64 as f64` cast can lose precision above 2^53, so the decimal
/// form is parsed instead: it rounds correctly and never fails for `i64`.
fn int_as_f64(number: i64) -> f64 {
    number.to_string().parse().unwrap_or(f64::MAX)
}
