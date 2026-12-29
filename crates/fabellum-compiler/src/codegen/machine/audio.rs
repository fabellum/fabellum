// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Static presentation groups and runtime audio expressions.
use super::{AudioChannel, CodegenError, Edge, Graph, Statement, error, rust_string, ty};
use crate::ast::FileRef;

impl<'a> Graph<'a> {
    /// Lowers a runtime-computed audio name into an edge. A literal path
    /// never arrives here: it joins the static presentation group instead.
    pub(super) fn audio(
        &mut self,
        stmt: &'a Statement,
        next: usize,
    ) -> Result<Edge<'a>, CodegenError> {
        let (channel, file) = match stmt {
            Statement::Music { track, .. } => (AudioChannel::Music, track.as_ref()),
            Statement::Ambient { track, .. } => (AudioChannel::Ambient, track.as_ref()),
            Statement::Sound { path } => (AudioChannel::Sound, Some(path)),
            _ => return Err(error("unsupported statement")),
        };
        let Some(FileRef::Computed(expr)) = file else {
            return Err(error("a static audio path belongs to the cue table"));
        };
        let (fadein, fadeout) = match stmt {
            Statement::Music {
                fadein, fadeout, ..
            }
            | Statement::Ambient {
                fadein, fadeout, ..
            } => (*fadein, *fadeout),
            _ => (None, None),
        };
        Ok(Edge::Audio {
            code: self.value(expr)?.into_type(ty::RustType::Str)?,
            channel,
            fadein,
            fadeout,
            next,
        })
    }
}

/// Whether a statement can share one static presentation group (spec §4.11).
/// Audio joins only when its path is a literal; a computed name lowers to its
/// own runtime edge instead.
pub(super) fn presentation_groupable(stmt: &Statement) -> bool {
    if matches!(
        stmt,
        Statement::Narrator { .. }
            | Statement::Say { .. }
            | Statement::Scene { .. }
            | Statement::Show { .. }
            | Statement::Pause { .. }
            | Statement::Hide { .. }
            | Statement::StopSound { .. }
            | Statement::Voice { .. }
            | Statement::Window { .. }
            | Statement::Language { .. }
            | Statement::PreloadScene { .. }
            | Statement::PreloadCharacter { .. }
    ) {
        return true;
    }
    match stmt {
        Statement::Music { track, .. } | Statement::Ambient { track, .. } => {
            matches!(track, None | Some(FileRef::Literal(_)))
        }
        Statement::Sound { path } => matches!(path, FileRef::Literal(_)),
        _ => false,
    }
}

pub(super) fn fade(duration: Option<f64>) -> String {
    duration.map_or_else(
        || "None".to_owned(),
        |seconds| format!("Some({}f32)", super::super::expr::rust_float(seconds)),
    )
}

/// A loop channel's static track for the cue table: `None` stops the
/// channel, a literal path becomes a `Track::Static`. A computed name has no
/// static cue (it lowers to a runtime edge instead).
pub(super) fn track_literal(track: Option<&FileRef>) -> Result<String, CodegenError> {
    match track {
        None => Ok("None".to_owned()),
        Some(FileRef::Literal(path)) => Ok(format!("Some(Track::Static({}))", rust_string(path))),
        Some(FileRef::Computed(_)) => Err(error("a computed audio name is not a static cue")),
    }
}

/// A one-shot sound's static path for the cue table.
pub(super) fn static_track(path: &FileRef) -> Result<String, CodegenError> {
    match path {
        FileRef::Literal(path) => Ok(format!("Track::Static({})", rust_string(path))),
        FileRef::Computed(_) => Err(error("a computed sound is not a static cue")),
    }
}
