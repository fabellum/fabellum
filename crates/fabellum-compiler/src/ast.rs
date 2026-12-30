// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Abstract syntax tree for Fabellum Script (spec `fbl-0.1`).

mod image;
mod screen;

pub use image::{CompositeDef, CompositeLayer, CompositeLayerImage, ImageValue};
pub use screen::{ScreenAction, ScreenBranch, ScreenDef, ScreenElement, ScreenPosition};

/// A parsed `.fbl` program: top-level statements.
pub type Program = Vec<Statement>;

/// An audio file reference (spec §4.11). `Literal` is a fixed path; `Computed`
/// is a string expression evaluated at runtime from story variables. A loop
/// channel persists the resolved name of a computed track in the snapshot.
#[derive(Debug, Clone, PartialEq)]
pub enum FileRef {
    /// A fixed path written as a string literal.
    Literal(String),
    /// A string expression computed when the statement runs.
    Computed(Expr),
}

/// A single statement of a `.fbl` program.
#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    /// `label name(params):` with an indented body; `params` is empty for
    /// the plain form (spec §4.1).
    Label {
        name: String,
        params: Vec<Param>,
        body: Vec<Statement>,
    },
    /// `scene image [at variant] [with transition]`.
    Scene {
        image: String,
        at: Option<String>,
        with: Option<String>,
    },
    /// `show character [expression] [as tag] [at transform] [with transition] [zorder n]`.
    Show {
        character: String,
        /// Instance name from `as`; `None` keys the instance by `character`.
        tag: Option<String>,
        expression: Option<String>,
        transform: Option<String>,
        with: Option<String>,
        zorder: Option<i32>,
    },
    /// `hide tag [with transition]`; the name is the instance key — a tag,
    /// or the character name for untagged shows.
    Hide {
        character: String,
        with: Option<String>,
    },
    /// `preload scene <image> [at <variant>]` — warms the asset cache in the
    /// background (spec §4.3d).
    PreloadScene {
        name: String,
        variant: Option<String>,
    },
    /// `preload character <character> [<expression>]` — warms the asset cache
    /// in the background (spec §4.3d).
    PreloadCharacter {
        name: String,
        expression: Option<String>,
    },
    /// `image name [words...] = value` — an image definition registered at
    /// startup; only valid at the top level.
    Image { name: String, value: ImageValue },
    /// `transform name:` with an indented body of `property value` lines —
    /// a reusable sprite placement; only valid at the top level.
    Transform {
        name: String,
        props: Vec<(String, f64)>,
    },
    /// `style name:` with an indented body of presentation properties —
    /// a named textbox style, applied from the statement onward (spec §4.3c).
    Style {
        name: String,
        props: Vec<(String, StyleValue)>,
    },
    /// `table name:` with an indented body of `"original" = "translation"`
    /// lines — a translation table keyed by language (spec §4.14); only
    /// valid at the top level.
    Table {
        name: String,
        pairs: Vec<(String, String)>,
    },
    /// `screen name(params):` with an indented body — a named, parameterized
    /// overlay (spec §4.16); only valid at the top level.
    Screen {
        name: String,
        params: Vec<Param>,
        body: Vec<ScreenElement>,
    },
    /// `show screen name(args)` — displays a screen overlay.
    ShowScreen { name: String, args: Vec<Expr> },
    /// `hide screen name` — removes a screen overlay.
    HideScreen { name: String },
    /// `call screen name(args)` — calls a screen as a menu (spec §4.16).
    CallScreen { name: String, args: Vec<Expr> },
    /// `language "name"` — activates the translation table `name` from this
    /// statement onward (spec §4.14).
    Language { lang: String },
    /// `music "track"` starts looping background music; `music stop` stops it.
    /// The track may also be a string expression computed at runtime (spec
    /// §4.11). An optional `fadeout N` ramps the volume down over `N` seconds
    /// while stopping (or, with a track, fades the outgoing track out as the
    /// new one starts).
    Music {
        track: Option<FileRef>,
        fadein: Option<f64>,
        fadeout: Option<f64>,
    },
    /// `ambient "track"` starts a looping background-ambience channel;
    /// `ambient stop` stops it. The track may also be a string expression
    /// computed at runtime (spec §4.11). An optional `fadeout N` ramps the
    /// volume down over `N` seconds while stopping (or, with a track, fades
    /// the outgoing track out as the new one starts).
    Ambient {
        track: Option<FileRef>,
        fadein: Option<f64>,
        fadeout: Option<f64>,
    },
    /// `sound "path"` plays a one-shot sound effect. The path may also be a
    /// string expression computed at runtime (spec §4.11).
    Sound { path: FileRef },
    /// Stops all active sound effects independently of voice and loops.
    StopSound { fadeout: Option<f64> },
    /// `voice "path"` plays a one-shot voice line, typically synchronized with dialogue.
    Voice { path: String },
    /// `narrator "text"`.
    Narrator { text: String },
    /// `speaker "text"` — character dialogue.
    Say { speaker: String, text: String },
    /// `menu [label]:` — the optional label turns the menu into a loop that a
    /// choice body can `jump` back to; the optional say menuitem is
    /// `(speaker, text)` shown before the choices every time the menu
    /// displays; the optional caption is a bare string above the choices
    /// (spec §4.5).
    Menu {
        label: Option<String>,
        caption: Option<String>,
        say: Option<(String, String)>,
        choices: Vec<Choice>,
    },
    /// An `if`/`elif`/`else` chain.
    If {
        branches: Vec<Branch>,
        else_body: Option<Vec<Statement>>,
    },
    /// `jump label`.
    Jump { label: String },
    /// `call label(args)` — the arguments bind positionally to the target
    /// label's parameters (spec §4.1).
    Call { label: String, args: Vec<Expr> },
    /// `return`.
    Return,
    /// `pause [seconds]` — waits for the player to advance, showing nothing
    /// new. With a duration the wait ends on its own once the time elapses
    /// (spec §4.4b).
    Pause { seconds: Option<f64> },
    /// `overlay` — opens the save/load overlay and waits until the player
    /// closes it or requests a load or rollback (spec §4.12).
    Overlay,
    /// `gallery` — opens the CG gallery and waits until the player is done
    /// with it (spec §4.12b).
    Gallery,
    /// `main_menu on` / `main_menu off` — switches between main-menu mode
    /// (Esc asks before quitting) and in-game mode (Esc opens the overlay).
    MainMenu { on: bool },
    /// `window show` / `window hide` — controls the dialogue textbox
    /// visibility (spec §4.3a). `show` restores it, `hide` removes it; the
    /// optional transition argument is accepted and ignored (Fabellum has no
    /// textbox transition yet).
    Window { show: bool },
    /// `while condition:` with an indented body; the condition is
    /// re-evaluated before every iteration.
    While {
        condition: Expr,
        body: Vec<Statement>,
    },
    /// `break` — leaves the innermost `while` loop.
    Break,
    /// `continue` — jumps to the next iteration of the innermost `while`.
    Continue,
    /// `pass` — does nothing; exists so a block is never empty.
    Pass,
    /// `save "slot"` — checkpoint the current label and variables.
    Save { slot: String },
    /// `load "slot"` — restore a checkpoint and jump to its label.
    Load { slot: String },
    /// `let name [: type] = value`.
    Let {
        name: String,
        ty: Option<Type>,
        value: Expr,
    },
    /// `name = value`, `name += value`, and other assignment forms.
    Assign {
        name: String,
        op: AssignOp,
        value: Expr,
    },
    /// A bare expression statement, optionally prefixed with `$`.
    Expr { expr: Expr },
}

/// A value inside a `style` block (spec §4.3c): a number or a color.
#[derive(Debug, Clone, PartialEq)]
pub enum StyleValue {
    /// A numeric property: `size`, `alpha`, `yalign`.
    Number(f64),
    /// A `#rrggbb` color normalized to RGB fractions in `0.0..=1.0`:
    /// `color`, `speaker`, `background`.
    Color([f32; 3]),
}

/// One label parameter: `name = default`, where the default is optional — a
/// `call` that omits the parameter falls back to it, and a parameter without
/// a default must be passed (spec §4.1).
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    /// The parameter name, readable as a variable inside the label body.
    pub name: String,
    /// The default value, when the declaration gives one.
    pub default: Option<Expr>,
}

/// One `menu` choice: a prompt string, an optional availability condition,
/// and its indented body.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// The choice text shown to the player.
    pub prompt: String,
    /// The availability condition (`"prompt" if <expr>:`), evaluated when
    /// the menu is displayed (spec §4.5).
    pub condition: Option<Expr>,
    /// Statements executed when the choice is taken.
    pub body: Vec<Statement>,
}

/// One `if`/`elif` branch: a condition and its body.
#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    /// The branch condition.
    pub condition: Expr,
    /// Statements executed when the condition holds.
    pub body: Vec<Statement>,
}

/// A variable type annotation in `let name: type = ...`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    /// `int`
    Int,
    /// `float`
    Float,
    /// `bool`
    Bool,
    /// `string`
    Str,
    /// The singleton type `null`.
    Null,
}

/// Assignment operators: `=`, `+=`, `-=`, `*=`, `/=`, `%=`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    /// `=`
    Set,
    /// `+=`
    Add,
    /// `-=`
    Sub,
    /// `*=`
    Mul,
    /// `/=`
    Div,
    /// `%=`
    Mod,
}

/// Binary operators (spec §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `/`
    Div,
    /// `%`
    Mod,
    /// `==`
    Eq,
    /// `!=`
    NotEq,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// `and` / `&&`
    And,
    /// `or` / `||`
    Or,
}

/// Prefix operators: `not` / `!` and unary `-`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    /// `not` / `!`
    Not,
    /// Unary `-`
    Neg,
}

/// An expression (spec §5).
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// Integer literal: `42`, `-7`.
    Int(i64),
    /// Float literal: `3.14`.
    Float(f64),
    /// String literal: `"text"`.
    Str(String),
    /// Boolean literal: `true` / `false`.
    Bool(bool),
    /// The `null` literal.
    Null,
    /// A variable reference.
    Var(String),
    /// Prefix operation: `not x`, `-x`.
    Unary { op: UnaryOp, expr: Box<Expr> },
    /// Binary operation: `a + b`, `a and b`.
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// Engine-API call: `random(1, 10)`.
    Call { name: String, args: Vec<Expr> },
}
