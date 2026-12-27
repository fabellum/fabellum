// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Expression parsing: precedence climbing over the token stream (spec §5).
//!
//! Precedence, tightest first: unary `-`, `*` `/` `%`, `+` `-`, comparisons,
//! `not`/`!`, `and`/`&&`, `or`/`||`. `not` sits below comparisons and above
//! the logical operators, exactly as in Python: `not a == b` is
//! `not (a == b)` while `not a and b` is `(not a) and b` — imported Ren'Py
//! expressions rely on this (CMP-01).

use crate::ast::{BinOp, Expr, UnaryOp};
use crate::lexer::Token;

use super::{ParseError, Parser};

impl Parser<'_> {
    /// Parses a full expression (lowest-precedence level: `or`).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed expressions.
    pub(super) fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        self.parse_or()
    }

    /// Parses a parenthesized argument list: `(expr, ...)`.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed argument lists.
    pub(super) fn parse_args(&mut self) -> Result<Vec<Expr>, ParseError> {
        self.expect(&Token::LParen, "`(`")?;
        let mut args = Vec::new();
        if self.peek() == Some(&Token::RParen) {
            self.pos += 1;
            return Ok(args);
        }
        loop {
            args.push(self.parse_expr()?);
            match self.peek() {
                Some(Token::Comma) => self.pos += 1,
                Some(Token::RParen) => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(Self::error("expected `,` or `)`")),
            }
        }
        Ok(args)
    }

    fn parse_or(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_and()?;
        while matches!(self.peek(), Some(Token::Or)) {
            self.bump();
            let right = self.parse_and()?;
            left = Expr::Binary {
                op: BinOp::Or,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_not()?;
        while matches!(self.peek(), Some(Token::And)) {
            self.bump();
            let right = self.parse_not()?;
            left = Expr::Binary {
                op: BinOp::And,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    /// Parses `not expr` at its own precedence level between the logical
    /// operators and the comparisons (Python parity, CMP-01). The operand
    /// recurses through this level, so `not not a` stacks; everything
    /// tighter — comparisons included — falls through to `parse_comparison`.
    fn parse_not(&mut self) -> Result<Expr, ParseError> {
        if !matches!(self.peek(), Some(Token::Not)) {
            return self.parse_comparison();
        }
        self.bump();
        let expr = self.parse_not()?;
        Ok(Expr::Unary {
            op: UnaryOp::Not,
            expr: Box::new(expr),
        })
    }

    fn parse_comparison(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_addition()?;
        loop {
            let op = match self.peek() {
                Some(Token::EqEq) => BinOp::Eq,
                Some(Token::NotEq) => BinOp::NotEq,
                Some(Token::Lt) => BinOp::Lt,
                Some(Token::Le) => BinOp::Le,
                Some(Token::Gt) => BinOp::Gt,
                Some(Token::Ge) => BinOp::Ge,
                _ => break,
            };
            self.bump();
            let right = self.parse_addition()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_addition(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_multiplication()?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => BinOp::Add,
                Some(Token::Minus) => BinOp::Sub,
                _ => break,
            };
            self.bump();
            let right = self.parse_multiplication()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_multiplication(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => BinOp::Mul,
                Some(Token::Slash) => BinOp::Div,
                Some(Token::Percent) => BinOp::Mod,
                _ => break,
            };
            self.bump();
            let right = self.parse_unary()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        let op = match self.peek() {
            Some(Token::Minus) => UnaryOp::Neg,
            _ => return self.parse_primary(),
        };
        self.bump();
        let expr = self.parse_unary()?;
        Ok(Expr::Unary {
            op,
            expr: Box::new(expr),
        })
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        let token = self.bump().cloned();
        match token {
            Some(Token::Int(n)) => Ok(Expr::Int(n)),
            Some(Token::Float(n)) => Ok(Expr::Float(n)),
            Some(Token::Str(s)) => Ok(Expr::Str(s)),
            Some(Token::True) => Ok(Expr::Bool(true)),
            Some(Token::False) => Ok(Expr::Bool(false)),
            Some(Token::Null) => Ok(Expr::Null),
            Some(Token::LParen) => {
                let expr = self.parse_expr()?;
                self.expect(&Token::RParen, "`)`")?;
                Ok(expr)
            }
            Some(Token::Ident(name)) => self.finish_name(name),
            // Statement keywords double as variable names: an imported
            // `define save = ...` or DDLC's `music` flag is declared with
            // `let` and read back in conditions (spec §4.3a). Transition
            // keywords (`at`, `with`), operators, and literals stay reserved.
            Some(token) => match token.as_name_word() {
                Some(word) => self.finish_name(word.to_owned()),
                None => Err(Self::error("expected an expression")),
            },
            None => Err(Self::error("expected an expression")),
        }
    }

    /// Builds the variable-or-call expression for a name just consumed:
    /// `name` or `name(args)` (spec §5).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] when a call's argument list is malformed.
    fn finish_name(&mut self, name: String) -> Result<Expr, ParseError> {
        if self.peek() == Some(&Token::LParen) {
            let args = self.parse_args()?;
            Ok(Expr::Call { name, args })
        } else {
            Ok(Expr::Var(name))
        }
    }
}
