// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Parameterless Ren'Py screens whose whole interaction fits a single menu.

use std::collections::HashMap;
use std::rc::Rc;

use super::{Action, Mapper, choice, string_message, transfer_target};
use crate::scan::Line;
use crate::text::{find_string_span, is_definition_name, split_first_word};

#[derive(Default)]
pub(crate) struct Screens {
    // A duplicate or unsupported declaration makes the name ambiguous.
    definitions: HashMap<String, Option<Rc<Menu>>>,
}

#[derive(Default)]
pub(crate) struct Menu {
    caption: Option<String>,
    buttons: Vec<(String, Action)>,
}

impl Screens {
    pub(crate) fn collect<'a>(files: impl IntoIterator<Item = &'a [Line]>) -> Self {
        let mut screens = Self::default();
        for lines in files {
            for (index, line) in lines.iter().enumerate() {
                let (keyword, tail) = split_first_word(&line.text);
                if line.indent != 0 || keyword != "screen" {
                    continue;
                }
                let name = tail.split(['(', ':']).next().unwrap_or_default().trim();
                if !is_definition_name(name) {
                    continue;
                }
                let body = lines[index + 1..].iter().take_while(|line| line.indent > 0);
                let menu = tail
                    .strip_suffix(':')
                    .filter(|header| bare_name(header) == name)
                    .and_then(|_| Menu::parse(body));
                screens
                    .definitions
                    .entry(name.to_owned())
                    .and_modify(|previous| *previous = None)
                    .or_insert(menu.map(Rc::new));
            }
        }
        screens
    }

    pub(crate) fn get(&self, expression: &str) -> Option<Rc<Menu>> {
        self.definitions.get(bare_name(expression))?.clone()
    }
}

fn bare_name(expression: &str) -> &str {
    let name = expression.trim();
    name.strip_suffix("()").unwrap_or(name).trim_end()
}

impl Menu {
    fn parse<'a>(lines: impl Iterator<Item = &'a Line>) -> Option<Self> {
        let mut menu = Self::default();
        let mut previous_indent = 0;
        let mut container = true;
        for line in lines {
            if line.indent > previous_indent && !container {
                return None;
            }
            previous_indent = line.indent;
            container = false;
            let (keyword, tail) = split_first_word(&line.text);
            match keyword {
                "vbox" | "hbox" | "frame" if tail.is_empty() && line.text.ends_with(':') => {
                    container = true;
                }
                "text" if menu.caption.is_none() && menu.buttons.is_empty() => {
                    menu.caption = Some(string_message(&[tail])?);
                }
                "textbutton" => {
                    menu.buttons.push(parse_button(tail)?);
                }
                _ => return None,
            }
        }
        (!menu.buttons.is_empty()).then_some(menu)
    }

    pub(in crate::map) fn emit(&self, mapper: &mut Mapper, line: &Line) {
        mapper.emit(line, "menu:");
        if let Some(caption) = &self.caption {
            mapper.emit_at(line, 4, caption);
        }
        for (prompt, action) in &self.buttons {
            choice(mapper, line, prompt, action, "menu");
        }
    }
}

fn parse_button(text: &str) -> Option<(String, Action)> {
    let (_, _, end) = find_string_span(text)?;
    let suffix = text[end..].trim_start();
    let rest = suffix.strip_prefix(')').unwrap_or(suffix).trim_start();
    let (keyword, value) = split_first_word(rest);
    if keyword != "action" {
        return None;
    }
    let prompt = text.strip_suffix(rest)?.trim_end();
    Some((string_message(&[prompt])?, button_action(value)?))
}

fn button_action(value: &str) -> Option<Action> {
    if value == "Return()" {
        return Some(Action::Return);
    }
    if let Some(target) = transfer_target(value, "Jump").filter(|s| is_definition_name(s)) {
        return Some(Action::Jump(target));
    }
    transfer_target(value, "Call")
        .filter(|s| is_definition_name(s))
        .map(Action::Call)
}
