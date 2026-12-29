// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Lexer for Fabellum Script: source text → token stream.

mod error;
mod scan;
mod tokens;

pub use error::LexError;
pub(crate) use scan::located;
pub use scan::tokenize;
pub use tokens::Token;

#[cfg(test)]
mod tests {
    use super::*;

    /// Lexes successfully or panics with a helpful message.
    fn lex(input: &str) -> Vec<Token> {
        tokenize(input).expect("unexpected lex error")
    }

    #[test]
    fn lexes_a_label_header() {
        let tokens = lex("label start:");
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
        let tokens = lex("mei \"hello\"");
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
        let tokens = lex("mei 'hi'");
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
        assert_eq!(lex("123"), vec![Token::Int(123), Token::Eof]);
    }

    #[test]
    fn lexes_an_integer_with_underscores() {
        assert_eq!(lex("1_000"), vec![Token::Int(1000), Token::Eof]);
    }

    #[test]
    fn lexes_a_float() {
        assert_eq!(lex("2.5"), vec![Token::Float(2.5), Token::Eof]);
    }

    #[test]
    fn lexes_a_float_without_a_leading_digit() {
        // Python-style `.5` shows up in Ren'Py transition calls (`Dissolve(.5)`).
        assert_eq!(lex(".5"), vec![Token::Float(0.5), Token::Eof]);
        assert_eq!(lex(".5e2"), vec![Token::Float(50.0), Token::Eof]);
    }

    #[test]
    fn skips_a_line_comment() {
        assert_eq!(lex("# a comment"), vec![Token::Eof]);
    }

    #[test]
    fn lexes_pause_keyword() {
        let tokens = lex("pause");
        assert_eq!(tokens, vec![Token::Pause, Token::Eof]);
    }

    #[test]
    fn lexes_statement_keywords() {
        let tokens = lex("scene show hide narrator menu if elif else jump call return let with at");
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
    fn lexes_preload_keyword() {
        let tokens = lex("preload");
        assert_eq!(tokens, vec![Token::Preload, Token::Eof]);
    }

    #[test]
    fn lexes_loop_keywords() {
        let tokens = lex("while break continue");
        assert_eq!(
            tokens,
            vec![Token::While, Token::Break, Token::Continue, Token::Eof]
        );
    }

    #[test]
    fn lexes_pass_keyword() {
        let tokens = lex("pass");
        assert_eq!(tokens, vec![Token::Pass, Token::Eof]);
    }

    #[test]
    fn lexes_audio_keywords() {
        let tokens = lex("music sound");
        assert_eq!(tokens, vec![Token::Music, Token::Sound, Token::Eof]);
    }

    #[test]
    fn lexes_voice_keyword() {
        let tokens = lex("voice");
        assert_eq!(tokens, vec![Token::Voice, Token::Eof]);
    }

    #[test]
    fn lexes_save_keywords() {
        let tokens = lex("save load");
        assert_eq!(tokens, vec![Token::Save, Token::Load, Token::Eof]);
    }

    #[test]
    fn lexes_image_keyword() {
        let tokens = lex("image");
        assert_eq!(tokens, vec![Token::Image, Token::Eof]);
    }

    #[test]
    fn lexes_transform_keyword() {
        let tokens = lex("transform");
        assert_eq!(tokens, vec![Token::Transform, Token::Eof]);
    }

    #[test]
    fn lexes_style_keyword() {
        let tokens = lex("style");
        assert_eq!(tokens, vec![Token::Style, Token::Eof]);
    }

    #[test]
    fn lexes_literal_keywords() {
        let tokens = lex("true false null");
        assert_eq!(
            tokens,
            vec![Token::True, Token::False, Token::Null, Token::Eof]
        );
    }

    #[test]
    fn lexes_arithmetic_operators() {
        let tokens = lex("a + b - c * d / e % f");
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
                lex(input),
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
        let tokens = lex("a == b != c < d <= e > f >= g");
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
        let tokens = lex("a and b or not c");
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
        let tokens = lex("a && b || !c");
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
        let tokens = lex("random(1, 10)");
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
        let tokens = lex("mei \"hi\"\njump end");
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
            lex("a\n"),
            vec![Token::Ident("a".to_owned()), Token::Newline, Token::Eof,]
        );
    }

    #[test]
    fn treats_crlf_as_a_single_newline() {
        assert_eq!(
            lex("a\r\nb"),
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
            lex("$ trust += 1"),
            vec![
                Token::Dollar,
                Token::Ident("trust".to_owned()),
                Token::PlusEq,
                Token::Int(1),
                Token::Eof,
            ]
        );
        assert_eq!(
            lex("$ unlock(\"gallery_art\")"),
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
        let tokens = lex("label start:\n    mei \"hi\"\njump end");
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
        let tokens = lex("menu:\n    \"a\":\n        trust += 1\n");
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
        let tokens = lex("a\n    b\n    c\nd");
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
        let tokens = lex("a\n\tb");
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
        let tokens = lex("a\n\n# c\n\nb");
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

    #[test]
    fn lexes_string_escapes() {
        let tokens = lex("\"a\\nb\\\"c\\\\d\"");
        assert_eq!(
            tokens,
            vec![Token::Str("a\nb\"c\\d".to_owned()), Token::Eof]
        );
    }

    #[test]
    fn lexes_tab_and_carriage_return_escapes() {
        let tokens = lex("\"a\\tb\\rc\"");
        assert_eq!(tokens, vec![Token::Str("a\tb\rc".to_owned()), Token::Eof]);
    }

    #[test]
    fn lexes_escaped_quote_in_single_quoted_string() {
        let tokens = lex("'it\\'s'");
        assert_eq!(tokens, vec![Token::Str("it's".to_owned()), Token::Eof]);
    }

    #[test]
    fn lexes_float_exponents() {
        assert_eq!(lex("1.0e3"), vec![Token::Float(1000.0), Token::Eof]);
        assert_eq!(lex("2.5e-2"), vec![Token::Float(0.025), Token::Eof]);
        assert_eq!(lex("1e3"), vec![Token::Float(1000.0), Token::Eof]);
        assert_eq!(lex("1.0E3"), vec![Token::Float(1000.0), Token::Eof]);
    }

    #[test]
    fn rejects_unknown_characters() {
        let error = tokenize("a @ b").unwrap_err();
        assert_eq!(error.message, "unexpected character `@`");
        assert_eq!((error.line, error.column), (1, 3));
    }

    #[test]
    fn rejects_lone_ampersand() {
        let error = tokenize("a & b").unwrap_err();
        assert_eq!(error.message, "lone `&`; expected `&&`");
        assert_eq!((error.line, error.column), (1, 3));
    }

    #[test]
    fn rejects_unterminated_string() {
        let error = tokenize("mei \"abc").unwrap_err();
        assert_eq!(error.message, "unterminated string literal");
        assert_eq!((error.line, error.column), (1, 5));
    }

    #[test]
    fn rejects_unknown_escape() {
        let error = tokenize("\"a\\qb\"").unwrap_err();
        assert_eq!(error.message, "unknown escape `\\q`");
    }

    #[test]
    fn rejects_out_of_range_integer() {
        assert!(tokenize("99999999999999999999").is_err());
    }

    #[test]
    fn rejects_mismatched_dedent() {
        let error = tokenize("label start:\n    a\n  b").unwrap_err();
        assert_eq!(
            error.message,
            "unindent does not match any outer indentation level"
        );
    }
}

#[test]
fn mixed_newlines_preserve_indentation_comments_and_locations() {
    let source =
        "# intro\rlabel start:\r\n  \r    narrator \"one\\r\" # comment\r    narrator \"two\"\n";
    let canonical = source.replace("\r\n", "\n").replace('\r', "\n");
    assert_eq!(located(source).unwrap(), located(&canonical).unwrap());
    let error = tokenize(&format!("{source}    ?")).unwrap_err();
    assert_eq!((error.line, error.column), (6, 5));
}

#[test]
fn decodes_control_escapes_inside_string_literals() {
    assert_eq!(
        tokenize(r#""\a\b\f\v\\b""#).unwrap(),
        [Token::Str("\u{7}\u{8}\u{c}\u{b}\\b".into()), Token::Eof]
    );
}
