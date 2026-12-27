// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The dispatcher: `Mapper` walks the scanned lines one by one and dispatches
//! each on its first word. Constructions with a Fabellum equivalent are
//! rewritten (spec §8); project configuration is skipped with a warning;
//! anything else is an error. The statement handlers live in the sibling
//! modules: `define` (definition-introducing statements), `statement`
//! (in-label statements), `audio` (audio and timing), `dialogue` (dialogue
//! lines), `scene` (scene blocks with transform properties), and `transform`
//! (reusable placements).

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use super::condition;
use super::flat;
use super::translate;
use crate::Diagnostic;
use crate::scan::Line;
use crate::text::{delim_balance, quote_open, split_first_word, take_transition};

/// The keyword an `init` line wraps, if any: `init -501 screen …` →
/// `screen`, `init python:` → `python`, `init offset = N` → `offset`.
/// Priorities (`-1`, `499`) are not keywords.
fn init_sub_keyword(tail: &str) -> Option<&str> {
    tail.split_whitespace()
        .map(|word| word.trim_end_matches([':', '=']))
        .find(|word| !word.is_empty() && !word.chars().all(|c| c.is_ascii_digit() || c == '-'))
}

#[derive(Default)]
pub(super) struct Mapper {
    pub(super) out: Vec<String>,
    pub(super) warnings: Vec<Diagnostic>,
    pub(super) errors: Vec<Diagnostic>,
    /// Indentation of a config block whose body is being skipped.
    pub(super) skip_from: Option<usize>,
    /// True while skipping a plain `init:` block: `image` and `transform`
    /// lines inside it still map (spec §4.3a/§4.3b allow only top-level
    /// definitions, but the definitions themselves are valid).
    pub(super) skip_init: bool,
    /// Variables already introduced with `let`, so later `$ x = …` reassigns.
    pub(super) declared: HashSet<String>,
    /// Variables the mapped conditions read: a project import declares the
    /// ones no script introduces (Ren'Py globals set in `python:` blocks).
    pub(super) reads: Vec<(String, condition::ReadKind)>,
    /// What the script says about each name's kind — a `define`/`$`
    /// literal, or what a condition's neighbors imply — so a later
    /// condition comparing two names can tell what the pair holds.
    pub(super) kinds: HashMap<String, condition::ReadKind>,
    /// Names this script introduced with `define`/`default` — reported to a
    /// project import so every script maps knowing the whole game's names.
    pub(super) defined: HashSet<String>,
    /// Every label name the project defines (`label` headers and named
    /// `menu` headers): a transfer maps only targets from this set, the
    /// rest get an empty stub (decompiled sources can reference labels
    /// they never define).
    pub(super) labels: HashSet<String>,
    /// The label parameter lists the pre-pass retained (`label NAME(...)`,
    /// decided in `params`): a `label` header emits its list from here, a
    /// `call` its arguments.
    pub(super) label_params: HashMap<String, Vec<String>>,
    /// Transfer targets no script defines, in first-jump order: the import
    /// declares a stub label for each (deduplicated when declared).
    pub(super) missing_labels: Vec<String>,
    /// Mapped `image` definitions, hoisted to the top of the output.
    pub(super) defines: Vec<String>,
    /// `let` lines from `define`/`default` inside `init` blocks, hoisted to
    /// the top like `defines`: Fabellum has no init phase, and a top-level
    /// `let` runs once at startup (spec §4.9).
    pub(super) init_defines: Vec<String>,
    /// Names of the `transform` blocks that emit at least one property;
    /// `show ... at NAME` maps only names from this set.
    pub(super) emitted_transforms: HashSet<String>,
    /// Mapped `transform` definitions, hoisted to the top like `defines`.
    pub(super) transforms: Vec<String>,
    /// Built-in placements (`left`, `truecenter`, …) whose definition this
    /// file has already hoisted, so a repeated reference reuses it.
    pub(super) placed_builtins: HashSet<String>,
    /// Structural fix for flat scripts: per-line indent offsets and the
    /// empty-region jump targets, computed before mapping starts.
    pub(super) flat: flat::FlatLabels,
    /// Indent offset of the line being mapped: a synthesized label body
    /// shifts its lines one level right (see [`flat`]).
    pub(super) offset: usize,
    /// The `transform NAME:` block being collected: header indent, header
    /// line number, name, and the property lines mapped so far.
    pub(super) transform_block: Option<(usize, usize, String, Vec<String>)>,
    /// The `scene X:` block being collected: header line number, header
    /// indent, image name, and the transform property lines mapped so far.
    pub(super) scene_block: Option<(usize, usize, String, Vec<String>)>,
    /// The `translate` block being collected, if any.
    pub(super) translate_block: Option<translate::OpenBlock>,
    /// Running delimiter balance of an open multi-line statement (`call
    /// screen`, a `$` call, a `default` with a dict/list value): while it is
    /// `Some`, every line is part of the statement and is skipped until the
    /// balance returns to zero.
    pub(super) skip_delims: Option<i32>,
    /// The `call screen` statement being collected across lines: its line
    /// number, indent, and the text gathered so far. While it is `Some`,
    /// every line is part of the call; once the joined text's delimiters
    /// balance, the whole call maps (or is skipped with a warning).
    pub(super) pending_call: Option<(usize, usize, String)>,
    /// Mapped translation tables (`"original" = "translation"` pairs per
    /// language), hoisted to the top like `defines`.
    pub(super) tables: Vec<(String, Vec<(String, String)>)>,
    /// Indentation of the open `menu` headers; a line at or below the
    /// innermost one ends that menu, and a bare string inside an open menu
    /// is its caption (spec §4.5).
    pub(super) menu_indents: Vec<usize>,
    /// Whether the innermost open menu already got its caption, stacked with
    /// `menu_indents`: a menu carries at most one caption, like the say
    /// menuitem, so a second bare string is dropped with a warning.
    pub(super) menu_captions: Vec<bool>,
    /// Text of a string literal left open at the end of a line: the next
    /// line continues it, and the pair is joined with a space and mapped
    /// as one statement.
    pub(super) multiline_string: Option<String>,
    /// The last emitted display statement (`scene`, `show`, `hide`) as an
    /// index into `out` plus a flag saying whether it already carries a
    /// `with` clause: a standalone `with` line carries its transition onto
    /// this statement. Ren'Py's standalone `with` animates the visual
    /// changes made by the display statements
    /// since the last dialogue line; a dialogue line clears this to `None`,
    /// after which a standalone `with` is a visual no-op (spec §8).
    pub(super) last_display: Option<(usize, bool)>,
}

impl Mapper {
    /// Records the kind a mapped statement says `name` holds; the strongest
    /// kind wins, so a `define` literal is never downgraded by a guess.
    pub(super) fn remember_kind(&mut self, name: &str, kind: condition::ReadKind) {
        let slot = self.kinds.entry(name.to_owned()).or_insert(kind);
        if condition::rank(kind) > condition::rank(*slot) {
            *slot = kind;
        }
    }

    /// Records what a condition reads: the kinds into [`kinds`] so later
    /// conditions can resolve name pairs, and the reads themselves for the
    /// phantom declaration.
    pub(super) fn note_reads(&mut self, condition: &str) {
        let found = condition::reads(condition, &self.kinds);
        for (name, kind) in &found {
            self.remember_kind(name, *kind);
        }
        self.reads.extend(found);
    }

    pub(super) fn line(&mut self, line: &Line) {
        if self.collect_pending_call(line) {
            return;
        }
        // A multi-line statement swallows every line until its delimiters
        // balance; its continuation lines are never mapped.
        if let Some(balance) = self.skip_delims {
            let next = balance + delim_balance(&line.text);
            self.skip_delims = (next > 0).then_some(next);
            return;
        }
        if self.join_multiline_string(line) {
            return;
        }
        // Lines indented deeper than an open `transform` header are its
        // properties; the first shallower line ends the block.
        if let Some((header, ..)) = self.transform_block
            && line.indent > header
        {
            let (keyword, tail) = split_first_word(&line.text);
            self.transform_prop(line, keyword, tail);
            return;
        }
        self.close_transform_block();
        if self.scene_block_body(line) {
            return;
        }
        self.close_scene_block();
        if self.skip_body(line) {
            return;
        }
        // The `elif`/`else` chain of a skipped `if` is skipped with it: with
        // an unmappable condition, no branch can run. The chain ends at the
        // first line indented less than the header.
        if self.skip_from.is_some_and(|header| line.indent == header)
            && matches!(split_first_word(&line.text).0, "elif" | "else")
        {
            return;
        }
        self.skip_from = None;
        self.skip_init = false;
        if self.in_translate_body(line) {
            self.translate_body(line);
            return;
        }
        if self.translate_block.is_some() {
            self.close_translate_block();
        }
        self.close_menus(line);
        let (keyword, tail) = split_first_word(&line.text);
        match keyword {
            "define" | "default" => self.default_define(line, keyword, tail),
            "image" => self.image(line, tail),
            "transform" => self.transform(line, tail),
            "translate" => self.translate(line, tail),
            "language" => self.language(line, tail),
            "style" | "screen" | "python" => {
                self.skip_config(line, keyword);
            }
            "init" => self.init(line, tail),
            "for" | "try" | "except" | "finally" => {
                self.skip_python(line, keyword);
            }
            "window" => {
                self.warn(
                    line,
                    "`window` skipped; window control is not in Fabellum Script",
                );
            }
            "label" => self.label(line, tail),
            "scene" => self.scene(line, tail),
            "show" => self.show(line, tail),
            "hide" => self.hide(line, tail),
            "menu" => self.menu(line, tail),
            "parallel" => self.parallel(line),
            "if" | "elif" => self.branch(line, keyword, tail),
            "else" => self.else_(line, tail),
            "jump" | "jump_out" => self.transfer(line, "jump", tail),
            "call" => {
                let (word, _) = split_first_word(tail);
                if word == "screen" {
                    self.call_screen(line);
                } else {
                    self.transfer(line, "call", tail);
                }
            }
            "return" => self.emit(line, "return"),
            "while" => self.while_(line, tail),
            "break" | "continue" | "pass" => self.emit(line, keyword),
            "pause" => self.pause(line, tail),
            "play" => self.play(line, tail),
            "stop" => self.stop(line, tail),
            "voice" => self.voice_(line, tail),
            "with" => self.with_(line, tail),
            "queue" | "set" | "nvl" => {
                self.warn(
                    line,
                    &format!("`{keyword}` skipped; not in Fabellum Script"),
                );
            }
            keyword if keyword.starts_with('$') => self.dollar(line),
            _ => self.other(line),
        }
    }

    /// A line at or below an open menu's indentation ends that menu; the
    /// innermost menus close first (spec §4.5).
    fn close_menus(&mut self, line: &Line) {
        while self
            .menu_indents
            .last()
            .is_some_and(|&top| line.indent <= top)
        {
            self.menu_indents.pop();
            self.menu_captions.pop();
        }
    }

    /// Appends the next line of an open `call screen` to the statement being
    /// collected; while the joined text's delimiters do not balance, every
    /// line is part of the call. Returns true when the line was consumed.
    fn collect_pending_call(&mut self, line: &Line) -> bool {
        let Some((number, indent, text)) = self.pending_call.take() else {
            return false;
        };
        let joined = format!("{text} {}", line.text);
        if delim_balance(&joined) > 0 || quote_open(&joined) {
            self.pending_call = Some((number, indent, joined));
            return true;
        }
        let done = Line {
            number,
            indent,
            text: joined,
        };
        self.call_screen(&done);
        true
    }

    /// A line that ended inside a string literal is the first half of a
    /// multi-line string: join it with this line and map the pair as one
    /// statement. Returns true when this line completed the join and was
    /// consumed.
    fn join_multiline_string(&mut self, line: &Line) -> bool {
        let Some(pending) = self.multiline_string.take() else {
            return false;
        };
        let joined = format!("{pending} {}", line.text);
        if quote_open(&joined) {
            self.multiline_string = Some(joined);
            return true;
        }
        let joined = Line {
            number: line.number,
            indent: line.indent,
            text: joined,
        };
        self.line(&joined);
        true
    }

    /// Handles a line inside an open `scene X:` block: deeper-indented lines
    /// are transform properties. Returns true when the line was consumed.
    fn scene_block_body(&mut self, line: &Line) -> bool {
        let Some((_, header, ..)) = self.scene_block else {
            return false;
        };
        if line.indent <= header {
            return false;
        }
        let (keyword, tail) = split_first_word(&line.text);
        self.scene_block_prop(line, keyword, tail);
        true
    }

    /// Handles a line inside an open `skip_from` block: lines indented deeper
    /// than the block header are skipped. With `skip_init`, `image`,
    /// `transform`, `define`, and `default` lines still map (definitions are
    /// hoisted). Returns true when the line was consumed.
    fn skip_body(&mut self, line: &Line) -> bool {
        let Some(header) = self.skip_from else {
            return false;
        };
        if line.indent <= header {
            return false;
        }
        if self.skip_init {
            let (keyword, tail) = split_first_word(&line.text);
            match keyword {
                "image" => self.image(line, tail),
                "transform" => self.transform(line, tail),
                "define" | "default" => self.init_define(line, keyword, tail),
                _ => {}
            }
        }
        true
    }

    /// `parallel:` runs animations concurrently; concurrent execution is not
    /// in Fabellum Script, so the block is skipped with a warning.
    fn parallel(&mut self, line: &Line) {
        self.warn(
            line,
            "`parallel` skipped; concurrent execution is not in Fabellum Script",
        );
        if line.text.ends_with(':') {
            self.skip_from = Some(line.indent);
        }
    }

    fn skip_config(&mut self, line: &Line, keyword: &str) {
        let message: String = match keyword {
            "style" => {
                "`style` skipped; Ren'Py style classes don't map to Fabellum Script styles".into()
            }
            "screen" => "`screen` skipped; presentation is not in Fabellum Script yet".into(),
            _ => "`python` skipped; arbitrary code is not in Fabellum Script".into(),
        };
        self.warn(line, &message);
        if line.text.ends_with(':') {
            self.skip_from = Some(line.indent);
        }
    }

    /// `init [priority] [keyword]:` — a Ren'Py init-phase block. The phase
    /// itself is not in Fabellum Script, so the header always warns; a plain
    /// block's `image`/`transform`/`define`/`default` lines still map (the
    /// definitions are hoisted to the top, spec §4.9), while a `python`,
    /// `screen`, or `style` body holds no Fabellum definitions. `init
    /// offset = N` only shifts Ren'Py priorities and is skipped quietly.
    fn init(&mut self, line: &Line, tail: &str) {
        let sub = init_sub_keyword(tail);
        if sub == Some("offset") {
            return;
        }
        let message = match sub {
            Some("python") => "`python` block skipped; arbitrary code is not in Fabellum Script",
            Some("screen") => "`screen` skipped; presentation is not in Fabellum Script yet",
            Some("style") => {
                "`style` skipped; Ren'Py style classes don't map to Fabellum Script styles"
            }
            _ => "`init` block skipped; not in Fabellum Script yet",
        };
        self.warn(line, message);
        if line.text.ends_with(':') {
            self.skip_from = Some(line.indent);
            self.skip_init = !matches!(sub, Some("python" | "screen" | "style"));
        }
    }

    /// Python control flow that Fabellum cannot express (`for`, `try`, …).
    /// The header is skipped with a warning; if it opens a block (ends with
    /// `:`) the whole indented body is skipped too.
    fn skip_python(&mut self, line: &Line, keyword: &str) {
        self.warn(
            line,
            &format!("`{keyword}` skipped; Python control flow is not in Fabellum Script"),
        );
        if line.text.ends_with(':') {
            self.skip_from = Some(line.indent);
            self.skip_init = false;
        }
    }

    pub(super) fn emit(&mut self, line: &Line, text: &str) {
        self.out
            .push(format!("{}{text}", " ".repeat(line.indent + self.offset)));
    }

    /// Emits a line indented `extra` columns deeper than `line`'s own
    /// indent: the body of a synthesized block (a `call screen` menu's
    /// caption and choices).
    pub(super) fn emit_at(&mut self, line: &Line, extra: usize, text: &str) {
        self.out.push(format!(
            "{}{text}",
            " ".repeat(line.indent + self.offset + extra)
        ));
    }

    /// Emits a display statement (`scene`, `show`, `hide`) and records it
    /// as the target a following standalone `with` line carries its
    /// transition onto.
    pub(super) fn emit_display(&mut self, line: &Line, text: &str, has_with: bool) {
        self.emit(line, text);
        self.last_display = Some((self.out.len() - 1, has_with));
    }

    /// Clears the standalone-`with` target: a dialogue line is an
    /// interaction point, after which Ren'Py's standalone `with` animates
    /// nothing and is a visual no-op.
    pub(super) fn clear_last_display(&mut self) {
        self.last_display = None;
    }

    /// Standalone `with <transition>`: Ren'Py animates the visual changes
    /// made by the display statements since the last dialogue line.
    /// Fabellum carries the transition on the display statement itself
    /// (spec §4.3), so it is appended to the last display line emitted.
    /// `with None` is an instant switch — there is nothing to carry. After
    /// a dialogue line, or when the statement was already transitioned,
    /// Ren'Py's `with` is a visual no-op and is dropped silently.
    fn with_(&mut self, line: &Line, tail: &str) {
        let tail = tail.trim();
        if tail.is_empty() {
            self.error(line, "`with` needs a transition");
            return;
        }
        let Some(transition) = take_transition(tail) else {
            // A dynamic transition (`with config.game_main_transition`) names
            // a transition computed at runtime; Fabellum transitions are
            // static names, so the display change happens instantly instead.
            // The batch was still consumed, so a later `with` stays a no-op.
            self.warn(line, "dynamic `with` dropped");
            self.last_display = None;
            return;
        };
        if !tail[transition.len()..].trim().is_empty() {
            self.warn(line, "extra `with` details dropped");
        }
        // Ren'Py's `with None` is an instant switch: the display change
        // already happened without a transition, so there is nothing to
        // carry onto the display statement.
        if transition == "None" {
            self.last_display = None;
            return;
        }
        if let Some((index, false)) = self.last_display {
            let _ = write!(self.out[index], " with {transition}");
            self.last_display = Some((index, true));
        }
    }

    pub(super) fn warn(&mut self, line: &Line, message: &str) {
        self.warn_at(line.number, message);
    }

    pub(super) fn warn_at(&mut self, number: usize, message: &str) {
        self.warnings.push(Diagnostic {
            file: None,
            line: number,
            message: message.to_string(),
        });
    }

    pub(super) fn error(&mut self, line: &Line, message: &str) {
        self.errors.push(Diagnostic {
            file: None,
            line: line.number,
            message: message.to_string(),
        });
    }
}
