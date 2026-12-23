// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Lexer for Fabellum Script: source text → token stream.

use std::iter::Peekable;
use std::str::Chars;

/// A lexical token of Fabellum Script.
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    // Statement and control-flow keywords.
    Label,
    Scene,
    Show,
    Hide,
    Narrator,
    Menu,
    If,
    Elif,
    Else,
    Jump,
    Call,
    Return,
    Let,
    With,
    At,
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
    /// A float literal: `3.14`.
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

/// Tokenizes Fabellum Script source into a stream of [`Token`]s.
#[must_use]
pub fn tokenize(input: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();
    let mut indent_stack = vec![0usize];
    let mut at_line_start = true;
    let mut line_indent = 0usize;

    while let Some(&c) = chars.peek() {
        if at_line_start {
            if c == ' ' || c == '\t' {
                line_indent += if c == '\t' { 4 } else { 1 };
                chars.next();
                continue;
            }
            if c == '\n' || c == '\r' {
                chars.next();
                if c == '\n' {
                    line_indent = 0;
                }
                continue;
            }
            if c == '#' {
                skip_comment(&mut chars);
                continue;
            }
            resolve_indent(line_indent, &mut indent_stack, &mut tokens);
            at_line_start = false;
        }
        match c {
            ' ' | '\t' | '\r' => {
                chars.next();
            }
            '\n' => {
                chars.next();
                tokens.push(Token::Newline);
                at_line_start = true;
                line_indent = 0;
            }
            '#' => {
                skip_comment(&mut chars);
            }
            ':' => {
                chars.next();
                tokens.push(Token::Colon);
            }
            quote @ ('"' | '\'') => push_string(&mut chars, &mut tokens, quote),
            _ if c.is_ascii_digit() => push_number(&mut chars, &mut tokens),
            _ if c.is_alphabetic() || c == '_' => push_word(&mut chars, &mut tokens),
            '+' => push_operator(&mut chars, &mut tokens, Token::Plus, Token::PlusEq),
            '-' => push_operator(&mut chars, &mut tokens, Token::Minus, Token::MinusEq),
            '*' => push_operator(&mut chars, &mut tokens, Token::Star, Token::StarEq),
            '/' => push_operator(&mut chars, &mut tokens, Token::Slash, Token::SlashEq),
            '%' => push_operator(&mut chars, &mut tokens, Token::Percent, Token::PercentEq),
            '=' => push_operator(&mut chars, &mut tokens, Token::Assign, Token::EqEq),
            '<' => push_operator(&mut chars, &mut tokens, Token::Lt, Token::Le),
            '>' => push_operator(&mut chars, &mut tokens, Token::Gt, Token::Ge),
            '!' => push_operator(&mut chars, &mut tokens, Token::Not, Token::NotEq),
            '&' | '|' => {
                chars.next();
                if chars.peek() == Some(&c) {
                    chars.next();
                    tokens.push(if c == '&' { Token::And } else { Token::Or });
                }
            }
            '(' => {
                chars.next();
                tokens.push(Token::LParen);
            }
            ')' => {
                chars.next();
                tokens.push(Token::RParen);
            }
            ',' => {
                chars.next();
                tokens.push(Token::Comma);
            }
            '$' => {
                chars.next();
                tokens.push(Token::Dollar);
            }
            _ => {
                chars.next();
            }
        }
    }

    while indent_stack.len() > 1 {
        indent_stack.pop();
        tokens.push(Token::Dedent);
    }
    tokens.push(Token::Eof);
    tokens
}

/// Maps a bare word to its keyword [`Token`], or `None` if it is an identifier.
fn keyword(word: &str) -> Option<Token> {
    match word {
        "label" => Some(Token::Label),
        "scene" => Some(Token::Scene),
        "show" => Some(Token::Show),
        "hide" => Some(Token::Hide),
        "narrator" => Some(Token::Narrator),
        "menu" => Some(Token::Menu),
        "if" => Some(Token::If),
        "elif" => Some(Token::Elif),
        "else" => Some(Token::Else),
        "jump" => Some(Token::Jump),
        "call" => Some(Token::Call),
        "return" => Some(Token::Return),
        "let" => Some(Token::Let),
        "with" => Some(Token::With),
        "at" => Some(Token::At),
        "and" => Some(Token::And),
        "or" => Some(Token::Or),
        "not" => Some(Token::Not),
        "true" => Some(Token::True),
        "false" => Some(Token::False),
        "null" => Some(Token::Null),
        _ => None,
    }
}

/// Consumes an operator character plus an optional `=` suffix and pushes the
/// corresponding token: `single` without the suffix, `compound` with it.
fn push_operator(
    chars: &mut Peekable<Chars<'_>>,
    tokens: &mut Vec<Token>,
    single: Token,
    compound: Token,
) {
    chars.next();
    if chars.peek() == Some(&'=') {
        chars.next();
        tokens.push(compound);
    } else {
        tokens.push(single);
    }
}

/// Consumes a quoted string literal, including both quotes, and pushes `Str`.
fn push_string(chars: &mut Peekable<Chars<'_>>, tokens: &mut Vec<Token>, quote: char) {
    chars.next();
    let mut text = String::new();
    while let Some(&ch) = chars.peek() {
        if ch == quote {
            chars.next();
            break;
        }
        text.push(ch);
        chars.next();
    }
    tokens.push(Token::Str(text));
}

/// Consumes an integer or float literal, `_` allowed as a digit separator,
/// and pushes `Int` or `Float`.
fn push_number(chars: &mut Peekable<Chars<'_>>, tokens: &mut Vec<Token>) {
    let mut digits = String::new();
    let mut is_float = false;
    while let Some(&ch) = chars.peek() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            chars.next();
        } else if ch == '_' {
            chars.next();
        } else if ch == '.' && !is_float {
            digits.push('.');
            is_float = true;
            chars.next();
        } else {
            break;
        }
    }
    if is_float {
        tokens.push(Token::Float(digits.parse().unwrap_or(0.0)));
    } else {
        tokens.push(Token::Int(digits.parse().unwrap_or(0)));
    }
}

/// Skips a `#` comment up to, but not including, the newline or end of input.
fn skip_comment(chars: &mut Peekable<Chars<'_>>) {
    while let Some(&ch) = chars.peek() {
        if ch == '\n' {
            break;
        }
        chars.next();
    }
}

/// Emits [`Token::Indent`] / [`Token::Dedent`] tokens that bring the indent
/// stack to `width`. Mismatched indentation is handled leniently for now;
/// a later error cycle will reject it.
fn resolve_indent(width: usize, stack: &mut Vec<usize>, tokens: &mut Vec<Token>) {
    while stack.len() > 1 && stack.last().is_some_and(|&top| top > width) {
        stack.pop();
        tokens.push(Token::Dedent);
    }
    if stack.last().is_some_and(|&top| top < width) {
        stack.push(width);
        tokens.push(Token::Indent);
    }
}

/// Consumes a bare word and pushes its keyword token or an `Ident`.
fn push_word(chars: &mut Peekable<Chars<'_>>, tokens: &mut Vec<Token>) {
    let mut word = String::new();
    while let Some(&ch) = chars.peek() {
        if ch.is_alphanumeric() || ch == '_' {
            word.push(ch);
            chars.next();
        } else {
            break;
        }
    }
    match keyword(&word) {
        Some(token) => tokens.push(token),
        None => tokens.push(Token::Ident(word)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexes_a_label_header() {
        let tokens = tokenize("label start:");
        assert_eq!(
            tokens,
            vec![
                Token::Label,
                Token::Ident("start".to_owned()),
                Token::Colon,
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_a_double_quoted_string() {
        let tokens = tokenize("mei \"hello\"");
        assert_eq!(
            tokens,
            vec![
                Token::Ident("mei".to_owned()),
                Token::Str("hello".to_owned()),
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_a_single_quoted_string() {
        let tokens = tokenize("mei 'hi'");
        assert_eq!(
            tokens,
            vec![
                Token::Ident("mei".to_owned()),
                Token::Str("hi".to_owned()),
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_an_integer() {
        assert_eq!(tokenize("123"), vec![Token::Int(123), Token::Eof]);
    }

    #[test]
    fn lexes_an_integer_with_underscores() {
        assert_eq!(tokenize("1_000"), vec![Token::Int(1000), Token::Eof]);
    }

    #[test]
    fn lexes_a_float() {
        assert_eq!(tokenize("2.5"), vec![Token::Float(2.5), Token::Eof]);
    }

    #[test]
    fn skips_a_line_comment() {
        assert_eq!(tokenize("# a comment"), vec![Token::Eof]);
    }

    #[test]
    fn lexes_statement_keywords() {
        let tokens =
            tokenize("scene show hide narrator menu if elif else jump call return let with at");
        assert_eq!(
            tokens,
            vec![
                Token::Scene,
                Token::Show,
                Token::Hide,
                Token::Narrator,
                Token::Menu,
                Token::If,
                Token::Elif,
                Token::Else,
                Token::Jump,
                Token::Call,
                Token::Return,
                Token::Let,
                Token::With,
                Token::At,
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_literal_keywords() {
        let tokens = tokenize("true false null");
        assert_eq!(
            tokens,
            vec![Token::True, Token::False, Token::Null, Token::Eof]
        );
    }

    #[test]
    fn lexes_arithmetic_operators() {
        let tokens = tokenize("a + b - c * d / e % f");
        assert_eq!(
            tokens,
            vec![
                Token::Ident("a".to_owned()),
                Token::Plus,
                Token::Ident("b".to_owned()),
                Token::Minus,
                Token::Ident("c".to_owned()),
                Token::Star,
                Token::Ident("d".to_owned()),
                Token::Slash,
                Token::Ident("e".to_owned()),
                Token::Percent,
                Token::Ident("f".to_owned()),
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_assignment_operators() {
        let cases = [
            ("a = 1", Token::Assign),
            ("a += 1", Token::PlusEq),
            ("a -= 1", Token::MinusEq),
            ("a *= 1", Token::StarEq),
            ("a /= 1", Token::SlashEq),
            ("a %= 1", Token::PercentEq),
        ];
        for (input, expected) in cases {
            assert_eq!(
                tokenize(input),
                vec![
                    Token::Ident("a".to_owned()),
                    expected,
                    Token::Int(1),
                    Token::Eof,
                ],
                "input: {input}"
            );
        }
    }

    #[test]
    fn lexes_comparison_operators() {
        let tokens = tokenize("a == b != c < d <= e > f >= g");
        assert_eq!(
            tokens,
            vec![
                Token::Ident("a".to_owned()),
                Token::EqEq,
                Token::Ident("b".to_owned()),
                Token::NotEq,
                Token::Ident("c".to_owned()),
                Token::Lt,
                Token::Ident("d".to_owned()),
                Token::Le,
                Token::Ident("e".to_owned()),
                Token::Gt,
                Token::Ident("f".to_owned()),
                Token::Ge,
                Token::Ident("g".to_owned()),
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_logical_keywords() {
        let tokens = tokenize("a and b or not c");
        assert_eq!(
            tokens,
            vec![
                Token::Ident("a".to_owned()),
                Token::And,
                Token::Ident("b".to_owned()),
                Token::Or,
                Token::Not,
                Token::Ident("c".to_owned()),
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_logical_aliases() {
        let tokens = tokenize("a && b || !c");
        assert_eq!(
            tokens,
            vec![
                Token::Ident("a".to_owned()),
                Token::And,
                Token::Ident("b".to_owned()),
                Token::Or,
                Token::Not,
                Token::Ident("c".to_owned()),
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_a_call() {
        let tokens = tokenize("random(1, 10)");
        assert_eq!(
            tokens,
            vec![
                Token::Ident("random".to_owned()),
                Token::LParen,
                Token::Int(1),
                Token::Comma,
                Token::Int(10),
                Token::RParen,
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_newlines_between_statements() {
        let tokens = tokenize("mei \"hi\"\njump end");
        assert_eq!(
            tokens,
            vec![
                Token::Ident("mei".to_owned()),
                Token::Str("hi".to_owned()),
                Token::Newline,
                Token::Jump,
                Token::Ident("end".to_owned()),
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_a_trailing_newline() {
        assert_eq!(
            tokenize("a\n"),
            vec![Token::Ident("a".to_owned()), Token::Newline, Token::Eof,]
        );
    }

    #[test]
    fn treats_crlf_as_a_single_newline() {
        assert_eq!(
            tokenize("a\r\nb"),
            vec![
                Token::Ident("a".to_owned()),
                Token::Newline,
                Token::Ident("b".to_owned()),
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_dollar_expression_sugar() {
        assert_eq!(
            tokenize("$ trust += 1"),
            vec![
                Token::Dollar,
                Token::Ident("trust".to_owned()),
                Token::PlusEq,
                Token::Int(1),
                Token::Eof,
            ]
        );
        assert_eq!(
            tokenize("$ unlock(\"gallery_art\")"),
            vec![
                Token::Dollar,
                Token::Ident("unlock".to_owned()),
                Token::LParen,
                Token::Str("gallery_art".to_owned()),
                Token::RParen,
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_indent_and_dedent() {
        let tokens = tokenize("label start:\n    mei \"hi\"\njump end");
        assert_eq!(
            tokens,
            vec![
                Token::Label,
                Token::Ident("start".to_owned()),
                Token::Colon,
                Token::Newline,
                Token::Indent,
                Token::Ident("mei".to_owned()),
                Token::Str("hi".to_owned()),
                Token::Newline,
                Token::Dedent,
                Token::Jump,
                Token::Ident("end".to_owned()),
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_nested_blocks_with_closing_dedents() {
        let tokens = tokenize("menu:\n    \"a\":\n        trust += 1\n");
        assert_eq!(
            tokens,
            vec![
                Token::Menu,
                Token::Colon,
                Token::Newline,
                Token::Indent,
                Token::Str("a".to_owned()),
                Token::Colon,
                Token::Newline,
                Token::Indent,
                Token::Ident("trust".to_owned()),
                Token::PlusEq,
                Token::Int(1),
                Token::Newline,
                Token::Dedent,
                Token::Dedent,
                Token::Eof,
            ]
        );
    }

    #[test]
    fn keeps_same_level_lines_flat() {
        let tokens = tokenize("a\n    b\n    c\nd");
        assert_eq!(
            tokens,
            vec![
                Token::Ident("a".to_owned()),
                Token::Newline,
                Token::Indent,
                Token::Ident("b".to_owned()),
                Token::Newline,
                Token::Ident("c".to_owned()),
                Token::Newline,
                Token::Dedent,
                Token::Ident("d".to_owned()),
                Token::Eof,
            ]
        );
    }

    #[test]
    fn counts_a_tab_as_four_columns() {
        let tokens = tokenize("a\n\tb");
        assert_eq!(
            tokens,
            vec![
                Token::Ident("a".to_owned()),
                Token::Newline,
                Token::Indent,
                Token::Ident("b".to_owned()),
                Token::Dedent,
                Token::Eof,
            ]
        );
    }

    #[test]
    fn suppresses_newlines_on_blank_and_comment_lines() {
        let tokens = tokenize("a\n\n# c\n\nb");
        assert_eq!(
            tokens,
            vec![
                Token::Ident("a".to_owned()),
                Token::Newline,
                Token::Ident("b".to_owned()),
                Token::Eof,
            ]
        );
    }
}
