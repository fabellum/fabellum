// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Screen mapping (spec §4.16): native `screen NAME(params):` definitions
//! are collected by [`defs`], their bodies normalized by [`body`], and the
//! `show`/`hide`/`call` statements that use them mapped by [`calls`]. The
//! two modal message boxes every game shares still map onto the `menu`
//! primitive — `dialog(message, ok_action=…)` and
//! `confirm(message, yes_action, no_action)` become a menu whose caption is
//! the message and whose choices are the buttons. A `Return` action
//! continues the story (`pass`), a `Jump`/`Call` action is a transfer, and
//! anything else (a `Quit`, say) drops with a warning.

mod body;
mod calls;
mod defs;

use crate::scan::Line;
use crate::text::{find_string_span, is_label_name, normalize_string, strip_translation_wrapper};
pub(super) use calls::{bind_args, split_screen_target};
pub(super) use defs::ScreenEntry;
pub(crate) use defs::Screens;
pub(crate) use defs::literal_transfers;

use super::Mapper;

/// A `call screen` call that maps onto a menu.
pub(super) enum ScreenCall {
    /// `dialog(message, ok_action=…)`: one OK choice.
    Dialog { message: String, action: Action },
    /// `confirm(message, yes_action, no_action)`: Yes and No choices.
    Confirm {
        message: String,
        yes: Action,
        no: Action,
    },
}

/// What a button's action does when pressed.
pub(super) enum Action {
    /// `Return(…)`: the screen closes and the story continues.
    Return,
    /// `Jump("label")`: the choice jumps to a label.
    Jump(String),
    /// `Call("label")`: the choice calls a label.
    Call(String),
    /// Anything else (a `Quit`, a `MainMenu`, a dynamic target): dropped
    /// with a warning, the choice continues the story.
    Unknown,
}

/// Parses a `call screen …` line into a [`ScreenCall`], or returns the
/// warning describing why the call does not map.
pub(super) fn parse_call_screen(text: &str) -> Result<ScreenCall, String> {
    let Some((args, name)) = call_args(text) else {
        return Err("`call screen` skipped; no script defines that screen".to_string());
    };
    let args = split_args(args);
    let Some(message) = string_message(&args) else {
        return Err(format!(
            "`call screen {name}` skipped; the message is not a string literal"
        ));
    };
    if name == "dialog" {
        let action = action_of(&args, "ok_action", 1).unwrap_or(Action::Return);
        return Ok(ScreenCall::Dialog { message, action });
    }
    let missing = "`call screen confirm` skipped; the call is missing its yes/no actions";
    let yes = action_of(&args, "yes_action", 1).ok_or(missing)?;
    let no = action_of(&args, "no_action", 2).ok_or(missing)?;
    Ok(ScreenCall::Confirm { message, yes, no })
}

/// Emits the menu a [`ScreenCall`] maps onto: the message as caption, the
/// buttons as choices at four columns deeper than the call.
pub(super) fn emit_menu(mapper: &mut Mapper, line: &Line, call: &ScreenCall) {
    mapper.emit(line, "menu:");
    match call {
        ScreenCall::Dialog { message, action } => {
            mapper.emit_at(line, 4, message);
            choice(mapper, line, "\"OK\"", action, "dialog");
        }
        ScreenCall::Confirm { message, yes, no } => {
            mapper.emit_at(line, 4, message);
            choice(mapper, line, "\"Yes\"", yes, "confirm");
            choice(mapper, line, "\"No\"", no, "confirm");
        }
    }
}

/// Emits one choice and its body: `pass` for a `Return`, the transfer for a
/// `Jump`/`Call`, a warning plus `pass` for anything else.
fn choice(mapper: &mut Mapper, line: &Line, prompt: &str, action: &Action, screen: &str) {
    mapper.emit_at(line, 4, &format!("{prompt}:"));
    match action {
        Action::Return => mapper.emit_at(line, 8, "pass"),
        Action::Jump(label) => {
            mapper.record_missing(line, "jump", label);
            mapper.emit_at(line, 8, &format!("jump {label}"));
        }
        Action::Call(label) => {
            mapper.record_missing(line, "call", label);
            mapper.emit_at(line, 8, &format!("call {label}"));
        }
        Action::Unknown => {
            mapper.warn(
                line,
                &format!("`call screen {screen}` action dropped; the choice continues the story"),
            );
            mapper.emit_at(line, 8, "pass");
        }
    }
}

/// Splits `call screen <name>(<args>)` into the argument list and the screen
/// name. Returns `None` for anything else — including a screen that is not
/// `dialog` or `confirm`, and a call with content after its closing paren.
fn call_args(text: &str) -> Option<(&str, &'static str)> {
    let rest = text.strip_prefix("call screen")?.trim_start();
    let (name, args) = rest.split_once('(')?;
    let name = match name.trim() {
        "dialog" => "dialog",
        "confirm" => "confirm",
        _ => return None,
    };
    let inner = args;
    let close = closing_paren(inner)?;
    // The closing paren must end the call: trailing content means the text
    // is not the plain call this parser understands.
    if close + 1 != inner.len() {
        return None;
    }
    Some((&inner[..close], name))
}

/// Index of the `)` closing the list that opens at `text`'s first
/// character, honouring quotes, escapes, and nested delimiters; `None` when
/// the list never closes.
pub(super) fn closing_paren(text: &str) -> Option<usize> {
    let mut depth = 1i32;
    let mut quote: Option<u8> = None;
    let mut escaped = false;
    for (index, &byte) in text.as_bytes().iter().enumerate() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == open {
                quote = None;
            }
            continue;
        }
        match byte {
            b'"' | b'\'' => quote = Some(byte),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

/// Splits an argument list at its top-level commas, honouring quotes,
/// escapes, and nested delimiters. An empty list yields no arguments.
pub(super) fn split_args(args: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut escaped = false;
    let mut start = 0usize;
    for (index, &byte) in args.as_bytes().iter().enumerate() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == open {
                quote = None;
            }
            continue;
        }
        match byte {
            b'"' | b'\'' => quote = Some(byte),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                out.push(args[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    if !args[start..].trim().is_empty() {
        out.push(args[start..].trim());
    }
    out
}

/// The index of the first top-level `=` — the keyword-argument separator —
/// or `None` for a positional argument. Nested parens and string literals
/// are skipped, so `ok_action=Quit(confirm=False)` is one keyword argument.
pub(super) fn top_level_eq(arg: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut escaped = false;
    for (index, &byte) in arg.as_bytes().iter().enumerate() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == open {
                quote = None;
            }
            continue;
        }
        match byte {
            b'"' | b'\'' => quote = Some(byte),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'=' if depth == 0 => return Some(index),
            _ => {}
        }
    }
    None
}

/// True when an argument has no top-level `=` — a positional argument
/// rather than a keyword one.
fn is_positional(arg: &str) -> bool {
    top_level_eq(arg).is_none()
}

/// The value of a keyword argument (`key=value`), if the list has one.
fn kwarg<'a>(args: &[&'a str], key: &str) -> Option<&'a str> {
    args.iter().find_map(|arg| {
        let rest = arg.strip_prefix(key)?.trim_start();
        Some(rest.strip_prefix('=')?.trim())
    })
}

/// The modal message: the `message` keyword argument, or the first
/// positional one. A translation wrapper (`_(…)`) is stripped; the result
/// must be a string literal, returned in its Fabellum-safe form.
fn string_message(args: &[&str]) -> Option<String> {
    let value = kwarg(args, "message").or_else(|| positional(args).first().copied())?;
    let (inner, _) = strip_translation_wrapper(value);
    let (span, start, end) = find_string_span(&inner)?;
    (start == 0 && end == inner.len()).then(|| normalize_string(span))
}

/// The positional arguments of a call, in order.
fn positional<'a>(args: &'a [&'a str]) -> Vec<&'a str> {
    args.iter()
        .copied()
        .filter(|arg| is_positional(arg))
        .collect()
}

/// The action a parameter names: the keyword argument, or the positional
/// argument at `index`. `None` when the call names neither.
fn action_of(args: &[&str], key: &str, index: usize) -> Option<Action> {
    kwarg(args, key)
        .map(classify_action)
        .or_else(|| positional(args).get(index).copied().map(classify_action))
}

/// Classifies one action expression: `Return(…)` continues, `Jump`/`Call`
/// with a static label transfer, a list ends with its last element, and
/// anything else is unknown.
fn classify_action(value: &str) -> Action {
    let value = value.trim();
    if let Some(rest) = value.strip_prefix('[') {
        let rest = rest.trim_end();
        let rest = rest.strip_suffix(']').unwrap_or(rest);
        return split_args(rest)
            .last()
            .copied()
            .map_or(Action::Unknown, classify_action);
    }
    if is_return(value) {
        return Action::Return;
    }
    if let Some(target) = transfer_target(value, "Jump") {
        return Action::Jump(target);
    }
    if let Some(target) = transfer_target(value, "Call") {
        return Action::Call(target);
    }
    Action::Unknown
}

/// True when the expression is a bare `Return` or a `Return(…)` call — not
/// a name that merely starts with those letters.
fn is_return(value: &str) -> bool {
    let Some(rest) = value.strip_prefix("Return") else {
        return false;
    };
    let rest = rest.trim_start();
    rest.is_empty() || rest.starts_with('(')
}

/// The label a `Jump("label")` or `Call("label")` names, when the target
/// is a static string the Fabellum transfer parser accepts.
fn transfer_target(value: &str, name: &str) -> Option<String> {
    let rest = value.strip_prefix(name)?.trim_start();
    let rest = rest.strip_prefix('(')?.trim_end();
    let rest = rest.strip_suffix(')')?.trim();
    let (span, start, end) = find_string_span(rest)?;
    if start != 0 || end != rest.len() {
        return None;
    }
    let label = &span[1..span.len() - 1];
    is_label_name(label).then(|| label.to_owned())
}
