// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Token types and the keyword table for Fabellum Script.

/// A lexical token of Fabellum Script.
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    // Statement and control-flow keywords.
    Label,
    Scene,
    Show,
    Hide,
    Image,
    Transform,
    Style,
    Table,
    Language,
    Narrator,
    Menu,
    If,
    Elif,
    Else,
    Jump,
    Call,
    Return,
    Pause,
    Overlay,
    Gallery,
    MainMenu,
    Window,
    While,
    Break,
    Continue,
    Pass,
    Let,
    With,
    At,
    Zorder,
    /// Introduces a sprite tag: `show ... as <tag>` (spec §4.3).
    As,
    Music,
    Ambient,
    Sound,
    Voice,
    Save,
    Load,
    Preload,
    Screen,
    // Literal keywords.
    True,
    False,
    Null,
    // Operators (spec §5).
    /// Arithmetic: `+`, `-`, `*`, `/`, `%`.
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    /// Assignment and compound assignment: `=`, `+=`, `-=`, `*=`, `/=`, `%=`.
    Assign,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    /// Comparison: `==`, `!=`, `<`, `<=`, `>`, `>=`.
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    /// Logical: `and`/`&&`, `or`/`||`, `not`/`!`.
    And,
    Or,
    Not,
    /// Grouping and argument lists: `(`, `)`, `,`.
    LParen,
    RParen,
    Comma,
    /// Ren'Py-compat expression prefix: `$`.
    Dollar,
    // Names and literals.
    /// An identifier: character, variable, or label name.
    Ident(String),
    /// A string literal: `"text"` or `'text'`.
    Str(String),
    /// An integer literal: `42`, `1_000`.
    Int(i64),
    /// A float literal: `3.14`, `1.0e3`.
    Float(f64),
    // Punctuation and structure.
    /// The `:` character.
    Colon,
    /// End of a logical line: `\n`.
    Newline,
    /// Start of an indented block.
    Indent,
    /// End of an indented block.
    Dedent,
    /// End of input.
    Eof,
}

impl Token {
    /// The source word of a statement keyword (`Menu` → `"menu"`), for the
    /// positions where a keyword may legally serve as a name: Ren'Py lets
    /// image and character names collide with keywords (spec §4.3a).
    /// Transition keywords (`at`, `with`), the tag keyword (`as`),
    /// expression operators (`and`, `or`, `not`), and literals
    /// (`true`, `false`, `null`) are excluded — they carry syntax, not
    /// names.
    #[must_use]
    pub fn as_name_word(&self) -> Option<&'static str> {
        match self {
            Self::Label => Some("label"),
            Self::Scene => Some("scene"),
            Self::Show => Some("show"),
            Self::Hide => Some("hide"),
            Self::Image => Some("image"),
            Self::Transform => Some("transform"),
            Self::Style => Some("style"),
            Self::Table => Some("table"),
            Self::Language => Some("language"),
            Self::Narrator => Some("narrator"),
            Self::Menu => Some("menu"),
            Self::If => Some("if"),
            Self::Elif => Some("elif"),
            Self::Else => Some("else"),
            Self::Jump => Some("jump"),
            Self::Call => Some("call"),
            Self::Return => Some("return"),
            Self::Pause => Some("pause"),
            Self::Overlay => Some("overlay"),
            Self::Gallery => Some("gallery"),
            Self::MainMenu => Some("main_menu"),
            Self::Window => Some("window"),
            Self::While => Some("while"),
            Self::Break => Some("break"),
            Self::Continue => Some("continue"),
            Self::Pass => Some("pass"),
            Self::Let => Some("let"),
            Self::Music => Some("music"),
            Self::Ambient => Some("ambient"),
            Self::Sound => Some("sound"),
            Self::Voice => Some("voice"),
            Self::Save => Some("save"),
            Self::Load => Some("load"),
            Self::Preload => Some("preload"),
            _ => None,
        }
    }

    /// Whether this token can serve as a word in a name position: an
    /// identifier, or a statement keyword accepted as a name.
    #[must_use]
    pub fn is_name(&self) -> bool {
        matches!(self, Self::Ident(_)) || self.as_name_word().is_some()
    }
}

/// Maps a bare word to its keyword [`Token`], or `None` if it is an identifier.
pub(super) fn keyword(word: &str) -> Option<Token> {
    match word {
        "label" => Some(Token::Label),
        "scene" => Some(Token::Scene),
        "show" => Some(Token::Show),
        "hide" => Some(Token::Hide),
        "image" => Some(Token::Image),
        "transform" => Some(Token::Transform),
        "style" => Some(Token::Style),
        "table" => Some(Token::Table),
        "language" => Some(Token::Language),
        "narrator" => Some(Token::Narrator),
        "menu" => Some(Token::Menu),
        "if" => Some(Token::If),
        "elif" => Some(Token::Elif),
        "else" => Some(Token::Else),
        "jump" => Some(Token::Jump),
        "call" => Some(Token::Call),
        "return" => Some(Token::Return),
        "while" => Some(Token::While),
        "break" => Some(Token::Break),
        "continue" => Some(Token::Continue),
        "pass" => Some(Token::Pass),
        "let" => Some(Token::Let),
        "with" => Some(Token::With),
        "at" => Some(Token::At),
        "zorder" => Some(Token::Zorder),
        "as" => Some(Token::As),
        "music" => Some(Token::Music),
        "ambient" => Some(Token::Ambient),
        "sound" => Some(Token::Sound),
        "voice" => Some(Token::Voice),
        "save" => Some(Token::Save),
        "load" => Some(Token::Load),
        "preload" => Some(Token::Preload),
        "screen" => Some(Token::Screen),
        "pause" => Some(Token::Pause),
        "overlay" => Some(Token::Overlay),
        "gallery" => Some(Token::Gallery),
        "main_menu" => Some(Token::MainMenu),
        "window" => Some(Token::Window),
        "and" => Some(Token::And),
        "or" => Some(Token::Or),
        "not" => Some(Token::Not),
        "true" => Some(Token::True),
        "false" => Some(Token::False),
        "null" => Some(Token::Null),
        _ => None,
    }
}
