// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Screen system AST types (spec §4.16).

use super::{Expr, Param};

/// A screen definition with name, parameters, and body.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenDef {
    /// The screen name.
    pub name: String,
    /// The screen parameters.
    pub params: Vec<Param>,
    /// The screen body elements.
    pub body: Vec<ScreenElement>,
}

/// A screen element in the screen body tree.
#[derive(Debug, Clone, PartialEq)]
pub enum ScreenElement {
    /// `add "image.png" [xpos N] [ypos N]` — displays an image.
    Add {
        path: String,
        xpos: ScreenPosition,
        ypos: ScreenPosition,
    },
    /// `text "content" [xpos N] [ypos N]` — displays text.
    Text {
        content: String,
        xpos: ScreenPosition,
        ypos: ScreenPosition,
    },
    /// `textbutton "label" [xpos N] [ypos N] action <action>` — displays a clickable button.
    TextButton {
        label: String,
        xpos: ScreenPosition,
        ypos: ScreenPosition,
        action: ScreenAction,
    },
    /// `vbox:` — vertical box container.
    VStack { children: Vec<ScreenElement> },
    /// `hbox:` — horizontal box container.
    HBox { children: Vec<ScreenElement> },
    /// `frame:` — frame container.
    Frame { children: Vec<ScreenElement> },
    /// `if <expr>:` — conditional element.
    If {
        branches: Vec<ScreenBranch>,
        else_body: Option<Vec<ScreenElement>>,
    },
}

/// A branch in a screen conditional.
#[derive(Debug, Clone, PartialEq)]
pub enum ScreenBranch {
    /// `if <expr>:` branch.
    If {
        condition: Expr,
        body: Vec<ScreenElement>,
    },
    /// `elif <expr>:` branch.
    Elif {
        condition: Expr,
        body: Vec<ScreenElement>,
    },
}

/// Position for a screen element: either a fixed pixel coordinate or a parameter name.
#[derive(Debug, Clone, PartialEq)]
pub enum ScreenPosition {
    /// Fixed pixel coordinate.
    Pixels(i32),
    /// Parameter name (evaluated at call time).
    Param(String),
    /// Not specified (default 0).
    Default,
}

/// An action that can be triggered by a screen element.
#[derive(Debug, Clone, PartialEq)]
pub enum ScreenAction {
    /// `Return()` or `Return(<expr>)` — stores a value in `_return` and continues.
    Return(Option<Expr>),
    /// `Jump(<expr>)` — jumps to a label.
    Jump(Expr),
    /// `Call(<expr>)` — calls a label.
    Call(Expr),
}
