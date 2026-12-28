// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

/// One listed checkpoint: the slot's name, the label it resumes at, when it
/// was written, and its thumbnail file.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotMeta {
    /// The slot name, decoded from the file stem under `saves/`.
    pub slot: String,
    /// Display name for this checkpoint.
    pub label: String,
    /// When the save was written (Unix seconds); `None` for saves written
    /// before stamps existed.
    pub saved_at: Option<u64>,
    /// Path to the thumbnail PNG beside the slot; `None` when absent.
    pub thumbnail: Option<String>,
}
