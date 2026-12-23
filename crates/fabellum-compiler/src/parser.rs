// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Recursive-descent parser: token stream → AST.

use crate::ast::{Program, Statement};
use crate::lexer::Token;
use std::fmt;

/// A syntax error found while parsing.
#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    /// Human-readable description of the problem.
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ParseError {}

/// Parses a token stream into a list of top-level statements.
///
/// # Errors
///
/// Returns [`ParseError`] if the tokens do not form a valid program.
pub fn parse(tokens: &[Token]) -> Result<Program, ParseError> {
    let mut parser = Parser { tokens, pos: 0 };
    parser.parse_program()
}

/// A cursor over the token stream.
struct Parser<'t> {
    tokens: &'t [Token],
    pos: usize,
}

impl Parser<'_> {
    fn parse_program(&mut self) -> Result<Program, ParseError> {
        let mut statements = Vec::new();
        while !self.at_end() {
            statements.push(self.parse_statement()?);
        }
        Ok(statements)
    }

    fn at_end(&self) -> bool {
        matches!(self.peek(), None | Some(Token::Eof))
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn bump(&mut self) -> Option<&Token> {
        if self.pos < self.tokens.len() {
            let token = &self.tokens[self.pos];
            self.pos += 1;
            Some(token)
        } else {
            None
        }
    }

    fn error(message: impl Into<String>) -> ParseError {
        ParseError {
            message: message.into(),
        }
    }

    /// Consumes `expected` or fails with a message naming it.
    fn expect(&mut self, expected: &Token, name: &str) -> Result<(), ParseError> {
        if self.peek() == Some(expected) {
            self.pos += 1;
            Ok(())
        } else {
            Err(Self::error(format!("expected {name}")))
        }
    }

    /// Consumes an identifier and returns its name.
    fn expect_ident(&mut self) -> Result<String, ParseError> {
        match self.bump() {
            Some(Token::Ident(name)) => Ok(name.clone()),
            _ => Err(Self::error("expected an identifier")),
        }
    }

    /// Consumes a string literal and returns its value.
    fn expect_str(&mut self) -> Result<String, ParseError> {
        match self.bump() {
            Some(Token::Str(text)) => Ok(text.clone()),
            _ => Err(Self::error("expected a string")),
        }
    }

    /// Consumes the statement terminator: a newline, a block end (`Dedent`),
    /// or end of input. Only the newline is consumed; `Dedent` belongs to the
    /// enclosing block and must stay for it.
    fn end_statement(&mut self) -> Result<(), ParseError> {
        match self.peek() {
            Some(Token::Newline) => {
                self.pos += 1;
                Ok(())
            }
            None | Some(Token::Dedent | Token::Eof) => Ok(()),
            _ => Err(Self::error("expected end of statement")),
        }
    }

    fn parse_statement(&mut self) -> Result<Statement, ParseError> {
        match self.peek() {
            Some(Token::Label) => self.parse_label(),
            Some(Token::Scene) => self.parse_scene(),
            Some(Token::Show) => self.parse_show(),
            Some(Token::Hide) => self.parse_hide(),
            Some(Token::Narrator) => self.parse_narrator(),
            Some(Token::Jump) => self.parse_jump(),
            Some(Token::Call) => self.parse_call(),
            Some(Token::Return) => self.parse_return(),
            Some(Token::Ident(_)) => self.parse_say(),
            _ => Err(Self::error("expected a statement")),
        }
    }

    fn parse_label(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let name = self.expect_ident()?;
        self.expect(&Token::Colon, "`:`")?;
        let body = self.parse_block()?;
        Ok(Statement::Label { name, body })
    }

    /// Parses an indented block: newline, `Indent`, statements, `Dedent`.
    fn parse_block(&mut self) -> Result<Vec<Statement>, ParseError> {
        self.expect(&Token::Newline, "a newline after the block header")?;
        self.expect(&Token::Indent, "an indented block")?;
        let mut body = Vec::new();
        while !self.at_end() && self.peek() != Some(&Token::Dedent) {
            body.push(self.parse_statement()?);
        }
        if body.is_empty() {
            return Err(Self::error("expected an indented block"));
        }
        if self.peek() == Some(&Token::Dedent) {
            self.pos += 1;
        }
        Ok(body)
    }

    fn parse_scene(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let image = self.expect_ident()?;
        let mut at = None;
        let mut with = None;
        while matches!(self.peek(), Some(Token::At | Token::With)) {
            if self.bump() == Some(&Token::At) {
                at = Some(self.expect_ident()?);
            } else {
                with = Some(self.expect_ident()?);
            }
        }
        self.end_statement()?;
        Ok(Statement::Scene { image, at, with })
    }

    fn parse_show(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let character = self.expect_ident()?;
        let expression = if matches!(self.peek(), Some(Token::Ident(_))) {
            Some(self.expect_ident()?)
        } else {
            None
        };
        self.end_statement()?;
        Ok(Statement::Show {
            character,
            expression,
        })
    }

    fn parse_hide(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let character = self.expect_ident()?;
        self.end_statement()?;
        Ok(Statement::Hide { character })
    }

    fn parse_narrator(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let text = self.expect_str()?;
        self.end_statement()?;
        Ok(Statement::Narrator { text })
    }

    fn parse_jump(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let label = self.expect_ident()?;
        self.end_statement()?;
        Ok(Statement::Jump { label })
    }

    fn parse_call(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let label = self.expect_ident()?;
        self.end_statement()?;
        Ok(Statement::Call { label })
    }

    fn parse_return(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        self.end_statement()?;
        Ok(Statement::Return)
    }

    /// Character dialogue: a non-keyword name followed by a string.
    fn parse_say(&mut self) -> Result<Statement, ParseError> {
        let speaker = self.expect_ident()?;
        let text = self.expect_str()?;
        self.end_statement()?;
        Ok(Statement::Say { speaker, text })
    }
}

#[cfg(test)]
mod tests {
    use crate::ast::Statement;
    use crate::lexer::tokenize;

    use super::parse;

    /// Parses `input` or panics with a helpful message.
    fn ast(input: &str) -> Vec<Statement> {
        let tokens = tokenize(input).expect("unexpected lex error");
        parse(&tokens).expect("unexpected parse error")
    }

    /// Parses `input`, expecting failure; returns the error message.
    fn error(input: &str) -> String {
        let tokens = tokenize(input).expect("unexpected lex error");
        parse(&tokens).expect_err("expected a parse error").message
    }

    #[test]
    fn parses_empty_program() {
        assert_eq!(ast(""), Vec::new());
    }

    #[test]
    fn parses_label_with_narrator() {
        assert_eq!(
            ast("label start:\n    narrator \"hi\""),
            vec![Statement::Label {
                name: "start".to_owned(),
                body: vec![Statement::Narrator {
                    text: "hi".to_owned(),
                }],
            }]
        );
    }

    #[test]
    fn parses_character_dialogue() {
        assert_eq!(
            ast("label start:\n    mei \"You're awake.\"\n"),
            vec![Statement::Label {
                name: "start".to_owned(),
                body: vec![Statement::Say {
                    speaker: "mei".to_owned(),
                    text: "You're awake.".to_owned(),
                }],
            }]
        );
    }

    #[test]
    fn parses_scene_with_all_clauses() {
        assert_eq!(
            ast("label start:\n    scene study at dusk with fade\n"),
            vec![Statement::Label {
                name: "start".to_owned(),
                body: vec![Statement::Scene {
                    image: "study".to_owned(),
                    at: Some("dusk".to_owned()),
                    with: Some("fade".to_owned()),
                }],
            }]
        );
    }

    #[test]
    fn parses_scene_without_clauses() {
        assert_eq!(
            ast("label start:\n    scene room\n"),
            vec![Statement::Label {
                name: "start".to_owned(),
                body: vec![Statement::Scene {
                    image: "room".to_owned(),
                    at: None,
                    with: None,
                }],
            }]
        );
    }

    #[test]
    fn parses_scene_with_transition_only() {
        assert_eq!(
            ast("label start:\n    scene room with fade\n"),
            vec![Statement::Label {
                name: "start".to_owned(),
                body: vec![Statement::Scene {
                    image: "room".to_owned(),
                    at: None,
                    with: Some("fade".to_owned()),
                }],
            }]
        );
    }

    #[test]
    fn parses_show_and_hide() {
        assert_eq!(
            ast("label start:\n    show mei happy\n    hide mei\n"),
            vec![Statement::Label {
                name: "start".to_owned(),
                body: vec![
                    Statement::Show {
                        character: "mei".to_owned(),
                        expression: Some("happy".to_owned()),
                    },
                    Statement::Hide {
                        character: "mei".to_owned(),
                    },
                ],
            }]
        );
    }

    #[test]
    fn parses_show_without_expression() {
        assert_eq!(
            ast("label start:\n    show mei\n"),
            vec![Statement::Label {
                name: "start".to_owned(),
                body: vec![Statement::Show {
                    character: "mei".to_owned(),
                    expression: None,
                }],
            }]
        );
    }

    #[test]
    fn parses_jump_call_and_return() {
        assert_eq!(
            ast("label start:\n    call intro\n    jump ask\n    return\n"),
            vec![Statement::Label {
                name: "start".to_owned(),
                body: vec![
                    Statement::Call {
                        label: "intro".to_owned(),
                    },
                    Statement::Jump {
                        label: "ask".to_owned(),
                    },
                    Statement::Return,
                ],
            }]
        );
    }

    #[test]
    fn parses_multiple_labels_in_order() {
        let program = ast("label a:\n    return\nlabel b:\n    return\n");
        assert_eq!(program.len(), 2);
        assert_eq!(
            program[0],
            Statement::Label {
                name: "a".to_owned(),
                body: vec![Statement::Return],
            }
        );
        assert_eq!(
            program[1],
            Statement::Label {
                name: "b".to_owned(),
                body: vec![Statement::Return],
            }
        );
    }

    #[test]
    fn rejects_missing_colon() {
        assert_eq!(error("label start"), "expected `:`");
    }

    #[test]
    fn rejects_empty_block() {
        assert_eq!(error("label start:\n"), "expected an indented block");
    }

    #[test]
    fn rejects_unknown_statement() {
        assert_eq!(error("42"), "expected a statement");
    }
}
