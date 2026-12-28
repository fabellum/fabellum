// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Achievements: the engine half of galleries and unlockables.
//!
//! [`unlock`] records a name in `achievements.json` under the game's working
//! directory — a JSON array of strings, deduplicated — and announces the
//! first unlock on stderr; [`is_unlocked`] gates content on the store.
//! Transpiled code reaches them through the prelude as
//! `$ unlock("gallery_art")` and `if is_unlocked("gallery_art"):`. The
//! built-in `gallery` statement (spec §4.12b) lists the game's `cg_` image
//! definitions gated on this store.

use std::fs;
use std::io;
use std::path::Path;

use serde_json::Value;

/// The store file under the game's working directory.
const STORE: &str = "achievements.json";

/// Records achievement `name`, announcing the first unlock on stderr.
///
/// Failures (unwritable store, full disk) warn on stderr and leave the story
/// running.
pub fn unlock(name: &str) {
    if let Err(error) = try_unlock(name) {
        eprintln!("fabellum: cannot record {name} ({error})");
    }
}

pub(crate) fn try_unlock(name: &str) -> io::Result<()> {
    if record(Path::new(STORE), name)? {
        eprintln!("fabellum: unlocked {name}");
    }
    Ok(())
}

/// Whether achievement `name` is in the store; a missing or corrupt store
/// holds nothing.
#[must_use]
pub fn is_unlocked(name: &str) -> bool {
    is_recorded(Path::new(STORE), name)
}

/// Appends `name` to the store at `path` unless it is already there,
/// reporting whether the name is new. A corrupt store is rewritten from
/// scratch.
fn record(path: &Path, name: &str) -> io::Result<bool> {
    let mut stored = read(path);
    if stored.iter().any(|item| item == name) {
        return Ok(false);
    }
    stored.push(name.to_string());
    let text = serde_json::to_string(&stored).map_err(io::Error::other)?;
    fs::write(path, text)?;
    Ok(true)
}

/// Whether `name` appears in the store at `path`.
fn is_recorded(path: &Path, name: &str) -> bool {
    read(path).iter().any(|item| item == name)
}

/// Reads the store at `path`: a JSON array of names, or nothing when the
/// file is missing or corrupt.
fn read(path: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| item.as_str().map(str::to_string))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{is_recorded, record};
    use std::fs;
    use std::path::{Path, PathBuf};

    /// A fresh store path; leftovers from earlier runs are removed.
    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("fbl-achievements-{name}.json"));
        let _ = fs::remove_file(&path);
        path
    }

    fn stored_names(path: &Path) -> Vec<String> {
        let text = fs::read_to_string(path).expect("store written");
        serde_json::from_str(&text).expect("store is JSON")
    }

    #[test]
    fn recording_a_new_name_creates_the_store() {
        let path = scratch("new");
        assert!(record(&path, "first_visit").expect("writable store"));
        assert_eq!(stored_names(&path), ["first_visit"]);
        assert!(is_recorded(&path, "first_visit"));
        assert!(!is_recorded(&path, "other"));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn recording_twice_stores_the_name_once() {
        let path = scratch("dup");
        assert!(record(&path, "art").expect("writable store"));
        assert!(!record(&path, "art").expect("writable store"));
        assert_eq!(stored_names(&path), ["art"]);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn recording_appends_and_keeps_order() {
        let path = scratch("order");
        for name in ["prologue", "art", "ending"] {
            assert!(record(&path, name).expect("writable store"));
        }
        assert_eq!(stored_names(&path), ["prologue", "art", "ending"]);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn a_missing_store_holds_nothing_and_is_not_created() {
        let path = scratch("missing");
        assert!(!is_recorded(&path, "anything"));
        assert!(!path.exists());
    }

    #[test]
    fn a_corrupt_store_reads_empty_and_is_rewritten_on_record() {
        let path = scratch("corrupt");
        fs::write(&path, "{ not json").expect("write junk");
        assert!(!is_recorded(&path, "x"));
        assert!(record(&path, "x").expect("writable store"));
        assert_eq!(stored_names(&path), ["x"]);
        let _ = fs::remove_file(&path);
    }
}
