// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Native screen definitions (spec §4.16): `screen NAME(params):` blocks
//! collected from every script, normalized to Fabellum Script text. A name
//! defined more than once is `Duplicate`; a definition whose body holds an
//! element outside the subset is `Unsupported`. Both warn and never hoist.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::body;
use super::body::quoted_label;
use crate::map::mapper::Mapper;
use crate::scan::Line;
use crate::text::{is_definition_name, is_label_name, map_expression, split_first_word};

/// What a screen name resolves to.
#[derive(Clone)]
pub(in crate::map) enum ScreenEntry {
    /// A definition the import maps: its normalized text and parameters.
    Defined(Rc<ScreenDef>),
    /// The name is defined more than once; no definition is mapped.
    Duplicate,
    /// The definition's body holds an element outside the screen subset.
    Unsupported,
}

/// A normalized screen definition.
pub(in crate::map) struct ScreenDef {
    /// The complete normalized definition: header plus body lines.
    pub(in crate::map) text: String,
    /// The definition's parameters, in declaration order.
    pub(in crate::map) params: Vec<Param>,
}

/// One screen parameter: `name` or `name=default`.
pub(in crate::map) struct Param {
    pub(in crate::map) name: String,
    /// The mapped default literal, when the definition gives one.
    pub(in crate::map) default: Option<String>,
}

/// The screen definitions of a script or project, by name.
#[derive(Default)]
pub(crate) struct Screens {
    definitions: HashMap<String, ScreenEntry>,
}

impl Screens {
    /// Collects the screen definitions of every script. `known` carries the
    /// names the scripts introduce with `define`/`default` — a screen body
    /// may read them.
    pub(crate) fn collect<'a>(
        files: impl IntoIterator<Item = &'a [Line]>,
        known: &HashSet<String>,
    ) -> Self {
        let mut definitions = HashMap::new();
        for lines in files {
            let mut index = 0;
            while index < lines.len() {
                let line = &lines[index];
                let Some(tail) = screen_header_tail(&line.text, line.indent) else {
                    index += 1;
                    continue;
                };
                let Some((name, params)) = parse_header(tail) else {
                    index += 1;
                    continue;
                };
                // The body: every line deeper than the header.
                let mut end = index + 1;
                while end < lines.len() && lines[end].indent > line.indent {
                    end += 1;
                }
                let mut allowed = known.clone();
                allowed.extend(params.iter().map(|param| param.name.clone()));
                allowed.insert("_return".to_string());
                let entry = match body::parse_body(&lines[index + 1..end], &allowed) {
                    Some(body) => ScreenEntry::Defined(Rc::new(ScreenDef {
                        text: definition_text(&name, &params, &body),
                        params,
                    })),
                    None => ScreenEntry::Unsupported,
                };
                // A later definition of the same name makes the name
                // ambiguous: both sites then see `Duplicate`.
                definitions
                    .entry(name)
                    .and_modify(|slot| *slot = ScreenEntry::Duplicate)
                    .or_insert(entry);
                index = end;
            }
        }
        Self { definitions }
    }

    pub(in crate::map) fn get(&self, name: &str) -> Option<&ScreenEntry> {
        self.definitions.get(name)
    }
}

impl Mapper {
    /// Maps a top-level `screen` definition: hoists its normalized text or
    /// warns and skips the body.
    pub(in crate::map) fn screen(&mut self, line: &Line) {
        let Some(tail) = screen_header_tail(&line.text, line.indent) else {
            self.skip_config(line, "screen");
            return;
        };
        let Some((name, _)) = parse_header(tail) else {
            self.skip_config(line, "screen");
            return;
        };
        match self.screens.get(&name).cloned() {
            Some(ScreenEntry::Defined(def)) => {
                self.screen_defs.push(def.text.clone());
                self.skip_from = Some(line.indent);
            }
            Some(ScreenEntry::Duplicate) => {
                self.warn_at(
                    line.number,
                    &format!("`screen {name}` is defined more than once; none is mapped"),
                );
                self.skip_from = Some(line.indent);
            }
            Some(ScreenEntry::Unsupported) => {
                self.warn_at(
                    line.number,
                    &format!(
                        "`screen {name}` skipped; its body is not in the Fabellum \
                         Script screen subset"
                    ),
                );
                self.skip_from = Some(line.indent);
            }
            None => self.skip_config(line, "screen"),
        }
    }
}

/// Collects the literal `Jump`/`Call` targets a definition names, so the
/// assembler can stub labels no script defines. A dynamic target
/// (`Jump(name)`) names no literal: the compiler resolves it at runtime, and
/// the next quoted string in the text belongs to some other element.
pub(crate) fn literal_transfers(defs: &[String]) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for def in defs {
        for (needle, keyword) in [("Jump(", "jump"), ("Call(", "call")] {
            let mut rest = def.as_str();
            while let Some(at) = rest.find(needle) {
                rest = &rest[at + needle.len()..];
                // The literal must open the argument list; otherwise this
                // occurrence is dynamic and carries no target to stub.
                if !rest.starts_with(['"', '\'']) {
                    continue;
                }
                let Some(label) = quoted_label(rest) else {
                    break;
                };
                if is_label_name(label) {
                    out.push((keyword, label.to_owned()));
                }
            }
        }
    }
    out
}

/// Assembles the definition text: the rendered header plus the canonical
/// body lines.
fn definition_text(name: &str, params: &[Param], body: &[String]) -> String {
    let header = render_header(name, params);
    if body.is_empty() {
        header
    } else {
        format!("{header}\n{}", body.join("\n"))
    }
}

/// Renders the canonical header; the parameter list always keeps its
/// parentheses (empty when the definition takes no parameters).
fn render_header(name: &str, params: &[Param]) -> String {
    let rendered: Vec<String> = params
        .iter()
        .map(|param| match &param.default {
            Some(default) => format!("{}={}", param.name, default),
            None => param.name.clone(),
        })
        .collect();
    format!("screen {name}({}):", rendered.join(", "))
}

/// The text after a `screen` (or `init … screen`) header word, when the line
/// is a top-level definition header ending in ':'.
fn screen_header_tail(text: &str, indent: usize) -> Option<&str> {
    if indent != 0 {
        return None;
    }
    let (head, rest) = split_first_word(text);
    let tail = match head {
        "screen" => rest,
        "init" => after_priority_keyword(rest, "screen")?,
        _ => return None,
    };
    tail.ends_with(':').then_some(tail)
}

/// Skips an `init` priority number and requires the keyword that follows.
/// The word's trailing `:` or `=` is ignored, so `init screen:` works.
fn after_priority_keyword<'a>(rest: &'a str, keyword: &str) -> Option<&'a str> {
    let mut rest = rest.trim_start();
    loop {
        let word = rest.split_whitespace().next()?;
        let bare = word.trim_end_matches([':', '=']);
        let after = rest.split_once(word)?.1.trim_start();
        let priority = bare.chars().all(|c| c.is_ascii_digit() || c == '-');
        if priority {
            rest = after;
            continue;
        }
        return (bare == keyword).then_some(after);
    }
}

/// Parses a definition header (`NAME` or `NAME(params)`) into its name and
/// parameters.
fn parse_header(tail: &str) -> Option<(String, Vec<Param>)> {
    let tail = tail.strip_suffix(':')?;
    let (name, params) = match tail.split_once('(') {
        Some((head, rest)) => {
            let head = head.trim();
            let params = parse_params(rest.strip_suffix(')')?)?;
            (head, params)
        }
        None => (tail.trim(), Vec::new()),
    };
    if name.is_empty() || !is_definition_name(name) {
        return None;
    }
    Some((name.to_owned(), params))
}

/// Parses a parameter list into names and mapped defaults.
fn parse_params(args: &str) -> Option<Vec<Param>> {
    let mut out = Vec::new();
    for arg in super::split_args(args) {
        let (name, default) = match super::top_level_eq(arg) {
            Some(eq) => {
                let name = arg[..eq].trim();
                let default = map_expression(arg[eq + 1..].trim(), &HashSet::new())?;
                (name, Some(default))
            }
            None => (arg, None),
        };
        if name.is_empty() || !is_definition_name(name) {
            return None;
        }
        out.push(Param {
            name: name.to_owned(),
            default,
        });
    }
    Some(out)
}
