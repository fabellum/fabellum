// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The scripted smoke-mode state: the environment-driven knobs (`FBL_AUTOCLOSE`
//! and the `FBL_SMOKE_*` variables) that drive a headless click-through of the
//! engine. Grouping them keeps the [`Gpu`](super::Gpu) struct focused on the
//! live rendering state.

use super::Session;

/// Longest a smoke-mode wait draws before the run gives up with exit code 1.
pub(super) const FRAME_CAP: u64 = 600;

/// The smoke-mode state read from the environment at startup. `FBL_AUTOCLOSE`
/// turns the headless click-through on; the `FBL_SMOKE_*` variables script a
/// single takeover (load, rollback, save, quit, or a gallery click).
pub(super) struct Smoke {
    /// `FBL_AUTOCLOSE` enables smoke mode (waits auto-advance, menus pick
    /// option 0, long waits exit 1).
    autoclose: bool,
    /// `FBL_SMOKE_LOAD`: the save slot the scripted run loads on the first
    /// wait.
    load: Option<String>,
    /// A save requested on the first drawn frame (`FBL_SMOKE_SAVE` or
    /// `FBL_SMOKE_SAVE_AT`).
    save_at: Option<String>,
    /// `FBL_SMOKE_ROLLBACK`: the journal entry the scripted run rewinds to.
    rollback: Option<usize>,
    /// `FBL_SMOKE_QUIT`: main-menu mode's scripted quit request.
    quit: Option<String>,
    /// `FBL_SMOKE_GALLERY`: the gallery tile index clicked automatically.
    gallery: Option<usize>,
    /// How the run was started; see [`Session`].
    session: Session,
}

impl Smoke {
    /// Reads the smoke-mode state from the environment.
    #[must_use]
    pub(super) fn new() -> Self {
        let autoclose = std::env::var_os("FBL_AUTOCLOSE").is_some();
        let smoke = std::env::vars_os().any(|(key, _)| {
            key == "FBL_AUTOCLOSE" || key.to_string_lossy().starts_with("FBL_SMOKE")
        });
        let session = if smoke { Session::Smoke } else { Session::Live };
        Self {
            autoclose,
            load: std::env::var("FBL_SMOKE_LOAD")
                .ok()
                .filter(|slot| !slot.is_empty()),
            // `FBL_SMOKE_SAVE` and `FBL_SMOKE_SAVE_AT` both request a save
            // once the first frame has been drawn and its textures polled —
            // firing earlier would capture a scene whose backdrop has not
            // loaded yet (a black or half-drawn thumbnail).
            save_at: std::env::var("FBL_SMOKE_SAVE")
                .ok()
                .filter(|slot| !slot.is_empty())
                .or_else(|| {
                    std::env::var("FBL_SMOKE_SAVE_AT")
                        .ok()
                        .filter(|s| !s.is_empty())
                }),
            rollback: std::env::var("FBL_SMOKE_ROLLBACK")
                .ok()
                .and_then(|value| value.parse().ok()),
            quit: std::env::var("FBL_SMOKE_QUIT")
                .ok()
                .filter(|value| !value.is_empty()),
            gallery: std::env::var("FBL_SMOKE_GALLERY")
                .ok()
                .and_then(|value| value.parse().ok()),
            session,
        }
    }

    /// Whether smoke mode is on (`FBL_AUTOCLOSE`).
    pub(super) fn autoclose(&self) -> bool {
        self.autoclose
    }

    /// How the run was started; see [`Session`].
    pub(super) fn session(&self) -> Session {
        self.session
    }

    /// Takes the pending `FBL_SMOKE_LOAD` slot, if any.
    pub(super) fn take_load(&mut self) -> Option<String> {
        self.load.take()
    }

    /// Takes the pending save slot (`FBL_SMOKE_SAVE` / `FBL_SMOKE_SAVE_AT`).
    pub(super) fn take_save_at(&mut self) -> Option<String> {
        self.save_at.take()
    }

    /// Takes the pending `FBL_SMOKE_ROLLBACK` target, if any.
    pub(super) fn take_rollback(&mut self) -> Option<usize> {
        self.rollback.take()
    }

    /// Takes the pending `FBL_SMOKE_QUIT` request, if any.
    pub(super) fn take_quit(&mut self) -> Option<String> {
        self.quit.take()
    }

    /// Takes the pending `FBL_SMOKE_GALLERY` tile index, if any.
    pub(super) fn take_gallery(&mut self) -> Option<usize> {
        self.gallery.take()
    }
}
