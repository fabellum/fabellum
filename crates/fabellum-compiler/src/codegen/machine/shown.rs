// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! A shown screen binds arguments locally. Its immutable contents are part
//! of the story, while visibility and coordinates belong to the snapshot.

use super::{CodegenError, Edge, Graph, error, rust_string, ty::RustType, value::standalone};
use crate::ast::{Expr, ScreenBranch, ScreenElement, ScreenPosition};
use std::fmt::Write as _;

#[derive(Default)]
struct Layout {
    items: Vec<String>,
    code: String,
}

impl Graph<'_> {
    pub(super) fn shown(
        &mut self,
        name: &str,
        args: &[Expr],
        next: usize,
    ) -> Result<usize, CodegenError> {
        let def = self
            .screens
            .get(name)
            .ok_or_else(|| error(format!("missing screen definition `{name}`")))?;
        if args.len() > def.params.len() {
            return Err(error("too many screen arguments"));
        }
        let mut bind = String::new();
        let mut locals = std::collections::HashMap::new();
        for (i, p) in def.params.iter().enumerate() {
            let arg = args
                .get(i)
                .or(p.default.as_ref())
                .ok_or_else(|| error(format!("missing screen argument {}", p.name)))?;
            let value = self.value(arg)?;
            writeln!(bind, "let _arg{i}={};", value.code).unwrap();
            locals.insert(p.name.clone(), (i, value.kind));
        }
        self.locals = locals;
        let mut result = Layout::default();
        let built = result.collect(self, &def.body);
        self.locals.clear();
        built?;
        let count = result.items.len();
        let cue = format!("{},&[{}]", rust_string(name), result.items.join(","));
        let layout = format!("{bind}let mut positions=vec![None;{count}];{}", result.code);
        Ok(self.push(Edge::Screen { cue, layout, next }))
    }

    fn coordinate(&self, pos: &ScreenPosition) -> Result<String, CodegenError> {
        match pos {
            ScreenPosition::Default => Ok("0".into()),
            ScreenPosition::Pixels(n) => Ok(n.to_string()),
            ScreenPosition::Param(name) => self.field(name)?.into_type(RustType::Int),
        }
    }
}

impl Layout {
    fn collect(&mut self, g: &Graph<'_>, body: &[ScreenElement]) -> Result<(), CodegenError> {
        for element in body {
            let (kind, content, x, y) = match element {
                ScreenElement::Add { path, xpos, ypos } => ("Image", path, xpos, ypos),
                ScreenElement::Text {
                    content,
                    xpos,
                    ypos,
                }
                | ScreenElement::TextButton {
                    label: content,
                    xpos,
                    ypos,
                    ..
                } => ("Text", content, xpos, ypos),
                ScreenElement::VStack { children }
                | ScreenElement::HBox { children }
                | ScreenElement::Frame { children } => {
                    self.collect(g, children)?;
                    continue;
                }
                ScreenElement::If {
                    branches,
                    else_body,
                } => {
                    for (i, branch) in branches.iter().enumerate() {
                        let (ScreenBranch::If { condition, body }
                        | ScreenBranch::Elif { condition, body }) = branch;
                        if i > 0 {
                            self.code.push_str("else ");
                        }
                        let condition = g.value(condition)?.boolean();
                        writeln!(self.code, "if {} {{", standalone(&condition)).unwrap();
                        self.collect(g, body)?;
                        self.code.push('}');
                    }
                    if let Some(body) = else_body {
                        self.code.push_str("else {");
                        self.collect(g, body)?;
                        self.code.push('}');
                    }
                    continue;
                }
            };
            writeln!(
                self.code,
                "positions[{}]=Some(({},{}));",
                self.items.len(),
                g.coordinate(x)?,
                g.coordinate(y)?
            )
            .unwrap();
            self.items.push(format!(
                "fabellum_runtime::render::ScreenItem::{kind}({})",
                rust_string(content)
            ));
        }
        Ok(())
    }
}
