// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Associate parser statement starts with the immutable AST before lowering
//! blocks backwards. Pointer keys are identity only and never dereferenced.

use super::{CodegenError, Statement, error, generate_at};
use crate::{analyze, lexer, parser};
use std::collections::HashMap;

/// Compile a complete source file with physical source locations.
///
/// # Errors
/// Returns diagnostics from scanning, parsing, analysis or lowering.
pub fn compile(source: &str) -> Result<String, CodegenError> {
    compile_for(source, super::Flavor::Terminal)
}

/// Compile a native story for a specific renderer.
///
/// # Errors
/// Returns diagnostics from scanning, parsing, analysis or lowering.
pub fn compile_for(source: &str, flavor: super::Flavor) -> Result<String, CodegenError> {
    let (tokens, lines) = lexer::located(source).map_err(|e| error(e.to_string()))?;
    let mut starts = Vec::new();
    let program =
        parser::parse_recording(&tokens, Some(&mut starts)).map_err(|e| error(e.to_string()))?;
    analyze::analyze(&program).map_err(|e| error(e.to_string()))?;
    let mut map = Lines::default();
    let mut input = starts.into_iter().map(|pos| lines[pos]);
    map.index(&program, &mut input)?;
    if input.next().is_some() {
        return Err(error("extra statement location"));
    }
    generate_at(&program, map, flavor)
}

#[derive(Default)]
pub(super) struct Lines(HashMap<*const Statement, usize>);

impl Lines {
    pub fn line(&self, stmt: &Statement) -> usize {
        self.0
            .get(&std::ptr::from_ref(stmt))
            .copied()
            .unwrap_or_default()
    }

    fn index(
        &mut self,
        body: &[Statement],
        lines: &mut impl Iterator<Item = usize>,
    ) -> Result<(), CodegenError> {
        for stmt in body {
            self.0.insert(
                std::ptr::from_ref(stmt),
                lines
                    .next()
                    .ok_or_else(|| error("missing statement location"))?,
            );
            match stmt {
                Statement::Label { body, .. } | Statement::While { body, .. } => {
                    self.index(body, lines)?;
                }
                Statement::If {
                    branches,
                    else_body,
                } => {
                    for branch in branches {
                        self.index(&branch.body, lines)?;
                    }
                    if let Some(body) = else_body {
                        self.index(body, lines)?;
                    }
                }
                Statement::Menu { choices, .. } => {
                    for choice in choices {
                        self.index(&choice.body, lines)?;
                    }
                }
                _ => (),
            }
        }
        Ok(())
    }
}

pub(super) fn at(e: CodegenError, line: usize) -> CodegenError {
    if line == 0 || e.message.starts_with("story.fbl:") {
        return e;
    }
    error(format!("story.fbl:{line}: {e}"))
}
