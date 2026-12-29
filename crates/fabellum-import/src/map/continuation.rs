// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! A pending statement belongs to one source file and cannot cross a label.

use super::Mapper;
use crate::scan::{Line, starts_label};
use crate::text::Delimiters;

#[derive(Clone, Copy)]
enum Kind {
    Skip,
    Call,
    Dialogue,
}

pub(super) struct Pending {
    kind: Kind,
    start: Line,
    state: Delimiters,
}

impl Mapper {
    fn begin(&mut self, line: &Line, kind: Kind) {
        let mut state = Delimiters::default();
        state.push(&line.text);
        self.continuation = Some(Pending {
            kind,
            start: Line {
                number: line.number,
                indent: line.indent,
                text: line.text.clone(),
            },
            state,
        });
    }

    pub(super) fn skip_expression(&mut self, line: &Line) {
        self.begin(line, Kind::Skip);
    }

    pub(super) fn join_call(&mut self, line: &Line) {
        self.begin(line, Kind::Call);
    }

    pub(super) fn join_dialogue(&mut self, line: &Line) {
        self.begin(line, Kind::Dialogue);
    }

    pub(super) fn finish_statement(&mut self) {
        if let Some(pending) = self.continuation.take() {
            let message = match pending.kind {
                Kind::Skip => "unterminated multi-line expression",
                Kind::Call => "unterminated call screen",
                Kind::Dialogue => "unterminated dialogue string",
            };
            self.error(&pending.start, message);
        }
    }

    pub(super) fn continue_statement(&mut self, line: &Line) -> bool {
        let Some(pending) = self.continuation.as_mut() else {
            return false;
        };
        if line.indent <= pending.start.indent && starts_label(&line.text) {
            self.finish_statement();
            return false;
        }
        pending.state.push(&line.text);
        if !matches!(pending.kind, Kind::Skip) {
            pending.start.text.push(' ');
            pending.start.text.push_str(&line.text);
        }
        if pending.state.quoted()
            || (!matches!(pending.kind, Kind::Dialogue) && pending.state.balance > 0)
        {
            return true;
        }
        if let Some(done) = self.continuation.take() {
            match done.kind {
                Kind::Skip => {}
                Kind::Call => self.call_screen(&done.start),
                Kind::Dialogue => self.line(&done.start),
            }
        }
        true
    }
}
