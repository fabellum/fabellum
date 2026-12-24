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
    While,
    Break,
    Continue,
    Let,
    With,
    At,
    Music,
    Sound,
    Voice,
    Save,
    Load,
    Preload,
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
        "let" => Some(Token::Let),
        "with" => Some(Token::With),
        "at" => Some(Token::At),
        "music" => Some(Token::Music),
        "sound" => Some(Token::Sound),
        "voice" => Some(Token::Voice),
        "save" => Some(Token::Save),
        "load" => Some(Token::Load),
        "preload" => Some(Token::Preload),
        "pause" => Some(Token::Pause),
        "and" => Some(Token::And),
        "or" => Some(Token::Or),
        "not" => Some(Token::Not),
        "true" => Some(Token::True),
        "false" => Some(Token::False),
        "null" => Some(Token::Null),
        _ => None,
    }
}
