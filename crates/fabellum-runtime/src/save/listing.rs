// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The listing half of the save module: which checkpoints exist on disk,
//! what each carries, and where its thumbnail lives. The overlay uses this
//! to fill its slot list; stories gate their load menus on [`has`].

use std::cmp::Ordering;
use std::fs;

use super::naming::{decode, read_path, thumbnail_for_stem};
use serde_json::Value;

/// Whether checkpoint `slot` exists and reads back: valid JSON with a label.
/// Stories gate their load menus on this so empty slots say so instead of
/// failing silently.
#[must_use]
pub fn has(slot: &str) -> bool {
    let Ok(text) = fs::read_to_string(read_path(slot)) else {
        return false;
    };
    serde_json::from_str::<Value>(&text)
        .is_ok_and(|parsed| parsed.get("label").and_then(Value::as_str).is_some())
}

/// One listed checkpoint: the slot's name, the label it resumes at, when it
/// was written, and its thumbnail file.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotMeta {
    /// The slot name, decoded from the file stem under `saves/`.
    pub slot: String,
    /// The label the checkpoint resumes at.
    pub label: String,
    /// When the save was written (Unix seconds); `None` for saves written
    /// before stamps existed.
    pub saved_at: Option<u64>,
    /// Path to the thumbnail PNG beside the slot; `None` when absent.
    pub thumbnail: Option<String>,
}

/// Lists the checkpoints on disk: every readable `saves/*.json` with a label,
/// sorted numerically where the slot names allow it. Corrupt, unlabeled, and
/// non-JSON files are skipped — the overlay uses this to fill its slot list.
#[must_use]
pub fn slots() -> Vec<SlotMeta> {
    let Ok(entries) = fs::read_dir("saves") else {
        return Vec::new();
    };
    let mut listed = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let is_json = path
            .extension()
            .is_some_and(|ext| ext.to_str() == Some("json"));
        if !is_json {
            continue;
        }
        let Some(stem) = path.file_stem() else {
            continue;
        };
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(parsed) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Some(label) = parsed.get("label").and_then(Value::as_str) else {
            continue;
        };
        let saved_at = parsed.get("saved_at").and_then(Value::as_u64);
        let stem = stem.to_string_lossy();
        let thumb = thumbnail_for_stem(&stem);
        let thumbnail = thumb.exists().then(|| thumb.to_string_lossy().to_string());
        listed.push(SlotMeta {
            slot: decode(&stem),
            label: label.to_string(),
            saved_at,
            thumbnail,
        });
    }
    listed.sort_by(
        |a, b| match (a.slot.parse::<u64>(), b.slot.parse::<u64>()) {
            (Ok(x), Ok(y)) => x.cmp(&y),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => a.slot.cmp(&b.slot),
        },
    );
    listed
}
