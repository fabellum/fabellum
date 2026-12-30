// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Recursive-descent parser: token stream → AST.

mod block;
mod control;
mod expr;
mod media;

use crate::ast::{AssignOp, Expr, Program, Statement, Type};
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
    parse_recording(tokens, None)
}

pub(crate) fn parse_recording(
    tokens: &[Token],
    starts: Option<&mut Vec<usize>>,
) -> Result<Program, ParseError> {
    let mut parser = Parser {
        starts,
        tokens,
        pos: 0,
        depth: 0,
    };
    parser.parse_program()
}

/// A cursor over the token stream.
struct Parser<'t> {
    tokens: &'t [Token],
    starts: Option<&'t mut Vec<usize>>,
    pos: usize,
    depth: usize,
}

impl Parser<'_> {
    // Bound recursive descent before allocating another stack frame. Blocks,
    // grouping, argument expressions and unary operators share one budget.
    fn nested<T>(
        &mut self,
        parse: impl FnOnce(&mut Self) -> Result<T, ParseError>,
    ) -> Result<T, ParseError> {
        if self.depth >= 32 {
            return Err(self.nesting_error());
        }
        self.depth += 1;
        let result = parse(self);
        self.depth -= 1;
        result
    }

    fn nesting_error(&self) -> ParseError {
        Self::error(format!(
            "nesting limit exceeded near token {}",
            self.pos + 1
        ))
    }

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

    /// Consumes a name in a position where keywords are legal too: image and
    /// character names may collide with statement keywords (Ren'Py parity,
    /// spec §4.3a) — `scene menu`, `show pause happy`. Transition keywords
    /// (`at`, `with`) and operators are never names.
    fn expect_name(&mut self) -> Result<String, ParseError> {
        match self.bump() {
            Some(Token::Ident(name)) => Ok(name.clone()),
            Some(token) => match token.as_name_word() {
                Some(word) => Ok(word.to_owned()),
                None => Err(Self::error("expected a name")),
            },
            None => Err(Self::error("expected a name")),
        }
    }

    /// Consumes a string literal and returns its value.
    fn expect_str(&mut self) -> Result<String, ParseError> {
        match self.bump() {
            Some(Token::Str(text)) => Ok(text.clone()),
            _ => Err(Self::error("expected a string")),
        }
    }

    /// Consumes an integer literal and returns its value.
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
        if let Some(starts) = self.starts.as_deref_mut() {
            starts.push(self.pos);
        }
        match self.peek() {
            Some(Token::Label) => self.parse_label(),
            Some(Token::Scene) => self.parse_scene(),
            Some(Token::Show) => self.parse_show(),
            Some(Token::Hide) => self.parse_hide(),
            Some(Token::Image) => self.parse_image(),
            Some(Token::Transform) => self.parse_transform(),
            Some(Token::Style) => self.parse_style(),
            Some(Token::Table) => self.parse_table(),
            Some(Token::Screen) => self.parse_screen(),
            Some(Token::Language) => self.parse_language(),
            Some(Token::Narrator) => self.parse_narrator(),
            Some(Token::Music) => self.parse_music(),
            Some(Token::Ambient) => self.parse_ambient(),
            Some(Token::Sound) => self.parse_sound(),
            Some(Token::Voice) => self.parse_voice(),
            Some(Token::Save) => self.parse_save(),
            Some(Token::Load) => self.parse_load(),
            Some(Token::Preload) => self.parse_preload(),
            Some(Token::Jump) => self.parse_jump(),
            Some(Token::Call) => self.parse_call(),
            Some(Token::Return) => self.parse_return(),
            Some(Token::Pause) => self.parse_pause(),
            Some(Token::Overlay) => self.parse_overlay(),
            Some(Token::Gallery) => self.parse_gallery(),
            Some(Token::MainMenu) => self.parse_main_menu(),
            Some(Token::Window) => self.parse_window(),
            Some(Token::While) => self.parse_while(),
            Some(Token::Break) => self.parse_break(),
            Some(Token::Continue) => self.parse_continue(),
            Some(Token::Pass) => self.parse_pass(),
            Some(Token::Menu) => self.parse_menu(),
            Some(Token::If) => self.parse_if(),
            Some(Token::Let) => self.parse_let(),
            Some(Token::Dollar) => self.parse_dollar(),
            Some(Token::Ident(_)) => self.parse_ident_statement(),
            _ => Err(Self::error("expected a statement")),
        }
    }

    fn parse_pause(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let seconds = match self.peek() {
            Some(Token::Float(value)) => Some(*value),
            Some(Token::Int(value)) => Some(block::int_as_f64(*value)),
            _ => None,
        };
        if let Some(duration) = seconds {
            std::time::Duration::try_from_secs_f64(duration)
                .map_err(|_| Self::error("pause duration is out of range"))?;
            self.pos += 1;
        }
        self.end_statement()?;
        Ok(Statement::Pause { seconds })
    }

    /// Parses the bare `overlay` statement (spec §4.12): it takes no
    /// arguments, so anything but a statement end is an error.
    fn parse_overlay(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        self.end_statement()?;
        Ok(Statement::Overlay)
    }

    /// Parses the bare `gallery` statement (spec §4.12b): it takes no
    /// arguments, so anything but a statement end is an error.
    fn parse_gallery(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        self.end_statement()?;
        Ok(Statement::Gallery)
    }

    /// Parses `main_menu on` and `main_menu off` — the switch between
    /// main-menu mode and in-game mode.
    fn parse_main_menu(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let on = match self.bump() {
            Some(Token::Ident(word)) if word == "on" => true,
            Some(Token::Ident(word)) if word == "off" => false,
            _ => {
                return Err(Self::error("expected `on` or `off` after `main_menu`"));
            }
        };
        self.end_statement()?;
        Ok(Statement::MainMenu { on })
    }

    /// Parses `window show` and `window hide` — the dialogue textbox
    /// visibility switch. A trailing transition argument (e.g. `window hide
    /// dissolve`, `window hide None`) is accepted and ignored: Fabellum has
    /// no textbox transition yet, so the statement is a plain visibility
    /// toggle either way.
    fn parse_window(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let show = match self.bump() {
            Some(Token::Show) => true,
            Some(Token::Hide) => false,
            _ => {
                return Err(Self::error("expected `show` or `hide` after `window`"));
            }
        };
        // Skip an optional trailing transition argument (`None`, `dissolve`,
        // …) up to the end of the statement.
        while !self.at_end() && !matches!(self.peek(), Some(Token::Newline)) {
            self.bump();
        }
        self.end_statement()?;
        Ok(Statement::Window { show })
    }

    fn parse_let(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let name = self.expect_name()?;
        let ty = if self.peek() == Some(&Token::Colon) {
            self.pos += 1;
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect(&Token::Assign, "`=`")?;
        let value = self.parse_expr()?;
        self.end_statement()?;
        Ok(Statement::Let { name, ty, value })
    }

    fn parse_type(&mut self) -> Result<Type, ParseError> {
        if matches!(self.peek(), Some(Token::Null)) {
            self.bump();
            return Ok(Type::Null);
        }
        match self.expect_ident()?.as_str() {
            "int" => Ok(Type::Int),
            "float" => Ok(Type::Float),
            "bool" => Ok(Type::Bool),
            "string" => Ok(Type::Str),
            other => Err(Self::error(format!("unknown type `{other}`"))),
        }
    }

    /// `$ expr` — Ren'Py-compatible sugar for expression statements.
    fn parse_dollar(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        if matches!(self.peek(), Some(Token::Ident(_))) {
            return self.parse_ident_statement();
        }
        let expr = self.parse_expr()?;
        self.end_statement()?;
        Ok(Statement::Expr { expr })
    }

    /// A statement starting with an identifier: dialogue, assignment, or a call.
    fn parse_ident_statement(&mut self) -> Result<Statement, ParseError> {
        let name = self.expect_ident()?;
        let op = self.peek().and_then(assign_op);
        match (self.peek(), op) {
            (Some(Token::Str(_)), None) => {
                let text = self.expect_str()?;
                self.end_statement()?;
                Ok(Statement::Say {
                    speaker: name,
                    text,
                })
            }
            (Some(_), Some(op)) => {
                self.bump();
                let value = self.parse_expr()?;
                self.end_statement()?;
                Ok(Statement::Assign { name, op, value })
            }
            (Some(Token::LParen), None) => {
                let args = self.parse_args()?;
                self.end_statement()?;
                Ok(Statement::Expr {
                    expr: Expr::Call { name, args },
                })
            }
            _ => Err(Self::error("expected a string after the speaker name")),
        }
    }
}

/// Maps an assignment-operator token to its [`AssignOp`], or `None`.
fn assign_op(token: &Token) -> Option<AssignOp> {
    Some(match token {
        Token::Assign => AssignOp::Set,
        Token::PlusEq => AssignOp::Add,
        Token::MinusEq => AssignOp::Sub,
        Token::StarEq => AssignOp::Mul,
        Token::SlashEq => AssignOp::Div,
        Token::PercentEq => AssignOp::Mod,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use crate::ast::{
        AssignOp, BinOp, Branch, Choice, CompositeDef, CompositeLayer, CompositeLayerImage, Expr,
        FileRef, ImageValue, Param, Statement, StyleValue, Type, UnaryOp,
    };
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
    fn signed_zorder_accepts_the_full_i32_range() {
        for value in [i32::MIN, -1, 0, i32::MAX] {
            let program = ast(&format!("show mei zorder {value}"));
            assert!(
                matches!(program.as_slice(), [Statement::Show { zorder: Some(z), .. }] if *z == value)
            );
        }
        for value in ["-2147483649", "2147483648"] {
            assert!(error(&format!("show mei zorder {value}")).contains("range"));
        }
    }

    #[test]
    fn parses_empty_program() {
        assert_eq!(ast(""), Vec::new());
    }

    #[test]
    fn parses_keyword_named_labels_and_transfers() {
        // Ren'Py labels may collide with statement keywords — real games have
        // `label main_menu:`. Jump/call targets accept the same names, and
        // transition keywords (`at`) are still not names (spec §4.3a).
        assert_eq!(
            ast("label main_menu:\n    jump main_menu\n    call pause"),
            vec![Statement::Label {
                params: vec![],
                name: "main_menu".to_owned(),
                body: vec![
                    Statement::Jump {
                        label: "main_menu".to_owned(),
                    },
                    Statement::Call {
                        args: vec![],
                        label: "pause".to_owned(),
                    },
                ],
            }]
        );
        assert!(error("label start:\n    jump at").contains("expected a name"));
    }

    #[test]
    fn parses_label_parameters_with_and_without_defaults() {
        // Ren'Py parameterized labels (spec §4.1): `label endgame(4.0)`-style
        // declarations carry `name = default` pairs; a parameter may omit
        // its default and then must be passed by every call.
        assert_eq!(
            ast("label greet(name = \"mei\", times = 1, flag):\n    pass"),
            vec![Statement::Label {
                name: "greet".to_owned(),
                params: vec![
                    Param {
                        name: "name".to_owned(),
                        default: Some(Expr::Str("mei".to_owned())),
                    },
                    Param {
                        name: "times".to_owned(),
                        default: Some(Expr::Int(1)),
                    },
                    Param {
                        name: "flag".to_owned(),
                        default: None,
                    },
                ],
                body: vec![Statement::Pass],
            }]
        );
    }

    #[test]
    fn parses_call_arguments_as_expressions() {
        // Arguments bind positionally; any expression is allowed, including
        // variable reads (`call updateconsolehistory(history)` in DDLC).
        assert_eq!(
            ast("label start:\n    call greet(\"you\", 2, x > 1)"),
            vec![Statement::Label {
                name: "start".to_owned(),
                params: vec![],
                body: vec![Statement::Call {
                    label: "greet".to_owned(),
                    args: vec![
                        Expr::Str("you".to_owned()),
                        Expr::Int(2),
                        Expr::Binary {
                            op: BinOp::Gt,
                            left: Box::new(Expr::Var("x".to_owned())),
                            right: Box::new(Expr::Int(1)),
                        },
                    ],
                }],
            }]
        );
    }

    #[test]
    fn rejects_malformed_parameter_list() {
        assert!(error("label start(x =):\n    pass").contains("expected an expression"));
        assert!(error("label start(x 1):\n    pass").contains("expected `,` or `)`"));
    }

    #[test]
    fn rejects_keyword_call_arguments() {
        // `call drawconsole(drawtext = x)` is Ren'Py keyword syntax; fbl
        // binds arguments positionally, so the importer must not emit it.
        assert!(
            error("label start:\n    call greet(drawtext = x)").contains("expected `,` or `)`")
        );
    }

    #[test]
    fn parses_keyword_named_let() {
        // An imported `define save = ...` becomes a variable whose name
        // collides with a statement keyword.
        assert_eq!(
            ast("let save = 1"),
            vec![Statement::Let {
                name: "save".to_owned(),
                ty: None,
                value: Expr::Int(1),
            }]
        );
    }

    #[test]
    fn parses_keyword_named_variable_in_expression() {
        // DDLC's poems.rpy reads the `music` flag (`if music:`) — an
        // imported variable whose name collides with a statement keyword
        // must work in expression positions too, like every other name
        // position already does (spec §4.3a).
        assert_eq!(
            ast("label start:\n    let music = false\n    if music:\n        pass\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![
                    Statement::Let {
                        name: "music".to_owned(),
                        ty: None,
                        value: Expr::Bool(false),
                    },
                    Statement::If {
                        branches: vec![Branch {
                            condition: Expr::Var("music".to_owned()),
                            body: vec![Statement::Pass],
                        }],
                        else_body: None,
                    },
                ],
            }]
        );
        // The name also composes in larger expressions.
        assert_eq!(
            ast("let total = music + 1"),
            vec![Statement::Let {
                name: "total".to_owned(),
                ty: None,
                value: Expr::Binary {
                    op: BinOp::Add,
                    left: Box::new(Expr::Var("music".to_owned())),
                    right: Box::new(Expr::Int(1)),
                },
            }]
        );
    }

    #[test]
    fn parses_pause_statement() {
        assert_eq!(
            ast("label start:\n    pause"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Pause { seconds: None }],
            }]
        );
    }

    #[test]
    fn parses_timed_pause_statement() {
        // `pause 2.5` waits at most 2.5 seconds before continuing on its own
        // (spec §4.4b); a whole number is accepted too.
        assert_eq!(
            ast("label start:\n    pause 2.5"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Pause { seconds: Some(2.5) }],
            }]
        );
        assert_eq!(
            ast("label start:\n    pause 3"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Pause { seconds: Some(3.0) }],
            }]
        );
    }

    #[test]
    fn parses_overlay_statement() {
        // `overlay` opens the save/load overlay and waits until the player
        // closes it (spec §4.12).
        assert_eq!(
            ast("label start:\n    overlay"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Overlay],
            }]
        );
    }

    #[test]
    fn rejects_arguments_after_overlay() {
        assert!(error("label start:\n    overlay load").contains("expected end of statement"));
    }

    #[test]
    fn parses_gallery_statement() {
        // `gallery` opens the CG gallery and waits until the player is done
        // with it (spec §4.12b).
        assert_eq!(
            ast("label start:\n    gallery"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Gallery],
            }]
        );
    }

    #[test]
    fn rejects_arguments_after_gallery() {
        assert!(error("label start:\n    gallery all").contains("expected end of statement"));
    }

    #[test]
    fn parses_main_menu_on_and_off() {
        // `main_menu on` marks the label as the main menu: Esc asks before
        // quitting instead of opening the in-game overlay; `main_menu off`
        // returns to in-game mode.
        assert_eq!(
            ast("label start:\n    main_menu on"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::MainMenu { on: true }],
            }]
        );
        assert_eq!(
            ast("label story:\n    main_menu off"),
            vec![Statement::Label {
                params: vec![],
                name: "story".to_owned(),
                body: vec![Statement::MainMenu { on: false }],
            }]
        );
    }

    #[test]
    fn rejects_bad_main_menu_argument() {
        for input in [
            "label start:\n    main_menu maybe",
            "label start:\n    main_menu",
            "label start:\n    main_menu 1",
        ] {
            assert!(
                error(input).contains("expected `on` or `off` after `main_menu`"),
                "{input}"
            );
        }
    }

    #[test]
    fn parses_window_show_and_hide() {
        // `window show` restores the dialogue textbox; `window hide` removes
        // it. A trailing transition argument is accepted and ignored.
        assert_eq!(
            ast("label start:\n    window show"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Window { show: true }],
            }]
        );
        assert_eq!(
            ast("label start:\n    window hide"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Window { show: false }],
            }]
        );
        assert_eq!(
            ast("label start:\n    window hide None"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Window { show: false }],
            }]
        );
        assert_eq!(
            ast("label start:\n    window hide dissolve"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Window { show: false }],
            }]
        );
    }

    #[test]
    fn rejects_bad_window_argument() {
        for input in [
            "label start:\n    window maybe",
            "label start:\n    window",
            "label start:\n    window 1",
        ] {
            assert!(
                error(input).contains("expected `show` or `hide` after `window`"),
                "{input}"
            );
        }
    }

    #[test]
    fn parses_scene_with_keyword_image_name() {
        // Ren'Py parity: image and character names may collide with
        // statement keywords (spec §4.3a) — `scene menu`.
        assert_eq!(
            ast("label start:\n    scene menu"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Scene {
                    image: "menu".to_owned(),
                    at: None,
                    with: None,
                }],
            }]
        );
    }

    #[test]
    fn parses_show_with_keyword_character_name() {
        assert_eq!(
            ast("label start:\n    show menu at left"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Show {
                    zorder: None,
                    tag: None,
                    character: "menu".to_owned(),
                    expression: None,
                    transform: Some("left".to_owned()),
                    with: None,
                }],
            }]
        );
    }

    #[test]
    fn parses_show_with_keyword_expression() {
        assert_eq!(
            ast("label start:\n    show mei menu"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Show {
                    zorder: None,
                    tag: None,
                    character: "mei".to_owned(),
                    expression: Some("menu".to_owned()),
                    transform: None,
                    with: None,
                }],
            }]
        );
    }

    #[test]
    fn parses_hide_with_keyword_character_name() {
        assert_eq!(
            ast("label start:\n    hide pause"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Hide {
                    character: "pause".to_owned(),
                    with: None,
                }],
            }]
        );
    }

    #[test]
    fn parses_image_definition_with_keyword_name_words() {
        assert_eq!(
            ast("image pause menu = \"cg.png\""),
            vec![Statement::Image {
                name: "pause menu".to_owned(),
                value: ImageValue::Path("cg.png".to_owned()),
            }]
        );
    }

    #[test]
    fn parses_preload_scene_with_keyword_name() {
        assert_eq!(
            ast("label start:\n    preload scene menu"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::PreloadScene {
                    name: "menu".to_owned(),
                    variant: None,
                }],
            }]
        );
    }

    #[test]
    fn rejects_transition_keywords_as_names() {
        // `at` and `with` are syntax where a name could sit — they never
        // become names (spec §4.3a).
        assert!(error("label start:\n    scene at").contains("expected a name"));
        assert!(error("label start:\n    scene with").contains("expected a name"));
    }

    #[test]
    fn parses_label_with_narrator() {
        assert_eq!(
            ast("label start:\n    narrator \"hi\""),
            vec![Statement::Label {
                params: vec![],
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
                params: vec![],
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
                params: vec![],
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
    fn parses_scene_with_multi_word_image_name() {
        // Ren'Py joins the words of a scene name into one image key
        // (`scene bg school classroom` names the image `bg school
        // classroom`); multi-word names must survive parsing so they match
        // the multi-word `image` definitions that name the same asset.
        assert_eq!(
            ast("label start:\n    scene kitchen night\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Scene {
                    image: "kitchen night".to_owned(),
                    at: None,
                    with: None,
                }],
            }]
        );
        assert_eq!(
            ast("label start:\n    scene kitchen night at dusk with fade\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Scene {
                    image: "kitchen night".to_owned(),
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
                params: vec![],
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
                params: vec![],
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
    fn parses_scene_with_parameterized_transition() {
        assert_eq!(
            ast("label start:\n    scene bg at dusk with Dissolve(0.1)\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Scene {
                    image: "bg".to_owned(),
                    at: Some("dusk".to_owned()),
                    with: Some("Dissolve(0.1)".to_owned()),
                }],
            }]
        );
    }

    #[test]
    fn parses_show_with_transition() {
        assert_eq!(
            ast("label start:\n    show kenji happy with charachange\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Show {
                    zorder: None,
                    tag: None,
                    character: "kenji".to_owned(),
                    expression: Some("happy".to_owned()),
                    transform: None,
                    with: Some("charachange".to_owned()),
                }],
            }]
        );
    }

    #[test]
    fn parses_show_with_transform_and_transition() {
        assert_eq!(
            ast("label start:\n    show kenji at center with fade\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Show {
                    zorder: None,
                    tag: None,
                    character: "kenji".to_owned(),
                    expression: None,
                    transform: Some("center".to_owned()),
                    with: Some("fade".to_owned()),
                }],
            }]
        );
    }

    #[test]
    fn parses_parameterized_placements_as_opaque_names() {
        // Ren'Py games place sprites with parameterized transforms
        // (`scene sky at Fullpan(15.0)`, `show ev at n(20.0, dir="up")`);
        // like parameterized transitions, the call is kept as one opaque
        // string. The float spelling is the lexer's `f64` rendering, not
        // the source's (`15.0` becomes `15`).
        assert_eq!(
            ast("label start:\n    scene sky at Fullpan(15.0) with locationchange\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Scene {
                    image: "sky".to_owned(),
                    at: Some("Fullpan(15)".to_owned()),
                    with: Some("locationchange".to_owned()),
                }],
            }]
        );
        assert_eq!(
            ast("label start:\n    show ev at n(20.0, dir=\"up\")\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Show {
                    zorder: None,
                    tag: None,
                    character: "ev".to_owned(),
                    expression: None,
                    transform: Some("n(20, dir=\"up\")".to_owned()),
                    with: None,
                }],
            }]
        );
    }

    #[test]
    fn parses_hide_with_transition() {
        assert_eq!(
            ast("label start:\n    hide kenji with charaexit\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Hide {
                    character: "kenji".to_owned(),
                    with: Some("charaexit".to_owned()),
                }],
            }]
        );
    }

    #[test]
    fn parses_keyword_and_signed_transition_arguments() {
        // Ren'Py transitions take keyword and signed arguments
        // (`Fade(0.5, color="#fff")`, `Move(-1, 2)`); the argument list is
        // kept as one opaque string (spec §6). The float spelling is the
        // lexer's `f64` rendering, not the source's (`3.0` becomes `3`).
        assert_eq!(
            ast("label start:\n    scene bg at dusk with Fade(0.5, 0.2, 3.0, color=\"#fff\")\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Scene {
                    image: "bg".to_owned(),
                    at: Some("dusk".to_owned()),
                    with: Some("Fade(0.5, 0.2, 3, color=\"#fff\")".to_owned()),
                }],
            }]
        );
        assert_eq!(
            ast("label start:\n    scene bg with Move(-1, 2)\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Scene {
                    image: "bg".to_owned(),
                    at: None,
                    with: Some("Move(-1, 2)".to_owned()),
                }],
            }]
        );
    }

    #[test]
    fn parses_preload_scene_with_variant() {
        assert_eq!(
            ast("label start:\n    preload scene study at dusk\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::PreloadScene {
                    name: "study".to_owned(),
                    variant: Some("dusk".to_owned()),
                }],
            }]
        );
    }

    #[test]
    fn parses_preload_scene_without_variant() {
        assert_eq!(
            ast("label start:\n    preload scene room\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::PreloadScene {
                    name: "room".to_owned(),
                    variant: None,
                }],
            }]
        );
    }

    #[test]
    fn parses_preload_character_with_expression() {
        assert_eq!(
            ast("label start:\n    preload character mei happy\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::PreloadCharacter {
                    name: "mei".to_owned(),
                    expression: Some("happy".to_owned()),
                }],
            }]
        );
    }

    #[test]
    fn parses_preload_character_without_expression() {
        assert_eq!(
            ast("label start:\n    preload character mei\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::PreloadCharacter {
                    name: "mei".to_owned(),
                    expression: None,
                }],
            }]
        );
    }

    #[test]
    fn rejects_preload_without_a_kind() {
        assert_eq!(
            error("label start:\n    preload\n"),
            "expected `scene` or `character` after `preload`"
        );
    }

    #[test]
    fn rejects_preload_scene_without_a_name() {
        assert_eq!(
            error("label start:\n    preload scene at dusk\n"),
            "expected a name"
        );
    }

    #[test]
    fn parses_show_and_hide() {
        assert_eq!(
            ast("label start:\n    show mei happy\n    hide mei\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![
                    Statement::Show {
                        zorder: None,
                        tag: None,
                        character: "mei".to_owned(),
                        expression: Some("happy".to_owned()),
                        transform: None,
                        with: None,
                    },
                    Statement::Hide {
                        character: "mei".to_owned(),
                        with: None,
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
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Show {
                    zorder: None,
                    tag: None,
                    character: "mei".to_owned(),
                    expression: None,
                    transform: None,
                    with: None,
                }],
            }]
        );
    }

    #[test]
    fn parses_show_with_transform() {
        assert_eq!(
            ast("label start:\n    show mei happy at center\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Show {
                    zorder: None,
                    tag: None,
                    character: "mei".to_owned(),
                    expression: Some("happy".to_owned()),
                    transform: Some("center".to_owned()),
                    with: None,
                }],
            }]
        );
    }

    #[test]
    fn parses_show_with_transform_only() {
        assert_eq!(
            ast("label start:\n    show mei at center\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Show {
                    zorder: None,
                    tag: None,
                    character: "mei".to_owned(),
                    expression: None,
                    transform: Some("center".to_owned()),
                    with: None,
                }],
            }]
        );
    }

    #[test]
    fn parses_transform_block() {
        assert_eq!(
            ast("transform center:\n    xalign 0.5\n    yalign 1.0\n"),
            vec![Statement::Transform {
                name: "center".to_owned(),
                props: vec![("xalign".to_owned(), 0.5), ("yalign".to_owned(), 1.0)],
            }]
        );
    }

    #[test]
    fn parses_transform_with_negative_value() {
        assert_eq!(
            ast("transform flip:\n    rotate -90\n"),
            vec![Statement::Transform {
                name: "flip".to_owned(),
                props: vec![("rotate".to_owned(), -90.0)],
            }]
        );
    }

    #[test]
    fn transform_rejects_unknown_property() {
        assert_eq!(
            error("transform center:\n    bounce 2\n"),
            "unknown transform property `bounce`"
        );
    }

    #[test]
    fn transform_rejects_non_numeric_value() {
        assert_eq!(
            error("transform center:\n    zoom high\n"),
            "expected a numeric value"
        );
    }

    #[test]
    fn parses_position_transform_props() {
        assert_eq!(
            ast(
                "transform twoleft:\n    xpos 0.3\n    xanchor 0.5\n    ypos 1.0\n    yanchor 1.0\n"
            ),
            vec![Statement::Transform {
                name: "twoleft".to_owned(),
                props: vec![
                    ("xpos".to_owned(), 0.3),
                    ("xanchor".to_owned(), 0.5),
                    ("ypos".to_owned(), 1.0),
                    ("yanchor".to_owned(), 1.0),
                ],
            }]
        );
    }

    #[test]
    fn transform_rejects_duplicate_property() {
        assert_eq!(
            error("transform center:\n    xpos 0.3\n    xpos 0.7\n"),
            "duplicate transform property `xpos`"
        );
    }

    #[test]
    fn parses_style_block() {
        assert_eq!(
            ast("style dark:\n    size 28\n    color \"#ffffff\"\n"),
            vec![Statement::Style {
                name: "dark".to_owned(),
                props: vec![
                    ("size".to_owned(), StyleValue::Number(28.0)),
                    ("color".to_owned(), StyleValue::Color([1.0, 1.0, 1.0])),
                ],
            }]
        );
    }

    #[test]
    fn parses_style_inside_a_label() {
        assert_eq!(
            ast("label start:\n    style dark:\n        size 28\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Style {
                    name: "dark".to_owned(),
                    props: vec![("size".to_owned(), StyleValue::Number(28.0))],
                }],
            }]
        );
    }

    #[test]
    fn style_rejects_unknown_property() {
        assert_eq!(
            error("style dark:\n    bounce 2\n"),
            "unknown style property `bounce`"
        );
    }

    #[test]
    fn style_rejects_invalid_color() {
        assert_eq!(
            error("style dark:\n    color \"white\"\n"),
            "invalid color `color`"
        );
    }

    #[test]
    fn style_rejects_duplicate_property() {
        assert_eq!(
            error("style dark:\n    size 20\n    size 28\n"),
            "duplicate style property `size`"
        );
    }

    #[test]
    fn style_requires_a_colon() {
        assert_eq!(error("style dark\n"), "expected `:`");
    }

    #[test]
    fn parses_table_block() {
        assert_eq!(
            ast("table ru:\n    \"Hi.\" = \"Привет.\"\n    \"Bye.\" = \"Пока.\"\n"),
            vec![Statement::Table {
                name: "ru".to_owned(),
                pairs: vec![
                    ("Hi.".to_owned(), "Привет.".to_owned()),
                    ("Bye.".to_owned(), "Пока.".to_owned()),
                ],
            }]
        );
    }

    #[test]
    fn parses_language_statement() {
        assert_eq!(
            ast("label start:\n    language \"ru\"\n    narrator \"Hi.\"\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![
                    Statement::Language {
                        lang: "ru".to_owned(),
                    },
                    Statement::Narrator {
                        text: "Hi.".to_owned(),
                    },
                ],
            }]
        );
    }

    #[test]
    fn table_rejects_duplicate_entry() {
        assert_eq!(
            error("table ru:\n    \"Hi.\" = \"A\"\n    \"Hi.\" = \"B\"\n"),
            "duplicate table entry `Hi.`"
        );
    }

    #[test]
    fn table_requires_string_pairs() {
        assert_eq!(error("table ru:\n    \"Hi.\" = 42\n"), "expected a string");
    }

    #[test]
    fn language_requires_a_string() {
        assert_eq!(
            error("label start:\n    language ru\n"),
            "expected a string"
        );
    }

    #[test]
    fn parses_image_definition() {
        assert_eq!(
            ast("image eileen happy = \"art/happy.png\"\n"),
            vec![Statement::Image {
                name: "eileen happy".to_owned(),
                value: ImageValue::Path("art/happy.png".to_owned()),
            }]
        );
    }

    #[test]
    fn parses_single_word_image_definition() {
        assert_eq!(
            ast("image street = \"art/street.png\"\n"),
            vec![Statement::Image {
                name: "street".to_owned(),
                value: ImageValue::Path("art/street.png".to_owned()),
            }]
        );
    }

    #[test]
    fn image_definition_requires_a_string_path_or_composite() {
        assert_eq!(
            error("image street = 5\n"),
            "expected a string path or Composite"
        );
    }

    #[test]
    fn parses_composite_image_definition() {
        assert_eq!(
            ast(
                "image badge idle = Composite((180, 380), (0, 0), \"red.png\", (60, 140), \"badge.png\")"
            ),
            vec![Statement::Image {
                name: "badge idle".to_owned(),
                value: ImageValue::Composite(CompositeDef {
                    width: 180,
                    height: 380,
                    layers: vec![
                        CompositeLayer {
                            x: 0,
                            y: 0,
                            image: CompositeLayerImage::Path("red.png".to_owned()),
                        },
                        CompositeLayer {
                            x: 60,
                            y: 140,
                            image: CompositeLayerImage::Path("badge.png".to_owned()),
                        },
                    ],
                }),
            }]
        );
    }

    #[test]
    fn parses_composite_layers_with_alpha_scale_and_nesting() {
        assert_eq!(
            ast(
                "image art = Composite((200, 200), Transform(\"a.png\", alpha=0.5), (10, 20), Scale(\"b.png\", 30, 40), Composite((20, 20), \"c.png\"))"
            ),
            vec![Statement::Image {
                name: "art".to_owned(),
                value: ImageValue::Composite(CompositeDef {
                    width: 200,
                    height: 200,
                    layers: vec![
                        CompositeLayer {
                            x: 0,
                            y: 0,
                            image: CompositeLayerImage::Faded {
                                path: "a.png".to_owned(),
                                alpha: 0.5,
                            },
                        },
                        CompositeLayer {
                            x: 10,
                            y: 20,
                            image: CompositeLayerImage::Scaled {
                                path: "b.png".to_owned(),
                                width: 30,
                                height: 40,
                            },
                        },
                        CompositeLayer {
                            x: 0,
                            y: 0,
                            image: CompositeLayerImage::Nested(Box::new(CompositeDef {
                                width: 20,
                                height: 20,
                                layers: vec![CompositeLayer {
                                    x: 0,
                                    y: 0,
                                    image: CompositeLayerImage::Path("c.png".to_owned()),
                                }],
                            })),
                        },
                    ],
                }),
            }]
        );
    }

    #[test]
    fn composite_positions_default_to_the_origin() {
        assert_eq!(
            ast("image x = Composite((10, 10), \"a.png\", (3, -4), \"b.png\")"),
            vec![Statement::Image {
                name: "x".to_owned(),
                value: ImageValue::Composite(CompositeDef {
                    width: 10,
                    height: 10,
                    layers: vec![
                        CompositeLayer {
                            x: 0,
                            y: 0,
                            image: CompositeLayerImage::Path("a.png".to_owned()),
                        },
                        CompositeLayer {
                            x: 3,
                            y: -4,
                            image: CompositeLayerImage::Path("b.png".to_owned()),
                        },
                    ],
                }),
            }]
        );
    }

    #[test]
    fn invalid_composites_are_rejected() {
        for input in [
            "image x = Composite((0, 10), \"a.png\")",
            "image x = Composite((10, -1), \"a.png\")",
            "image x = Composite((10, 10), (0,))",
            "image x = Composite((10, 10), (0, 0))",
            "image x = Composite((10, 10), 5)",
            "image x = Composite((10, 10))",
            "image x = Composite((10, 10), Transform(\"a.png\", zoom=2.0))",
            "image x = Composite((10, 10), Transform(\"a.png\"))",
            "image x = Composite((10, 10), Scale(\"a.png\", 0, 10))",
            "image x = Composite((10, 10), Transform(\"a.png\", alpha))",
        ] {
            assert!(!error(input).is_empty(), "{input}");
        }
    }

    #[test]
    fn image_definition_requires_a_name() {
        assert_eq!(error("image = \"art/street.png\"\n"), "expected a name");
    }

    #[test]
    fn image_definition_requires_assignment() {
        assert_eq!(
            error("image street \"art/street.png\"\n"),
            "expected `=` after the image name"
        );
    }

    #[test]
    fn parses_music_and_sound_statements() {
        let stmts =
            ast("label start:\n    music \"theme.ogg\"\n    sound \"click.ogg\"\n    music stop\n");
        assert_eq!(
            stmts,
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![
                    Statement::Music {
                        track: Some(FileRef::Literal("theme.ogg".to_owned())),
                        fadein: None,
                        fadeout: None,
                    },
                    Statement::Sound {
                        path: FileRef::Literal("click.ogg".to_owned()),
                    },
                    Statement::Music {
                        track: None,
                        fadein: None,
                        fadeout: None,
                    },
                ],
            }]
        );
    }

    #[test]
    fn parses_music_stop_with_fadeout() {
        let stmts = ast("label start:\n    music stop fadeout 2.5\n");
        assert_eq!(
            stmts,
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Music {
                    track: None,
                    fadein: None,
                    fadeout: Some(2.5),
                }],
            }]
        );
    }

    #[test]
    fn parses_music_with_fadeout() {
        let stmts = ast("label start:\n    music \"theme.ogg\" fadeout 1.0\n");
        assert_eq!(
            stmts,
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Music {
                    track: Some(FileRef::Literal("theme.ogg".to_owned())),
                    fadein: None,
                    fadeout: Some(1.0),
                }],
            }]
        );
    }

    #[test]
    fn music_fadeout_accepts_an_integer_duration() {
        let stmts = ast("label start:\n    music stop fadeout 2\n");
        assert_eq!(
            stmts,
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Music {
                    track: None,
                    fadein: None,
                    fadeout: Some(2.0),
                }],
            }]
        );
    }

    #[test]
    fn music_fadeout_requires_a_duration() {
        assert_eq!(
            error("label start:\n    music stop fadeout\n"),
            "expected a fadeout duration after `fadeout`"
        );
    }

    #[test]
    fn parses_ambient_start_stop_and_fadeout() {
        let stmts = ast(
            "label start:\n    ambient \"crowd.ogg\"\n    ambient stop fadeout 2.5\n    ambient stop\n",
        );
        assert_eq!(
            stmts,
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![
                    Statement::Ambient {
                        track: Some(FileRef::Literal("crowd.ogg".to_owned())),
                        fadein: None,
                        fadeout: None,
                    },
                    Statement::Ambient {
                        track: None,
                        fadein: None,
                        fadeout: Some(2.5),
                    },
                    Statement::Ambient {
                        track: None,
                        fadein: None,
                        fadeout: None,
                    },
                ],
            }]
        );
    }

    #[test]
    fn ambient_play_with_fadeout_crossfades() {
        let stmts = ast("label start:\n    ambient \"crowd.ogg\" fadeout 1.0\n");
        assert_eq!(
            stmts,
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Ambient {
                    track: Some(FileRef::Literal("crowd.ogg".to_owned())),
                    fadein: None,
                    fadeout: Some(1.0),
                }],
            }]
        );
    }

    #[test]
    fn ambient_fadeout_requires_a_duration() {
        assert_eq!(
            error("label start:\n    ambient stop fadeout\n"),
            "expected a fadeout duration after `fadeout`"
        );
    }

    #[test]
    fn parses_voice_statement() {
        let stmts = ast("label start:\n    voice \"hello.ogg\"\n");
        assert_eq!(
            stmts,
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Voice {
                    path: "hello.ogg".to_owned(),
                }],
            }]
        );
    }

    #[test]
    fn voice_needs_a_path() {
        assert_eq!(error("label start:\n    voice 42\n"), "expected a string");
    }

    #[test]
    fn parses_save_and_load_statements() {
        let stmts = ast("label start:\n    save \"s1\"\n    load \"s1\"\n");
        assert_eq!(
            stmts,
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![
                    Statement::Save {
                        slot: "s1".to_owned(),
                    },
                    Statement::Load {
                        slot: "s1".to_owned(),
                    },
                ],
            }]
        );
    }

    #[test]
    fn save_and_load_need_a_slot_name() {
        assert_eq!(
            error("label start:\n    save 42\n"),
            "expected a slot name after `save`"
        );
        assert_eq!(
            error("label start:\n    load\n"),
            "expected a slot name after `load`"
        );
        assert_eq!(
            error("label start:\n    save \"\"\n"),
            "expected a slot name after `save`"
        );
    }

    #[test]
    fn rejects_music_without_a_track() {
        assert_eq!(
            error("label start:\n    music 42\n"),
            "expected a track path or `stop` after `music`"
        );
    }

    #[test]
    fn parses_jump_call_and_return() {
        assert_eq!(
            ast("label start:\n    call intro\n    jump ask\n    return\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![
                    Statement::Call {
                        args: vec![],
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
                params: vec![],
                name: "a".to_owned(),
                body: vec![Statement::Return],
            }
        );
        assert_eq!(
            program[1],
            Statement::Label {
                params: vec![],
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

    #[test]
    fn parses_let_without_annotation() {
        assert_eq!(
            ast("let trust = 0"),
            vec![Statement::Let {
                name: "trust".to_owned(),
                ty: None,
                value: Expr::Int(0),
            }]
        );
    }

    #[test]
    fn parses_let_with_annotation() {
        assert_eq!(
            ast("let name: string = \"mei\""),
            vec![Statement::Let {
                name: "name".to_owned(),
                ty: Some(Type::Str),
                value: Expr::Str("mei".to_owned()),
            }]
        );
    }

    #[test]
    fn parses_assignment() {
        assert_eq!(
            ast("trust = 5"),
            vec![Statement::Assign {
                name: "trust".to_owned(),
                op: AssignOp::Set,
                value: Expr::Int(5),
            }]
        );
    }

    #[test]
    fn parses_compound_assignment() {
        assert_eq!(
            ast("trust -= 1"),
            vec![Statement::Assign {
                name: "trust".to_owned(),
                op: AssignOp::Sub,
                value: Expr::Int(1),
            }]
        );
    }

    #[test]
    fn parses_bare_call_statement() {
        assert_eq!(
            ast("unlock(\"gallery_art\")"),
            vec![Statement::Expr {
                expr: Expr::Call {
                    name: "unlock".to_owned(),
                    args: vec![Expr::Str("gallery_art".to_owned())],
                },
            }]
        );
    }

    #[test]
    fn parses_dollar_call() {
        assert_eq!(
            ast("$ unlock(\"gallery_art\")"),
            vec![Statement::Expr {
                expr: Expr::Call {
                    name: "unlock".to_owned(),
                    args: vec![Expr::Str("gallery_art".to_owned())],
                },
            }]
        );
    }

    #[test]
    fn parses_dollar_assignment() {
        assert_eq!(
            ast("$ trust += 1"),
            vec![Statement::Assign {
                name: "trust".to_owned(),
                op: AssignOp::Add,
                value: Expr::Int(1),
            }]
        );
    }

    #[test]
    fn parses_arithmetic_precedence() {
        assert_eq!(
            ast("let x = 1 + 2 * 3"),
            vec![Statement::Let {
                name: "x".to_owned(),
                ty: None,
                value: Expr::Binary {
                    op: BinOp::Add,
                    left: Box::new(Expr::Int(1)),
                    right: Box::new(Expr::Binary {
                        op: BinOp::Mul,
                        left: Box::new(Expr::Int(2)),
                        right: Box::new(Expr::Int(3)),
                    }),
                },
            }]
        );
    }

    #[test]
    fn parses_parenthesized_expression() {
        assert_eq!(
            ast("let x = (1 + 2) * 3"),
            vec![Statement::Let {
                name: "x".to_owned(),
                ty: None,
                value: Expr::Binary {
                    op: BinOp::Mul,
                    left: Box::new(Expr::Binary {
                        op: BinOp::Add,
                        left: Box::new(Expr::Int(1)),
                        right: Box::new(Expr::Int(2)),
                    }),
                    right: Box::new(Expr::Int(3)),
                },
            }]
        );
    }

    #[test]
    fn parses_comparison_below_arithmetic() {
        assert_eq!(
            ast("let x = 1 + 2 == 3"),
            vec![Statement::Let {
                name: "x".to_owned(),
                ty: None,
                value: Expr::Binary {
                    op: BinOp::Eq,
                    left: Box::new(Expr::Binary {
                        op: BinOp::Add,
                        left: Box::new(Expr::Int(1)),
                        right: Box::new(Expr::Int(2)),
                    }),
                    right: Box::new(Expr::Int(3)),
                },
            }]
        );
    }

    #[test]
    fn parses_logical_precedence() {
        assert_eq!(
            ast("let x = true or false and true"),
            vec![Statement::Let {
                name: "x".to_owned(),
                ty: None,
                value: Expr::Binary {
                    op: BinOp::Or,
                    left: Box::new(Expr::Bool(true)),
                    right: Box::new(Expr::Binary {
                        op: BinOp::And,
                        left: Box::new(Expr::Bool(false)),
                        right: Box::new(Expr::Bool(true)),
                    }),
                },
            }]
        );
    }

    #[test]
    fn parses_not_binds_looser_than_comparison() {
        // Python/Ren'Py parity (CMP-01): `not a == b` is `not (a == b)` —
        // the negation wraps the whole comparison, not just its left side.
        assert_eq!(
            ast("let x = not trust > 3"),
            vec![Statement::Let {
                name: "x".to_owned(),
                ty: None,
                value: Expr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(Expr::Binary {
                        op: BinOp::Gt,
                        left: Box::new(Expr::Var("trust".to_owned())),
                        right: Box::new(Expr::Int(3)),
                    }),
                },
            }]
        );
    }

    #[test]
    fn parses_not_tighter_than_and_and_or() {
        // `not a and b` is `(not a) and b`: `not` sits between the logical
        // operators and the comparisons, exactly as in Python.
        assert_eq!(
            ast("let x = not a and b"),
            vec![Statement::Let {
                name: "x".to_owned(),
                ty: None,
                value: Expr::Binary {
                    op: BinOp::And,
                    left: Box::new(Expr::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(Expr::Var("a".to_owned())),
                    }),
                    right: Box::new(Expr::Var("b".to_owned())),
                },
            }]
        );
        assert_eq!(
            ast("let x = not a or b"),
            vec![Statement::Let {
                name: "x".to_owned(),
                ty: None,
                value: Expr::Binary {
                    op: BinOp::Or,
                    left: Box::new(Expr::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(Expr::Var("a".to_owned())),
                    }),
                    right: Box::new(Expr::Var("b".to_owned())),
                },
            }]
        );
    }

    #[test]
    fn parses_doubled_not_and_not_over_unary_minus() {
        assert_eq!(
            ast("let x = not not a"),
            vec![Statement::Let {
                name: "x".to_owned(),
                ty: None,
                value: Expr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(Expr::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(Expr::Var("a".to_owned())),
                    }),
                },
            }]
        );
        assert_eq!(
            ast("let x = not -a"),
            vec![Statement::Let {
                name: "x".to_owned(),
                ty: None,
                value: Expr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(Expr::Unary {
                        op: UnaryOp::Neg,
                        expr: Box::new(Expr::Var("a".to_owned())),
                    }),
                },
            }]
        );
    }

    #[test]
    fn parses_unary_minus() {
        assert_eq!(
            ast("let x = -7"),
            vec![Statement::Let {
                name: "x".to_owned(),
                ty: None,
                value: Expr::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(Expr::Int(7)),
                },
            }]
        );
    }

    #[test]
    fn parses_call_with_arguments() {
        assert_eq!(
            ast("let x = random(1, 10)"),
            vec![Statement::Let {
                name: "x".to_owned(),
                ty: None,
                value: Expr::Call {
                    name: "random".to_owned(),
                    args: vec![Expr::Int(1), Expr::Int(10)],
                },
            }]
        );
    }

    #[test]
    fn parses_call_without_arguments() {
        assert_eq!(
            ast("let x = is_ready()"),
            vec![Statement::Let {
                name: "x".to_owned(),
                ty: None,
                value: Expr::Call {
                    name: "is_ready".to_owned(),
                    args: Vec::new(),
                },
            }]
        );
    }

    #[test]
    fn parses_literal_kinds() {
        assert_eq!(
            ast("let a = 3.5"),
            vec![Statement::Let {
                name: "a".to_owned(),
                ty: None,
                value: Expr::Float(3.5),
            }]
        );
        assert_eq!(
            ast("let b = true"),
            vec![Statement::Let {
                name: "b".to_owned(),
                ty: None,
                value: Expr::Bool(true),
            }]
        );
        assert_eq!(
            ast("let c = null"),
            vec![Statement::Let {
                name: "c".to_owned(),
                ty: None,
                value: Expr::Null,
            }]
        );
        assert_eq!(
            ast("let d = \"s\""),
            vec![Statement::Let {
                name: "d".to_owned(),
                ty: None,
                value: Expr::Str("s".to_owned()),
            }]
        );
    }

    #[test]
    fn rejects_incomplete_expression() {
        assert_eq!(error("let x = 1 +"), "expected an expression");
    }

    #[test]
    fn rejects_missing_initializer() {
        assert_eq!(error("let x"), "expected `=`");
    }

    #[test]
    fn rejects_unknown_type() {
        assert_eq!(error("let x: banana = 1"), "unknown type `banana`");
    }

    #[test]
    fn rejects_unbalanced_paren() {
        assert_eq!(error("let x = (1 + 2"), "expected `)`");
    }

    #[test]
    fn parses_menu_with_choices() {
        assert_eq!(
            ast(
                "menu:\n    \"Open.\":\n        trust += 1\n        jump letter\n    \"Ask.\":\n        jump noise\n"
            ),
            vec![Statement::Menu {
                label: None,
                caption: None,
                say: None,
                choices: vec![
                    Choice {
                        prompt: "Open.".to_owned(),
                        condition: None,
                        body: vec![
                            Statement::Assign {
                                name: "trust".to_owned(),
                                op: AssignOp::Add,
                                value: Expr::Int(1),
                            },
                            Statement::Jump {
                                label: "letter".to_owned(),
                            },
                        ],
                    },
                    Choice {
                        prompt: "Ask.".to_owned(),
                        condition: None,
                        body: vec![Statement::Jump {
                            label: "noise".to_owned(),
                        }],
                    },
                ],
            }]
        );
    }

    #[test]
    fn parses_a_menu_choice_with_a_condition() {
        // Spec §4.5: `"prompt" if <expr>:` shows the choice only while the
        // condition holds. The condition belongs to the choice, not the menu.
        assert_eq!(
            ast(
                "menu:\n    \"Open.\" if trust > 5:\n        jump letter\n    \"Ask.\":\n        jump noise\n"
            ),
            vec![Statement::Menu {
                label: None,
                caption: None,
                say: None,
                choices: vec![
                    Choice {
                        prompt: "Open.".to_owned(),
                        condition: Some(Expr::Binary {
                            op: BinOp::Gt,
                            left: Box::new(Expr::Var("trust".to_owned())),
                            right: Box::new(Expr::Int(5)),
                        }),
                        body: vec![Statement::Jump {
                            label: "letter".to_owned(),
                        }],
                    },
                    Choice {
                        prompt: "Ask.".to_owned(),
                        condition: None,
                        body: vec![Statement::Jump {
                            label: "noise".to_owned(),
                        }],
                    },
                ],
            }]
        );
    }

    #[test]
    fn parses_a_menu_choice_condition_with_logic() {
        assert_eq!(
            ast("menu:\n    \"go\" if trust > 0 and not silent:\n        pass\n"),
            vec![Statement::Menu {
                label: None,
                caption: None,
                say: None,
                choices: vec![Choice {
                    prompt: "go".to_owned(),
                    condition: Some(Expr::Binary {
                        op: BinOp::And,
                        left: Box::new(Expr::Binary {
                            op: BinOp::Gt,
                            left: Box::new(Expr::Var("trust".to_owned())),
                            right: Box::new(Expr::Int(0)),
                        }),
                        right: Box::new(Expr::Unary {
                            op: UnaryOp::Not,
                            expr: Box::new(Expr::Var("silent".to_owned())),
                        }),
                    }),
                    body: vec![Statement::Pass],
                }],
            }]
        );
    }

    #[test]
    fn parses_if_else() {
        assert_eq!(
            ast("if trust > 3:\n    mei \"yes\"\nelse:\n    mei \"no\"\n"),
            vec![Statement::If {
                branches: vec![Branch {
                    condition: Expr::Binary {
                        op: BinOp::Gt,
                        left: Box::new(Expr::Var("trust".to_owned())),
                        right: Box::new(Expr::Int(3)),
                    },
                    body: vec![Statement::Say {
                        speaker: "mei".to_owned(),
                        text: "yes".to_owned(),
                    }],
                }],
                else_body: Some(vec![Statement::Say {
                    speaker: "mei".to_owned(),
                    text: "no".to_owned(),
                }]),
            }]
        );
    }

    #[test]
    fn parses_if_elif_else() {
        assert_eq!(
            ast("if a:\n    return\nelif b:\n    return\nelse:\n    return\n"),
            vec![Statement::If {
                branches: vec![
                    Branch {
                        condition: Expr::Var("a".to_owned()),
                        body: vec![Statement::Return],
                    },
                    Branch {
                        condition: Expr::Var("b".to_owned()),
                        body: vec![Statement::Return],
                    },
                ],
                else_body: Some(vec![Statement::Return]),
            }]
        );
    }

    #[test]
    fn parses_if_without_else() {
        assert_eq!(
            ast("if trust:\n    return\n"),
            vec![Statement::If {
                branches: vec![Branch {
                    condition: Expr::Var("trust".to_owned()),
                    body: vec![Statement::Return],
                }],
                else_body: None,
            }]
        );
    }

    #[test]
    fn parses_if_with_logical_condition() {
        assert_eq!(
            ast("if trust > 0 and not silent:\n    jump ok\n"),
            vec![Statement::If {
                branches: vec![Branch {
                    condition: Expr::Binary {
                        op: BinOp::And,
                        left: Box::new(Expr::Binary {
                            op: BinOp::Gt,
                            left: Box::new(Expr::Var("trust".to_owned())),
                            right: Box::new(Expr::Int(0)),
                        }),
                        right: Box::new(Expr::Unary {
                            op: UnaryOp::Not,
                            expr: Box::new(Expr::Var("silent".to_owned())),
                        }),
                    },
                    body: vec![Statement::Jump {
                        label: "ok".to_owned(),
                    }],
                }],
                else_body: None,
            }]
        );
    }

    #[test]
    fn parses_while_loop() {
        assert_eq!(
            ast("while trust < 3:\n    narrator \"tick\"\n"),
            vec![Statement::While {
                condition: Expr::Binary {
                    op: BinOp::Lt,
                    left: Box::new(Expr::Var("trust".to_owned())),
                    right: Box::new(Expr::Int(3)),
                },
                body: vec![Statement::Narrator {
                    text: "tick".to_owned(),
                }],
            }]
        );
    }

    #[test]
    fn parses_nested_while_with_break_and_continue() {
        assert_eq!(
            ast("while true:\n    while a:\n        break\n    continue\n"),
            vec![Statement::While {
                condition: Expr::Bool(true),
                body: vec![
                    Statement::While {
                        condition: Expr::Var("a".to_owned()),
                        body: vec![Statement::Break],
                    },
                    Statement::Continue,
                ],
            }]
        );
    }

    #[test]
    fn parses_pass_statement() {
        assert_eq!(ast("pass\n"), vec![Statement::Pass]);
    }

    #[test]
    fn parses_a_menu_choice_whose_body_is_pass() {
        assert_eq!(
            ast("menu:\n    \"quiet\":\n        pass\n"),
            vec![Statement::Menu {
                label: None,
                caption: None,
                say: None,
                choices: vec![Choice {
                    prompt: "quiet".to_owned(),
                    condition: None,
                    body: vec![Statement::Pass],
                }],
            }]
        );
    }

    #[test]
    fn parses_menu_with_a_label() {
        // The label turns the menu into a re-displayable loop (spec §4.5);
        // a choice body can `jump` back to it.
        assert_eq!(
            ast("label start:\n    menu again:\n        \"go\":\n            return\n"),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Menu {
                    label: Some("again".to_owned()),
                    caption: None,
                    say: None,
                    choices: vec![Choice {
                        prompt: "go".to_owned(),
                        condition: None,
                        body: vec![Statement::Return],
                    }],
                }],
            }]
        );
    }

    #[test]
    fn parses_a_say_menuitem() {
        assert_eq!(
            ast(
                "label start:\n    menu:\n        mei \"Again?\"\n        \"go\":\n            return\n"
            ),
            vec![Statement::Label {
                params: vec![],
                name: "start".to_owned(),
                body: vec![Statement::Menu {
                    label: None,
                    caption: None,
                    say: Some(("mei".to_owned(), "Again?".to_owned())),
                    choices: vec![Choice {
                        prompt: "go".to_owned(),
                        condition: None,
                        body: vec![Statement::Return],
                    }],
                }],
            }]
        );
    }

    #[test]
    fn parses_a_menu_caption() {
        // A bare string inside a menu is the caption above the choices
        // (spec §4.5); a string followed by `:` opens a choice instead.
        assert_eq!(
            ast("menu:\n    \"What now?\"\n    \"go\":\n        pass\n"),
            vec![Statement::Menu {
                label: None,
                caption: Some("What now?".to_owned()),
                say: None,
                choices: vec![Choice {
                    prompt: "go".to_owned(),
                    condition: None,
                    body: vec![Statement::Pass],
                }],
            }]
        );
    }

    #[test]
    fn parses_a_caption_alongside_the_say_menuitem() {
        assert_eq!(
            ast("menu:\n    mei \"Again?\"\n    \"Pick one.\"\n    \"go\":\n        pass\n"),
            vec![Statement::Menu {
                label: None,
                caption: Some("Pick one.".to_owned()),
                say: Some(("mei".to_owned(), "Again?".to_owned())),
                choices: vec![Choice {
                    prompt: "go".to_owned(),
                    condition: None,
                    body: vec![Statement::Pass],
                }],
            }]
        );
    }

    #[test]
    fn rejects_a_second_caption() {
        assert_eq!(
            error("menu:\n    \"One.\"\n    \"Two.\"\n    \"go\":\n        pass\n"),
            "a menu can have at most one caption"
        );
    }

    #[test]
    fn rejects_a_second_say_menuitem() {
        assert_eq!(
            error(
                "label start:\n    menu:\n        mei \"One.\"\n        mei \"Two.\"\n        \"go\":\n            return\n"
            ),
            "a menu can have at most one say menuitem"
        );
    }

    #[test]
    fn rejects_a_menu_without_choices() {
        assert_eq!(
            error("label start:\n    menu:\n        mei \"One.\"\n"),
            "expected a menu choice"
        );
    }

    #[test]
    fn rejects_pass_with_arguments() {
        assert_eq!(error("pass now\n"), "expected end of statement");
    }

    #[test]
    fn rejects_while_without_colon() {
        assert_eq!(error("while trust < 3\n    return\n"), "expected `:`");
    }

    #[test]
    fn rejects_while_without_block() {
        assert_eq!(error("while true:\n"), "expected an indented block");
    }

    #[test]
    fn rejects_menu_without_choices() {
        assert_eq!(error("menu:\n"), "expected an indented block");
    }

    #[test]
    fn rejects_choice_without_block() {
        assert_eq!(error("menu:\n    \"a\":\n"), "expected an indented block");
    }

    #[test]
    fn rejects_else_without_colon() {
        assert_eq!(
            error("if true:\n    return\nelse\n    return\n"),
            "expected `:`"
        );
    }
}
