// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Line scanning: significant lines with indentation and 1-based numbers.

use crate::Diagnostic;

/// One significant line of a Ren'Py script.
pub(super) struct Line {
    /// 1-based position in the source.
    pub number: usize,
    /// Indentation in columns; a tab counts as 4.
    pub indent: usize,
    /// The line without leading or trailing whitespace.
    pub text: String,
}

pub(super) fn starts_label(text: &str) -> bool {
    text.ends_with(':') && crate::text::split_first_word(text).0 == "label"
}

/// Splits `source` into significant lines: blank and comment-only lines are
/// dropped, inline comments are cut, and a tab in the indentation counts as
/// 4 columns.
///
/// A line ending in `\` outside strings continues onto the next significant
/// line (Ren'Py's lexer skips the backslash-newline pair); blank and
/// comment-only lines in between are skipped, and the joined line keeps the
/// first line's number and indentation.
///
/// Triple-quoted Ren'Py strings (`"""…"""`, `'''…'''`) may span lines; they
/// are joined into one logical line and rewritten as a single-line fbl
/// string with `\n` escapes.
pub(super) fn scan(source: &str) -> Result<Vec<Line>, Diagnostic> {
    let mut lines = Vec::new();
    let mut open: Option<Multiline> = None;
    let mut pending: Option<Pending> = None;
    for (index, raw) in source.lines().enumerate() {
        // A UTF-8 BOM (U+FEFF) prefixes many Windows-authored `.rpy` files;
        // it is not whitespace, so without stripping it a leading comment or
        // statement is misread as an unsupported line.
        let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
        let trimmed = raw.trim_start();
        let indent = raw[..raw.len() - trimmed.len()]
            .chars()
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum();
        let text = trimmed.trim_end();
        if open.is_some() {
            // Continuation lines keep their leading whitespace: inside a
            // triple-quoted string it is verbatim content, Ren'Py-faithful.
            open.as_mut().expect("checked above").absorb(raw.trim_end());
            if open.as_ref().expect("checked above").closed {
                let multiline = open.take().expect("closed above");
                lines.push(Line {
                    number: multiline.number,
                    indent: multiline.indent,
                    text: multiline.finish(),
                });
            }
            continue;
        }
        let (text, opened, continued) = normalize(text);
        if let Some((quote, content)) = opened {
            // A pending continuation before an opening triple becomes the
            // string's prefix (`mei \` + `"""abc` is one say statement).
            let (number, indent, prefix) = match pending.take() {
                Some(p) => (p.number, p.indent, join(&p.text, &text)),
                None => (index + 1, indent, text),
            };
            open = Some(Multiline {
                number,
                indent,
                prefix,
                quote,
                content,
                suffix: String::new(),
                closed: false,
            });
            continue;
        }
        if text.is_empty() {
            // A blank or comment-only line keeps a pending continuation
            // alive, as Ren'Py's lexer skips them between continued lines.
            continue;
        }
        if let Some(first) = &pending
            && indent <= first.indent
            && starts_label(&text)
        {
            return Err(Diagnostic {
                file: None,
                line: first.number,
                message: "unterminated line continuation before label".into(),
            });
        }
        if continued {
            let head = text
                .strip_suffix('\\')
                .expect("a continued line ends in a backslash")
                .trim_end();
            pending = Some(match pending.take() {
                Some(p) => Pending {
                    number: p.number,
                    indent: p.indent,
                    text: join(&p.text, head),
                },
                None => Pending {
                    number: index + 1,
                    indent,
                    text: head.to_string(),
                },
            });
            continue;
        }
        lines.push(match pending.take() {
            Some(p) => Line {
                number: p.number,
                indent: p.indent,
                text: join(&p.text, &text),
            },
            None => Line {
                number: index + 1,
                indent,
                text,
            },
        });
    }
    if let Some(multiline) = open {
        return Err(Diagnostic {
            file: None,
            line: multiline.number,
            message: "unterminated triple-quoted string".into(),
        });
    }
    if let Some(pending) = pending {
        return Err(Diagnostic {
            file: None,
            line: pending.number,
            message: "unterminated line continuation".into(),
        });
    }
    Ok(lines)
}

/// A line ended with a `\` continuation: its text (backslash stripped) waits
/// to be joined with the next significant line.
struct Pending {
    number: usize,
    indent: usize,
    text: String,
}

/// Joins continuation halves with a single space; an empty head (a line that
/// held nothing but `\`) contributes nothing.
fn join(head: &str, tail: &str) -> String {
    if head.is_empty() {
        tail.to_string()
    } else {
        format!("{head} {tail}")
    }
}

/// A triple-quoted string left open at the end of a physical line: the text
/// before the opening run, the quote character, and the content collected
/// so far (real newlines included).
struct Multiline {
    number: usize,
    indent: usize,
    prefix: String,
    quote: char,
    content: String,
    /// Text after the closing run, filled in when the string closes.
    suffix: String,
    closed: bool,
}

impl Multiline {
    /// Appends one physical line to the string content; a line holding the
    /// closing run ends the string, and whatever follows it becomes the
    /// suffix.
    fn absorb(&mut self, line: &str) {
        self.content.push('\n');
        if let Some(close) = find_close(line, self.quote) {
            self.content.push_str(&line[..close]);
            self.suffix = line[close + 3..].to_string();
            self.closed = true;
        } else {
            self.content.push_str(line);
        }
    }

    /// The joined logical line: the prefix, the content as a single-line fbl
    /// string, then the normalized suffix.
    fn finish(&self) -> String {
        let (suffix, _, _) = normalize(&self.suffix);
        format!(
            "{}\"{}\"{}",
            self.prefix,
            escape_content(&self.content),
            suffix
        )
    }
}

/// Byte index of the closing `"""`/`'''` run in `line`, honouring backslash
/// escapes, or `None` when the run is not on this line.
fn find_close(line: &str, quote: char) -> Option<usize> {
    let triple = triple_run(quote);
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if line[index..].starts_with(triple) {
            return Some(index);
        }
    }
    None
}

/// The three-character run that opens or closes a triple-quoted string.
fn triple_run(quote: char) -> &'static str {
    if quote == '"' { "\"\"\"" } else { "'''" }
}

/// Content of a triple-quoted string as an fbl string body: real newlines
/// become `\n` escapes and `"` becomes `\"`. Backslashes are kept verbatim —
/// Ren'Py and fbl share the `\"`, `\\`, `\n`, `\'` escapes, so the common
/// cases round-trip unchanged.
fn escape_content(content: &str) -> String {
    let mut out = String::with_capacity(content.len());
    for ch in content.chars() {
        match ch {
            '\n' => out.push_str("\\n"),
            '"' => out.push_str("\\\""),
            _ => out.push(ch),
        }
    }
    out
}

/// Normalizes one physical line: cuts the inline comment (string-aware) and
/// rewrites every complete triple-quoted string as a single-line fbl string.
/// Returns the new text, the quote character and content collected so far
/// when a triple-quoted string is left open at the end, and whether the line
/// ends in a `\` line-continuation backslash written outside any string.
fn normalize(text: &str) -> (String, Option<(char, String)>, bool) {
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    // `None` outside strings; `Some(q)` inside a `'…'`/`"…"` string;
    // `Some((q, content))` inside an open triple-quoted string.
    let mut quote: Option<char> = None;
    let mut triple: Option<(char, String)> = None;
    // True when the last character written to `out` was a plain `\` outside
    // any string: a line-continuation backslash.
    let mut continued = false;
    while pos < text.len() {
        let ch = text[pos..].chars().next().expect("pos is a boundary");
        if let Some((tq, content)) = triple.as_mut() {
            continued = false;
            if ch == '\\' {
                content.push('\\');
                pos += 1;
                if let Some(next) = text[pos..].chars().next() {
                    content.push(next);
                    pos += next.len_utf8();
                }
            } else if text[pos..].starts_with(triple_run(*tq)) {
                let (_, content) = triple.take().expect("checked above");
                out.push('"');
                out.push_str(&escape_content(&content));
                out.push('"');
                pos += 3;
            } else {
                content.push(ch);
                pos += ch.len_utf8();
            }
            continue;
        }
        if let Some(q) = quote {
            continued = false;
            if ch == '\\' {
                out.push('\\');
                pos += 1;
                if let Some(next) = text[pos..].chars().next() {
                    out.push(next);
                    pos += next.len_utf8();
                }
            } else if ch == q {
                quote = None;
                out.push(ch);
                pos += 1;
            } else {
                out.push(ch);
                pos += ch.len_utf8();
            }
            continue;
        }
        if ch == '#' {
            // The comment is gone; the whitespace before it goes too.
            out.truncate(out.trim_end().len());
            break;
        }
        if ch == '"' || ch == '\'' {
            continued = false;
            if text[pos..].starts_with(triple_run(ch)) {
                pos += 3;
                triple = Some((ch, String::new()));
            } else {
                out.push(ch);
                pos += 1;
                quote = Some(ch);
            }
            continue;
        }
        continued = ch == '\\';
        out.push(ch);
        pos += ch.len_utf8();
    }
    (out, triple, continued)
}

#[cfg(test)]
mod tests {
    fn scan(source: &str) -> Vec<super::Line> {
        super::scan(source).unwrap()
    }

    #[test]
    fn drops_blank_and_comment_lines() {
        let lines = scan("a\n\n  # hi\nb\n");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "a");
        assert_eq!(lines[1].text, "b");
    }

    #[test]
    fn counts_tab_indentation_as_four_columns() {
        let lines = scan("\t\tx\n    y\n");
        assert_eq!(lines[0].indent, 8);
        assert_eq!(lines[1].indent, 4);
    }

    #[test]
    fn numbers_are_one_based_and_text_is_trimmed() {
        let lines = scan("a\n  b  \n");
        assert_eq!(lines[0].number, 1);
        assert_eq!(lines[1].number, 2);
        assert_eq!(lines[1].indent, 2);
        assert_eq!(lines[1].text, "b");
    }

    #[test]
    fn strips_a_utf8_bom_from_the_first_line() {
        let lines = scan("\u{feff}label start:\n    mei \"hi\"\n");
        assert_eq!(lines[0].text, "label start:");
        assert_eq!(lines[0].indent, 0);
    }

    #[test]
    fn a_bom_prefixed_comment_line_is_dropped() {
        let lines = scan("\u{feff}# TODO: translation\nlabel start:\n");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "label start:");
    }

    #[test]
    fn strips_inline_comments_outside_strings() {
        let lines = scan("if x: # guard\n    return # done\n");
        assert_eq!(lines[0].text, "if x:");
        assert_eq!(lines[1].text, "return");
    }

    #[test]
    fn keeps_hash_characters_inside_strings() {
        let lines = scan("narrator \"a # b\"\nmei 'c # d'\n");
        assert_eq!(lines[0].text, "narrator \"a # b\"");
        assert_eq!(lines[1].text, "mei 'c # d'");
    }

    #[test]
    fn an_escaped_quote_does_not_end_the_string() {
        let lines = scan("mei \"say \\\"hi\\\" # x\"\n");
        assert_eq!(lines[0].text, "mei \"say \\\"hi\\\" # x\"");
    }

    #[test]
    fn a_line_reduced_to_only_a_comment_by_stripping_is_dropped() {
        let lines = scan("label start:\n    # whole line\n");
        assert_eq!(lines.len(), 1);
    }

    #[test]
    fn a_bom_prefixed_statement_is_mapped_not_dropped() {
        let lines = scan("label start:\n\u{feff}define e = Character(\"Eileen\")\n");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].text, "define e = Character(\"Eileen\")");
    }

    #[test]
    fn joins_multiline_triple_quoted_strings() {
        let lines = scan("mei \"\"\"\nHello.\nWorld.\n\"\"\"\n");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].number, 1);
        assert_eq!(lines[0].text, "mei \"\\nHello.\\nWorld.\\n\"");
    }

    #[test]
    fn rewrites_same_line_triple_quoted_strings() {
        let lines = scan("mei \"\"\"hi\"\"\"\n");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "mei \"hi\"");
    }

    #[test]
    fn escapes_quotes_inside_triple_quoted_strings() {
        let lines = scan("mei \"\"\"say \"hi\" now\"\"\"\n");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "mei \"say \\\"hi\\\" now\"");
    }

    #[test]
    fn joins_single_triple_quoted_strings() {
        let lines = scan("mei '''hi'''\n");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "mei \"hi\"");
    }

    #[test]
    fn a_comment_after_the_closing_triple_run_is_cut() {
        let lines = scan("mei \"\"\"hi\"\"\" # x\n");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "mei \"hi\"");
    }

    #[test]
    fn a_hash_inside_multiline_content_is_kept() {
        let lines = scan("mei \"\"\"\n# not a comment\n\"\"\"\n");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "mei \"\\n# not a comment\\n\"");
    }

    #[test]
    fn an_unterminated_triple_string_reports_its_start() {
        let error = super::scan("# heading\nmei \"\"\"abc\nsecond line")
            .err()
            .unwrap();
        assert_eq!(error.line, 2);
        assert!(error.message.contains("unterminated"));
    }

    #[test]
    fn text_after_the_closing_run_is_kept() {
        let lines = scan("x = \"\"\"a\"\"\") + 1\n");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "x = \"a\") + 1");
    }

    #[test]
    fn joins_backslash_continuation_lines() {
        let lines = scan("if a and \\\n    b:\n");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].number, 1);
        assert_eq!(lines[0].text, "if a and b:");
    }

    #[test]
    fn joins_chained_backslash_continuations() {
        let lines = scan("if a \\\nand b \\\nand c:\n");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "if a and b and c:");
    }

    #[test]
    fn a_backslash_after_a_string_continues_the_line() {
        let lines = scan("x = \"a\" + \\\nb\n");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "x = \"a\" + b");
    }

    #[test]
    fn a_continuation_joins_the_prefix_of_a_multiline_string() {
        let lines = scan("mei \\\n\"\"\"abc\n\"\"\"\n");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].number, 1);
        assert_eq!(lines[0].text, "mei \"abc\\n\"");
    }
}
