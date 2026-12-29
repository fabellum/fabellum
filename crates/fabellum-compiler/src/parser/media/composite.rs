// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! `Composite(...)` image values (spec §4.3a).

use super::super::block::int_as_f64;
use super::{ParseError, Parser, Token};
use crate::ast::{CompositeDef, CompositeLayer, CompositeLayerImage};

/// The layer keyword that maps to Ren'Py `im.Scale`; Fabellum Script has no
/// module syntax, so the `im.` prefix is dropped (spec §4.3a).
const SCALE: &str = "Scale";
/// The layer constructor that fades a path to an opacity. Ren'Py displayable
/// classes are title case and Fabellum keeps that spelling, so this is an
/// identifier, not the lowercase `transform` statement keyword (spec §4.3a).
const TRANSFORM: &str = "Transform";
/// The layer keyword that builds a nested canvas.
const COMPOSITE: &str = "Composite";

impl Parser<'_> {
    /// Parses the body of a `Composite` call after the keyword:
    /// `((width, height), position?, layer, ...)`. The canvas comes first;
    /// the remaining arguments are comma-separated positions and layer
    /// images. A position is an argument of its own and must be followed by
    /// a layer, which it places; layers without a position land at `(0, 0)`;
    /// at least one layer is needed.
    pub(super) fn parse_composite(&mut self) -> Result<CompositeDef, ParseError> {
        self.expect(&Token::LParen, "`(` after `Composite`")?;
        let (width, height) = self.parse_dimension_tuple()?;
        let mut layers = Vec::new();
        let mut position = None;
        while self.peek() == Some(&Token::Comma) {
            self.bump();
            if self.peek() == Some(&Token::LParen) {
                if position.is_some() {
                    return Err(Self::error("a position is not followed by a layer"));
                }
                position = Some(self.parse_position()?);
                continue;
            }
            let image = self.parse_composite_layer()?;
            let (x, y) = position.take().unwrap_or((0, 0));
            layers.push(CompositeLayer { x, y, image });
        }
        self.expect(&Token::RParen, "`)` after the composite layers")?;
        if layers.is_empty() {
            return Err(Self::error("a Composite needs at least one layer"));
        }
        if position.is_some() {
            return Err(Self::error("a position is not followed by a layer"));
        }
        Ok(CompositeDef {
            width,
            height,
            layers,
        })
    }

    /// Parses one layer image: a path string, `Transform`, `Scale`, or a
    /// nested `Composite`.
    fn parse_composite_layer(&mut self) -> Result<CompositeLayerImage, ParseError> {
        match self.bump() {
            Some(Token::Str(path)) => Ok(CompositeLayerImage::Path(path.clone())),
            Some(Token::Ident(name)) if name == TRANSFORM => self.parse_faded_layer(),
            Some(Token::Ident(name)) if name == SCALE => self.parse_scaled_layer(),
            Some(Token::Ident(name)) if name == COMPOSITE => Ok(CompositeLayerImage::Nested(
                Box::new(self.parse_composite()?),
            )),
            _ => Err(Self::error("expected a layer image")),
        }
    }

    /// Parses the body of `Transform("path", alpha=N)` after the keyword.
    /// Only the `alpha` property is supported (spec §4.3a); it is required.
    fn parse_faded_layer(&mut self) -> Result<CompositeLayerImage, ParseError> {
        self.expect(&Token::LParen, "`(` after `Transform`")?;
        let path = self.expect_str()?;
        self.expect(&Token::Comma, "`,` after the layer path")?;
        let mut alpha = None;
        while self.peek() != Some(&Token::RParen) {
            let property = self.expect_ident()?;
            if property != "alpha" {
                return Err(Self::error(format!(
                    "unsupported Transform property `{property}`"
                )));
            }
            self.expect(&Token::Assign, "`=` after the property name")?;
            alpha = Some(self.expect_alpha()?);
            if self.peek() == Some(&Token::Comma) {
                self.bump();
            }
        }
        self.expect(&Token::RParen, "`)` after the Transform layers")?;
        let alpha = alpha.ok_or_else(|| Self::error("Transform needs `alpha`"))?;
        Ok(CompositeLayerImage::Faded { path, alpha })
    }

    /// Parses the body of `Scale("path", width, height)` after the keyword.
    /// The sizes are flat arguments, not a tuple (spec §4.3a).
    fn parse_scaled_layer(&mut self) -> Result<CompositeLayerImage, ParseError> {
        self.expect(&Token::LParen, "`(` after `Scale`")?;
        let path = self.expect_str()?;
        self.expect(&Token::Comma, "`,` after the layer path")?;
        let width = self.expect_dimension()?;
        self.expect(&Token::Comma, "`,` between the dimensions")?;
        let height = self.expect_dimension()?;
        self.expect(&Token::RParen, "`)` after the Scale arguments")?;
        Ok(CompositeLayerImage::Scaled {
            path,
            width,
            height,
        })
    }

    /// Parses a `(width, height)` tuple of positive pixel dimensions: the
    /// canvas size and `Scale` sizes. Bounds follow the position range so
    /// every dimension fits a signed 32-bit integer.
    fn parse_dimension_tuple(&mut self) -> Result<(u32, u32), ParseError> {
        self.expect(&Token::LParen, "a `(width, height)` tuple")?;
        let width = self.expect_dimension()?;
        self.expect(&Token::Comma, "`,` between the dimensions")?;
        let height = self.expect_dimension()?;
        self.expect(&Token::RParen, "`)` after the dimensions")?;
        Ok((width, height))
    }

    /// Parses a layer position `(x, y)`: signed 32-bit integers relative to
    /// the canvas top-left.
    fn parse_position(&mut self) -> Result<(i32, i32), ParseError> {
        self.expect(&Token::LParen, "a position `(x, y)`")?;
        let x = self.expect_int()?;
        self.expect(&Token::Comma, "`,` in the position")?;
        let y = self.expect_int()?;
        self.expect(&Token::RParen, "`)` after the position")?;
        Ok((x, y))
    }

    /// Consumes a positive dimension literal, bounded by `i32::MAX`.
    fn expect_dimension(&mut self) -> Result<u32, ParseError> {
        match self.bump() {
            Some(Token::Int(value)) if (1..=i64::from(i32::MAX)).contains(value) => {
                u32::try_from(*value).map_err(|_| Self::error("expected positive dimensions"))
            }
            _ => Err(Self::error("expected positive dimensions")),
        }
    }

    /// Consumes an `alpha` value: any finite number. The renderer clamps
    /// out-of-range opacities, so the parser does not.
    fn expect_alpha(&mut self) -> Result<f64, ParseError> {
        match self.bump() {
            Some(Token::Float(value)) if value.is_finite() => Ok(*value),
            Some(Token::Int(value)) => Ok(int_as_f64(*value)),
            _ => Err(Self::error("expected a number after `alpha=`")),
        }
    }
}
