// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Screen call sites: binding arguments to a definition's parameters and
//! mapping the `show`/`hide`/`call screen` statements that use them.

use std::collections::HashSet;

use super::defs::{Param, ScreenEntry};
use super::{closing_paren, split_args, top_level_eq};
use crate::map::mapper::Mapper;
use crate::scan::Line;
use crate::text::map_expression;

/// Binds a call's arguments to a definition's parameters, in declaration
/// order. Keyword arguments are reordered to their parameter's position;
/// unfilled slots take the parameter's default. `None` when the call cannot
/// carry the screen's parameters.
pub(in crate::map) fn bind_args(
    params: &[Param],
    args: Option<&str>,
    allowed: &HashSet<String>,
) -> Option<Vec<String>> {
    let mut slots: Vec<Option<String>> = vec![None; params.len()];
    let mut counter = 0usize;
    for arg in split_args(args.unwrap_or("")) {
        match top_level_eq(arg) {
            None => {
                if counter >= params.len() || slots[counter].is_some() {
                    return None;
                }
                slots[counter] = Some(map_expression(arg, allowed)?);
                counter += 1;
            }
            Some(eq) => {
                let name = arg[..eq].trim();
                let value = arg[eq + 1..].trim();
                let index = params.iter().position(|param| param.name == name)?;
                if slots[index].is_some() {
                    return None;
                }
                slots[index] = Some(map_expression(value, allowed)?);
            }
        }
    }
    let mut out = Vec::with_capacity(params.len());
    for (slot, param) in slots.iter().zip(params) {
        match slot {
            Some(value) => out.push(value.clone()),
            None => out.push(param.default.clone()?),
        }
    }
    Some(out)
}

/// Splits a screen statement's target into its name, the text inside its
/// argument parentheses (when present), and whatever trails them.
pub(in crate::map) fn split_screen_target(text: &str) -> Option<(&str, Option<&str>, &str)> {
    let name_end = text
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(text.len());
    let name = &text[..name_end];
    if name.is_empty() {
        return None;
    }
    let rest = text[name_end..].trim_start();
    match rest.strip_prefix('(') {
        Some(after_open) => {
            let close = closing_paren(after_open)?;
            let inner = &after_open[..close];
            let trailing = after_open[close + 1..].trim_start();
            Some((name, Some(inner), trailing))
        }
        None => Some((name, None, rest)),
    }
}

impl Mapper {
    /// Maps a `show`/`hide screen` statement against a known definition.
    pub(in crate::map) fn screen_statement(&mut self, line: &Line, keyword: &str, target: &str) {
        let Some((name, args, trailing)) = split_screen_target(target) else {
            self.warn(
                line,
                &format!("`{keyword} screen` skipped; it needs a screen name"),
            );
            return;
        };
        if !trailing.is_empty() {
            self.warn(
                line,
                &format!(
                    "`{keyword} screen {name}` skipped; transitions and extra details \
                     are not in Fabellum Script yet"
                ),
            );
            return;
        }
        let Some(entry) = self.screens.get(name).cloned() else {
            self.warn(
                line,
                &format!("`{keyword} screen {name}` skipped; no script defines that screen"),
            );
            return;
        };
        match entry {
            ScreenEntry::Defined(def) => {
                if keyword == "hide" {
                    if args.is_some() {
                        self.warn(
                            line,
                            &format!("`hide screen {name}` skipped; the arguments are not needed"),
                        );
                        return;
                    }
                    self.emit_display(line, &format!("hide screen {name}"), false);
                    return;
                }
                let mut allowed = self.declared.clone();
                allowed.insert("_return".to_string());
                match bind_args(&def.params, args, &allowed) {
                    Some(values) if values.is_empty() => {
                        self.emit_display(line, &format!("show screen {name}"), false);
                    }
                    Some(values) => self.emit_display(
                        line,
                        &format!("show screen {name}({})", values.join(", ")),
                        false,
                    ),
                    None => self.warn(
                        line,
                        &format!(
                            "`show screen {name}` skipped; the call cannot carry the \
                             screen's parameters"
                        ),
                    ),
                }
            }
            ScreenEntry::Duplicate => self.warn(
                line,
                &format!("`{keyword} screen {name}` skipped; the screen is defined more than once"),
            ),
            ScreenEntry::Unsupported => self.warn(
                line,
                &format!(
                    "`{keyword} screen {name}` skipped; its body is not in the Fabellum \
                     Script screen subset"
                ),
            ),
        }
    }
}
