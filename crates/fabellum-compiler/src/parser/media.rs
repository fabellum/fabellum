// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Scene, dialogue, sound, and checkpoint statements.

mod composite;

use super::{ParseError, Parser, Statement, Token};
use crate::ast::{Expr, FileRef, ImageValue};
use std::fmt::Write as _;

impl Parser<'_> {
    fn expect_int(&mut self) -> Result<i32, ParseError> {
        let negative = self.peek() == Some(&Token::Minus);
        if negative {
            self.bump();
        }
        match self.bump() {
            Some(Token::Int(value)) => {
                let signed = if negative {
                    -i128::from(*value)
                } else {
                    i128::from(*value)
                };
                i32::try_from(signed).map_err(|_| Self::error("integer out of range"))
            }
            _ => Err(Self::error("expected an integer")),
        }
    }

    pub(super) fn parse_save(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        Ok(Statement::Save {
            slot: self.parse_slot("save")?,
        })
    }

    pub(super) fn parse_load(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        Ok(Statement::Load {
            slot: self.parse_slot("load")?,
        })
    }

    /// Consumes a slot name: a non-empty string, then the statement end.
    fn parse_slot(&mut self, keyword: &str) -> Result<String, ParseError> {
        let slot = match self.bump() {
            Some(Token::Str(text)) if !text.is_empty() => text.clone(),
            _ => {
                return Err(Self::error(format!(
                    "expected a slot name after `{keyword}`"
                )));
            }
        };
        self.end_statement()?;
        Ok(slot)
    }

    /// Parses `preload scene <name> [at <variant>]` and
    /// `preload character <name> [<expression>]` (spec §4.3d).
    pub(super) fn parse_preload(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        match self.bump() {
            Some(Token::Scene) => {
                let name = self.expect_name()?;
                let mut variant = None;
                if self.peek() == Some(&Token::At) {
                    self.bump();
                    variant = Some(self.expect_ident()?);
                }
                self.end_statement()?;
                Ok(Statement::PreloadScene { name, variant })
            }
            Some(Token::Ident(word)) if word == "character" => {
                let name = self.expect_name()?;
                let expression = if self.peek().is_some_and(Token::is_name) {
                    Some(self.expect_name()?)
                } else {
                    None
                };
                self.end_statement()?;
                Ok(Statement::PreloadCharacter { name, expression })
            }
            _ => Err(Self::error(
                "expected `scene` or `character` after `preload`",
            )),
        }
    }

    pub(super) fn parse_scene(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        // Ren'Py joins every word of a scene name into one image key
        // (`scene bg school classroom` names `bg school classroom`), the
        // same rule `image` definitions follow.
        let mut words = vec![self.expect_name()?];
        while self.peek().is_some_and(Token::is_name) {
            words.push(self.expect_name()?);
        }
        let image = words.join(" ");
        let mut at = None;
        let mut with = None;
        while matches!(self.peek(), Some(Token::At | Token::With)) {
            let is_at = self.bump() == Some(&Token::At);
            let name = self.parse_opaque_name()?;
            if is_at {
                at = Some(name);
            } else {
                with = Some(name);
            }
        }
        self.end_statement()?;
        Ok(Statement::Scene { image, at, with })
    }

    /// Parses a clause name: an identifier with an optional balanced
    /// parenthesized argument list, kept as one opaque string
    /// (`Dissolve(0.1)`, `Fullpan(15)`). Used for `with` transitions and
    /// `at` placements; the renderer resolves the name, and parameterized
    /// forms from Ren'Py games pass through unchanged (a transition maps
    /// to an instant switch, spec §6; a placement shows at the default
    /// position, spec §4.3b).
    fn parse_opaque_name(&mut self) -> Result<String, ParseError> {
        let mut name = self.expect_ident()?;
        if self.peek() != Some(&Token::LParen) {
            return Ok(name);
        }
        self.bump();
        let mut args = String::from("(");
        let mut depth = 1usize;
        while depth > 0 {
            match self
                .bump()
                .ok_or_else(|| Self::error("unterminated transition arguments"))?
            {
                Token::LParen => {
                    depth += 1;
                    args.push('(');
                }
                Token::RParen => {
                    depth -= 1;
                    if depth > 0 {
                        args.push(')');
                    }
                }
                Token::Comma => args.push_str(", "),
                Token::Int(value) => {
                    args.push_str(&value.to_string());
                }
                Token::Float(value) => {
                    args.push_str(&value.to_string());
                }
                Token::Ident(word) => args.push_str(word),
                Token::Str(text) => {
                    let _ = write!(args, "{text:?}");
                }
                // Ren'Py transitions take keyword arguments (`color="#fff"`)
                // and signed numbers (`Move(-1, 2)`); the whole argument list
                // stays one opaque string the runtime maps to an instant
                // switch (spec §6), so the source spelling is kept.
                Token::Assign => args.push('='),
                Token::Minus => args.push('-'),
                Token::Plus => args.push('+'),
                Token::True => args.push_str("true"),
                Token::False => args.push_str("false"),
                Token::Null => args.push_str("null"),
                _ => return Err(Self::error("unsupported argument")),
            }
        }
        args.push(')');
        name.push_str(&args);
        Ok(name)
    }

    /// Parses `image name [words...] = value`, where the value is a path
    /// string or a `Composite(...)` canvas (spec §4.3a). The name words are
    /// joined with spaces so the definition key matches `show`/`scene`
    /// lookup keys.
    pub(super) fn parse_image(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let mut words = vec![self.expect_name()?];
        while self.peek().is_some_and(Token::is_name) {
            words.push(self.expect_name()?);
        }
        if self.bump() != Some(&Token::Assign) {
            return Err(Self::error("expected `=` after the image name"));
        }
        let value = match self.bump() {
            Some(Token::Str(path)) => ImageValue::Path(path.clone()),
            Some(Token::Ident(name)) if name == "Composite" => {
                ImageValue::Composite(self.parse_composite()?)
            }
            _ => return Err(Self::error("expected a string path or Composite")),
        };
        self.end_statement()?;
        Ok(Statement::Image {
            name: words.join(" "),
            value,
        })
    }

    pub(super) fn parse_show(&mut self) -> Result<Statement, ParseError> {
        self.bump();

        // Check for `show screen name(args)`
        if let Some(Token::Screen) = self.peek() {
            return self.parse_show_screen();
        }

        let character = self.expect_name()?;
        // Clauses (`as`, `at`, `with`, `zorder`) may appear in any order and
        // the expression may follow any of them, as in Ren'Py:
        // `show ruby as a happy at left` and `show ruby happy as a at left`
        // both parse. A second `as` is rejected.
        let mut expression = None;
        let mut tag = None;
        let mut transform = None;
        let mut with = None;
        let mut zorder = None;
        loop {
            match self.peek() {
                Some(Token::At | Token::With | Token::Zorder | Token::As) => match self.bump() {
                    Some(Token::At) => {
                        let name = self.parse_opaque_name()?;
                        transform = Some(name);
                    }
                    Some(Token::With) => {
                        let name = self.parse_opaque_name()?;
                        with = Some(name);
                    }
                    Some(Token::Zorder) => {
                        zorder = Some(self.expect_int()?);
                    }
                    Some(Token::As) => {
                        if tag.is_some() {
                            return Err(Self::error("`show` takes at most one `as` tag"));
                        }
                        if !self.peek().is_some_and(Token::is_name) {
                            return Err(Self::error("`show` needs a tag name after `as`"));
                        }
                        tag = Some(self.expect_name()?);
                    }
                    _ => unreachable!(),
                },
                Some(token) if token.is_name() && expression.is_none() => {
                    expression = Some(self.expect_name()?);
                }
                _ => break,
            }
        }
        self.end_statement()?;
        Ok(Statement::Show {
            character,
            tag,
            expression,
            transform,
            with,
            zorder,
        })
    }

    /// Parses `show screen name(args)` (spec §4.16).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed show screen statements.
    fn parse_show_screen(&mut self) -> Result<Statement, ParseError> {
        self.bump(); // consume "screen"
        let name = self.expect_ident()?;
        let args = if self.peek() == Some(&Token::LParen) {
            self.parse_args()?
        } else {
            Vec::new()
        };
        self.end_statement()?;
        Ok(Statement::ShowScreen { name, args })
    }

    pub(super) fn parse_hide(&mut self) -> Result<Statement, ParseError> {
        self.bump();

        // Check for `hide screen name`
        if let Some(Token::Screen) = self.peek() {
            return self.parse_hide_screen();
        }

        let character = self.expect_name()?;
        let mut with = None;
        if self.peek() == Some(&Token::With) {
            self.bump();
            with = Some(self.parse_opaque_name()?);
        }
        self.end_statement()?;
        Ok(Statement::Hide { character, with })
    }

    /// Parses `hide screen name` (spec §4.16).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed hide screen statements.
    fn parse_hide_screen(&mut self) -> Result<Statement, ParseError> {
        self.bump(); // consume "screen"
        let name = self.expect_ident()?;
        self.end_statement()?;
        Ok(Statement::HideScreen { name })
    }

    pub(super) fn parse_narrator(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let text = self.expect_str()?;
        self.end_statement()?;
        Ok(Statement::Narrator { text })
    }

    pub(super) fn parse_music(&mut self) -> Result<Statement, ParseError> {
        let track = self.loop_track("music")?;
        let (fadein, fadeout) = self.parse_fades(track.is_some())?;
        Ok(Statement::Music {
            track,
            fadein,
            fadeout,
        })
    }

    pub(super) fn parse_ambient(&mut self) -> Result<Statement, ParseError> {
        let track = self.loop_track("ambient")?;
        let (fadein, fadeout) = self.parse_fades(track.is_some())?;
        Ok(Statement::Ambient {
            track,
            fadein,
            fadeout,
        })
    }

    fn loop_track(&mut self, channel: &str) -> Result<Option<FileRef>, ParseError> {
        self.bump();
        if matches!(self.peek(), Some(Token::Ident(word)) if word == "stop") {
            self.bump();
            return Ok(None);
        }
        let track = self.file_ref()?;
        // A bare number, boolean or null is never a path; reject it here so
        // the mistake points at the statement, not at a later type check.
        if let FileRef::Computed(Expr::Int(_) | Expr::Float(_) | Expr::Bool(_) | Expr::Null) =
            &track
        {
            return Err(Self::error(format!(
                "expected a track path or `stop` after `{channel}`"
            )));
        }
        Ok(Some(track))
    }

    /// Parses a runtime file reference: a bare string literal stays a
    /// `FileRef::Literal`, any other string expression becomes a
    /// `FileRef::Computed` (spec §4.11). The whole expression is parsed, so
    /// `"hits/" + rank + ".ogg"` is one computed reference, not a literal
    /// followed by trailing tokens.
    fn file_ref(&mut self) -> Result<FileRef, ParseError> {
        match self.parse_expr()? {
            Expr::Str(path) => Ok(FileRef::Literal(path)),
            other => Ok(FileRef::Computed(other)),
        }
    }

    fn parse_fades(&mut self, playing: bool) -> Result<(Option<f64>, Option<f64>), ParseError> {
        let (mut fadein, mut fadeout) = (None, None);
        while let Some(Token::Ident(word)) = self.peek() {
            let (name, slot) = match word.as_str() {
                "fadein" if playing => ("fadein", &mut fadein),
                "fadein" => return Err(Self::error("fadein requires a track")),
                "fadeout" => ("fadeout", &mut fadeout),
                _ => break,
            };
            if slot.is_some() {
                return Err(Self::error(format!("duplicate {name}")));
            }
            self.bump();
            let seconds = match self.bump() {
                Some(Token::Float(value)) => *value,
                Some(Token::Int(value)) => super::block::int_as_f64(*value),
                _ => {
                    return Err(Self::error(format!(
                        "expected a {name} duration after `{name}`"
                    )));
                }
            };
            // Duration::MAX rounds up when converted to the mixer’s f32 seconds.
            let max = std::time::Duration::MAX.as_secs_f32().next_down();
            if !(0.0..=f64::from(max)).contains(&seconds) {
                return Err(Self::error(format!(
                    "{name} duration exceeds the audio range"
                )));
            }
            *slot = Some(seconds);
        }
        self.end_statement()?;
        Ok((fadein, fadeout))
    }

    /// `sound "path"` plays a one-shot sound effect.
    pub(super) fn parse_sound(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        if matches!(self.peek(), Some(Token::Ident(word)) if word == "stop") {
            self.bump();
            let (_, fadeout) = self.parse_fades(false)?;
            return Ok(Statement::StopSound { fadeout });
        }
        let path = self.file_ref()?;
        self.end_statement()?;
        Ok(Statement::Sound { path })
    }

    /// `voice "path"` plays a one-shot voice line.
    pub(super) fn parse_voice(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let path = self.expect_str()?;
        self.end_statement()?;
        Ok(Statement::Voice { path })
    }

    /// `language "name"` activates the translation table `name` (spec §4.14).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] when the language name is not a string.
    pub(super) fn parse_language(&mut self) -> Result<Statement, ParseError> {
        self.bump();
        let lang = self.expect_str()?;
        self.end_statement()?;
        Ok(Statement::Language { lang })
    }
}
