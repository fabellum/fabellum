// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Block-structured statements: `label`, `menu`, `transform`, `style`,
//! `table`, and `if`/`elif`/`else`.

use crate::ast::{
    Branch, Choice, Param, ScreenAction, ScreenBranch, ScreenElement, ScreenPosition, Statement,
    StyleValue,
};
use crate::lexer::Token;

use super::{ParseError, Parser};

/// The transform properties accepted in v0.1 (spec §4.3b).
const TRANSFORM_PROPS: &[&str] = &[
    "xalign", "yalign", "xpos", "xanchor", "ypos", "yanchor", "zoom", "rotate", "alpha",
];

impl Parser<'_> {
    /// Parses `label name(params):` followed by an indented block; the
    /// parameter list is optional (spec §4.1).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed labels or blocks.
    pub(super) fn parse_label(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        // Labels may collide with statement keywords (`label main_menu:`).
        let name = self.expect_name()?;
        let params = if self.peek() == Some(&Token::LParen) {
            self.parse_params()?
        } else {
            Vec::new()
        };
        self.expect(&Token::Colon, "`:`")?;
        let body = self.parse_indented_block(Self::parse_statement)?;
        Ok(Statement::Label { name, params, body })
    }

    /// Parses a label parameter list: `(name = default, name, ...)`. The
    /// default is optional; a parameter without one must be passed by every
    /// `call` (spec §4.1).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on a malformed parameter list.
    fn parse_params(&mut self) -> Result<Vec<Param>, ParseError> {
        self.expect(&Token::LParen, "`(`")?;
        let mut params = Vec::new();
        if self.peek() == Some(&Token::RParen) {
            self.pos += 1;
            return Ok(params);
        }
        loop {
            let name = self.expect_name()?;
            let default = if self.peek() == Some(&Token::Assign) {
                self.pos += 1;
                Some(self.parse_expr()?)
            } else {
                None
            };
            params.push(Param { name, default });
            match self.peek() {
                Some(Token::Comma) => self.pos += 1,
                Some(Token::RParen) => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(Self::error("expected `,` or `)`")),
            }
        }
        Ok(params)
    }

    /// Parses `transform name:` followed by an indented block of
    /// `property value` lines (spec §4.3b).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed transforms, unknown or duplicate
    /// properties, or non-numeric values.
    pub(super) fn parse_transform(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let name = self.expect_ident()?;
        self.expect(&Token::Colon, "`:`")?;
        let props = self.parse_indented_block(Self::parse_transform_prop)?;
        for (index, (prop, _)) in props.iter().enumerate() {
            if props[..index].iter().any(|(earlier, _)| earlier == prop) {
                return Err(Self::error(format!(
                    "duplicate transform property `{prop}`"
                )));
            }
        }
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
        let value = self.number_value()?;
        self.end_statement()?;
        Ok((name, value))
    }

    /// Parses `style name:` followed by an indented block of presentation
    /// properties (spec §4.3c).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed styles, unknown or duplicate
    /// properties, or invalid colors.
    pub(super) fn parse_style(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let name = self.expect_ident()?;
        self.expect(&Token::Colon, "`:`")?;
        let props = self.parse_indented_block(Self::parse_style_prop)?;
        for (index, (prop, _)) in props.iter().enumerate() {
            if props[..index].iter().any(|(earlier, _)| earlier == prop) {
                return Err(Self::error(format!("duplicate style property `{prop}`")));
            }
        }
        Ok(Statement::Style { name, props })
    }

    /// Parses one `property value` line inside a style block.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on unknown properties, non-numeric values, or
    /// invalid colors.
    fn parse_style_prop(&mut self) -> Result<(String, StyleValue), ParseError> {
        let name = self.expect_ident()?;
        match name.as_str() {
            "color" | "speaker" | "background" => {
                let text = self.expect_str()?;
                let color = hex_color(&text)
                    .ok_or_else(|| Self::error(format!("invalid color `{name}`")))?;
                self.end_statement()?;
                Ok((name, StyleValue::Color(color)))
            }
            "size" | "alpha" | "yalign" => {
                let value = self.number_value()?;
                self.end_statement()?;
                Ok((name, StyleValue::Number(value)))
            }
            _ => Err(Self::error(format!("unknown style property `{name}`"))),
        }
    }

    /// Parses `table name:` followed by an indented block of
    /// `"original" = "translation"` lines (spec §4.14).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed tables or duplicate entries.
    pub(super) fn parse_table(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let name = self.expect_ident()?;
        self.expect(&Token::Colon, "`:`")?;
        let pairs = self.parse_indented_block(Self::parse_table_pair)?;
        for (index, (key, _)) in pairs.iter().enumerate() {
            if pairs[..index].iter().any(|(earlier, _)| earlier == key) {
                return Err(Self::error(format!("duplicate table entry `{key}`")));
            }
        }
        Ok(Statement::Table { name, pairs })
    }

    /// Parses one `"original" = "translation"` line inside a table block.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] when either side is not a string.
    fn parse_table_pair(&mut self) -> Result<(String, String), ParseError> {
        let key = self.expect_str()?;
        self.expect(&Token::Assign, "`=`")?;
        let value = self.expect_str()?;
        self.end_statement()?;
        Ok((key, value))
    }

    /// Parses `screen name(params):` followed by an indented block of screen
    /// elements (spec §4.16).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed screens or blocks.
    pub(super) fn parse_screen(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let name = self.expect_ident()?;
        let params = if self.peek() == Some(&Token::LParen) {
            self.parse_params()?
        } else {
            Vec::new()
        };
        self.expect(&Token::Colon, "`:`")?;
        let body = self.parse_indented_block(Self::parse_screen_element)?;
        Ok(Statement::Screen { name, params, body })
    }

    /// Parses one screen element inside a screen block.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed screen elements.
    fn parse_screen_element(&mut self) -> Result<ScreenElement, ParseError> {
        match self.peek() {
            Some(Token::Ident(word)) if word == "add" => self.parse_screen_add(),
            Some(Token::Ident(word)) if word == "text" => self.parse_screen_text(),
            Some(Token::Ident(word)) if word == "textbutton" => self.parse_screen_textbutton(),
            Some(Token::Ident(word)) if word == "vbox" => self.parse_screen_container("vbox"),
            Some(Token::Ident(word)) if word == "hbox" => self.parse_screen_container("hbox"),
            Some(Token::Ident(word)) if word == "frame" => self.parse_screen_container("frame"),
            Some(Token::If) => self.parse_screen_if(),
            _ => Err(Self::error("expected a screen element")),
        }
    }

    /// Parses `add "path" [xpos N] [ypos N]`.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed add elements.
    fn parse_screen_add(&mut self) -> Result<ScreenElement, ParseError> {
        self.bump();
        let path = self.expect_str()?;
        let (xpos, ypos) = self.parse_screen_positions()?;
        self.end_statement()?;
        Ok(ScreenElement::Add { path, xpos, ypos })
    }

    /// Parses `text "content" [xpos N] [ypos N]`.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed text elements.
    fn parse_screen_text(&mut self) -> Result<ScreenElement, ParseError> {
        self.bump();
        let content = self.expect_str()?;
        let (xpos, ypos) = self.parse_screen_positions()?;
        self.end_statement()?;
        Ok(ScreenElement::Text {
            content,
            xpos,
            ypos,
        })
    }

    /// Parses `textbutton "label" [xpos N] [ypos N] action <action>`.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed textbutton elements.
    fn parse_screen_textbutton(&mut self) -> Result<ScreenElement, ParseError> {
        self.bump();
        let label = self.expect_str()?;
        let (xpos, ypos) = self.parse_screen_positions()?;
        self.expect(&Token::Ident("action".to_owned()), "`action`")?;
        let action = self.parse_screen_action()?;
        self.end_statement()?;
        Ok(ScreenElement::TextButton {
            label,
            xpos,
            ypos,
            action,
        })
    }

    /// Parses `vbox:`, `hbox:`, or `frame:` followed by an indented block.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed containers.
    fn parse_screen_container(&mut self, name: &str) -> Result<ScreenElement, ParseError> {
        self.bump();
        self.expect(&Token::Colon, "`:`")?;
        let children = self.parse_indented_block(Self::parse_screen_element)?;
        match name {
            "vbox" => Ok(ScreenElement::VStack { children }),
            "hbox" => Ok(ScreenElement::HBox { children }),
            "frame" => Ok(ScreenElement::Frame { children }),
            _ => unreachable!(),
        }
    }

    /// Parses `if <expr>:`, `elif <expr>:`, and `else:` blocks.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed conditionals.
    fn parse_screen_if(&mut self) -> Result<ScreenElement, ParseError> {
        self.bump();
        let condition = self.parse_expr()?;
        self.expect(&Token::Colon, "`:`")?;
        let body = self.parse_indented_block(Self::parse_screen_element)?;

        let mut branches = vec![ScreenBranch::If { condition, body }];
        let mut else_body = None;

        loop {
            match self.peek() {
                Some(Token::Elif) => {
                    self.bump();
                    let condition = self.parse_expr()?;
                    self.expect(&Token::Colon, "`:`")?;
                    let body = self.parse_indented_block(Self::parse_screen_element)?;
                    branches.push(ScreenBranch::Elif { condition, body });
                }
                Some(Token::Else) => {
                    self.bump();
                    self.expect(&Token::Colon, "`:`")?;
                    else_body = Some(self.parse_indented_block(Self::parse_screen_element)?);
                    break;
                }
                _ => break,
            }
        }

        Ok(ScreenElement::If {
            branches,
            else_body,
        })
    }

    /// Parses optional `xpos` and `ypos` clauses.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed positions.
    fn parse_screen_positions(&mut self) -> Result<(ScreenPosition, ScreenPosition), ParseError> {
        let mut xpos = ScreenPosition::Default;
        let mut ypos = ScreenPosition::Default;

        loop {
            match self.peek() {
                Some(Token::Ident(word)) if word == "xpos" => {
                    self.bump();
                    xpos = self.parse_screen_position()?;
                }
                Some(Token::Ident(word)) if word == "ypos" => {
                    self.bump();
                    ypos = self.parse_screen_position()?;
                }
                _ => break,
            }
        }

        Ok((xpos, ypos))
    }

    /// Parses a single position value: either an integer or a parameter name.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed positions.
    fn parse_screen_position(&mut self) -> Result<ScreenPosition, ParseError> {
        match self.bump() {
            Some(Token::Int(value)) => {
                let pixels = i32::try_from(*value)
                    .map_err(|_| Self::error("screen position out of range"))?;
                Ok(ScreenPosition::Pixels(pixels))
            }
            Some(Token::Ident(name)) => Ok(ScreenPosition::Param(name.clone())),
            _ => Err(Self::error("expected a position value")),
        }
    }

    /// Parses a screen action: `Return()`, `Return(expr)`, `Jump(expr)`, or `Call(expr)`.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed actions.
    fn parse_screen_action(&mut self) -> Result<ScreenAction, ParseError> {
        match self.peek() {
            Some(Token::Ident(word)) if word == "Return" => {
                self.bump();
                self.expect(&Token::LParen, "`(`")?;
                if self.peek() == Some(&Token::RParen) {
                    self.bump();
                    Ok(ScreenAction::Return(None))
                } else {
                    let expr = self.parse_expr()?;
                    self.expect(&Token::RParen, "`)`")?;
                    Ok(ScreenAction::Return(Some(expr)))
                }
            }
            Some(Token::Ident(word)) if word == "Jump" => {
                self.bump();
                self.expect(&Token::LParen, "`(`")?;
                let expr = self.parse_expr()?;
                self.expect(&Token::RParen, "`)`")?;
                Ok(ScreenAction::Jump(expr))
            }
            Some(Token::Ident(word)) if word == "Call" => {
                self.bump();
                self.expect(&Token::LParen, "`(`")?;
                let expr = self.parse_expr()?;
                self.expect(&Token::RParen, "`)`")?;
                Ok(ScreenAction::Call(expr))
            }
            _ => Err(Self::error("expected Return, Jump, or Call")),
        }
    }

    /// Consumes a numeric literal (integer or float) and returns it as `f64`,
    /// honoring a leading `-`.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] when the next token is not a number.
    fn number_value(&mut self) -> Result<f64, ParseError> {
        let negative = self.peek() == Some(&Token::Minus);
        if negative {
            self.bump();
        }
        let value = match self.bump() {
            Some(Token::Int(number)) => int_as_f64(*number),
            Some(Token::Float(value)) => *value,
            _ => return Err(Self::error("expected a numeric value")),
        };
        Ok(if negative { -value } else { value })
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
            items.push(self.nested(&mut parse_item)?);
        }
        if items.is_empty() {
            return Err(Self::error("expected an indented block"));
        }
        if self.peek() == Some(&Token::Dedent) {
            self.pos += 1;
        }
        Ok(items)
    }

    /// Parses a `menu [label]:` header with an optional caption, an optional
    /// say menuitem, and `"prompt":` choice blocks (spec §4.5).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed menus or choices.
    pub(super) fn parse_menu(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let label = match self.peek() {
            Some(Token::Ident(name)) => Some(name.clone()),
            _ => None,
        };
        if label.is_some() {
            self.bump();
        }
        self.expect(&Token::Colon, "`:`")?;
        self.expect(&Token::Newline, "a newline after the menu header")?;
        self.expect(&Token::Indent, "an indented block")?;
        let mut caption = None;
        let mut say = None;
        let mut choices = Vec::new();
        while !self.at_end() && self.peek() != Some(&Token::Dedent) {
            match self.peek() {
                Some(Token::Str(_)) => {
                    // A string followed by `:` or `if` opens a choice; a bare
                    // string is the caption above the choices (spec §4.5).
                    if matches!(
                        self.tokens.get(self.pos + 1),
                        Some(&Token::Colon | &Token::If)
                    ) {
                        choices.push(self.parse_choice()?);
                    } else if caption.is_some() {
                        return Err(Self::error("a menu can have at most one caption"));
                    } else {
                        caption = Some(self.expect_str()?);
                        self.end_statement()?;
                    }
                }
                Some(Token::Ident(_)) => {
                    if say.is_some() {
                        return Err(Self::error("a menu can have at most one say menuitem"));
                    }
                    match self.parse_ident_statement()? {
                        Statement::Say { speaker, text } => say = Some((speaker, text)),
                        _ => {
                            return Err(Self::error("expected a menu choice or a say menuitem"));
                        }
                    }
                }
                _ => return Err(Self::error("expected a menu choice or a say menuitem")),
            }
        }
        if choices.is_empty() {
            return Err(Self::error("expected a menu choice"));
        }
        if self.peek() == Some(&Token::Dedent) {
            self.pos += 1;
        }
        Ok(Statement::Menu {
            label,
            caption,
            say,
            choices,
        })
    }

    /// Parses one menu choice: a string prompt, an optional `if <expr>`
    /// availability condition, a colon, and a block (spec §4.5).
    fn parse_choice(&mut self) -> Result<Choice, ParseError> {
        let prompt = self.expect_str()?;
        let condition = if self.peek() == Some(&Token::If) {
            self.bump();
            Some(self.parse_expr()?)
        } else {
            None
        };
        self.expect(&Token::Colon, "`:`")?;
        let body = self.parse_indented_block(Self::parse_statement)?;
        Ok(Choice {
            prompt,
            condition,
            body,
        })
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
pub(super) fn int_as_f64(number: i64) -> f64 {
    number.to_string().parse().unwrap_or(f64::MAX)
}

/// Parses a `#rrggbb` color into RGB fractions in `0.0..=1.0`.
fn hex_color(text: &str) -> Option<[f32; 3]> {
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let mut channels = [0.0f32; 3];
    for (index, pair) in hex.as_bytes().chunks(2).enumerate() {
        let value = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
        channels[index] = f32::from(value) / 255.0;
    }
    Some(channels)
}
