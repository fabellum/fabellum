// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Achievements: the engine half of galleries and unlockables.
//!
//! [`unlock`] records a name in `achievements.json` under the game's working
//! directory — a JSON array of strings, deduplicated — and announces the
//! first unlock on stderr; [`is_unlocked`] gates content on the store.
//! The machine driver and gallery share a per-game cache. Standalone
//! helpers read the latest disk state. The gallery lists the game's `cg_` image
//! definitions gated on this store.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The store file under the game's working directory.
const STORE: &str = "achievements.json";

/// Records achievement `name`, announcing the first unlock on stderr.
///
/// Failures (unwritable store, full disk) warn on stderr and leave the story
/// running.
pub fn unlock(name: &str) {
    if let Err(error) = Store::default().unlock(name) {
        eprintln!("fabellum: cannot record {name} ({error})");
    }
}

/// Each game owns its cache independently of saves and rollback.
pub(crate) struct Store {
    path: PathBuf,
    names: Option<HashSet<String>>,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            path: STORE.into(),
            names: None,
        }
    }
}

impl Store {
    pub(crate) fn is_unlocked(&mut self, name: &str) -> bool {
        if let Some(names) = &self.names {
            return names.contains(name);
        }
        let Ok(items) = read(&self.path) else {
            return false;
        };
        let names: HashSet<_> = items.into_iter().collect();
        let found = names.contains(name);
        self.names = Some(names);
        found
    }

    pub(crate) fn unlock(&mut self, name: &str) -> io::Result<()> {
        // Refresh on writes so another session's earlier additions survive.
        let (added, items) = record(&self.path, name)?;
        self.names = Some(items.into_iter().collect());
        if added {
            eprintln!("fabellum: unlocked {name}");
        }
        Ok(())
    }
}

/// Whether achievement `name` is in the store; a missing or corrupt store
/// holds nothing.
#[must_use]
pub fn is_unlocked(name: &str) -> bool {
    Store::default().is_unlocked(name)
}

/// Appends `name` to the store at `path` unless it is already there,
/// reporting whether the name is new. A corrupt store is rewritten from
/// scratch.
fn record(path: &Path, name: &str) -> io::Result<(bool, Vec<String>)> {
    let mut stored = read(path)?;
    if stored.iter().any(|item| item == name) {
        // A previous rename may have succeeded before its flush failed.
        crate::atomic::sync_parent(path)?;
        return Ok((false, stored));
    }
    stored.push(name.to_string());
    let bytes = serde_json::to_vec(&stored).map_err(io::Error::other)?;
    crate::atomic::replace(path, crate::atomic::generation()?, &bytes)?;
    crate::atomic::sync_parent(path)?;
    Ok((true, stored))
}

fn read(path: &Path) -> io::Result<Vec<String>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let Ok(Value::Array(items)) = serde_json::from_slice::<Value>(&bytes) else {
        return Ok(Vec::new());
    };
    Ok(items
        .iter()
        .filter_map(|item| item.as_str().map(str::to_string))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::Store;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn store(path: &Path) -> Store {
        Store {
            path: path.into(),
            names: None,
        }
    }

    #[test]
    fn queries_share_a_session_and_unlock_refreshes_it() {
        let path = scratch("session");
        let mut game = store(&path);
        game.unlock("first").unwrap();
        store(&path).unlock("second").unwrap();
        assert!(!game.is_unlocked("second"));
        game.unlock("third").unwrap();
        assert!(game.is_unlocked("second"));
        assert!(game.is_unlocked("third"));
        assert_eq!(stored_names(&path), ["first", "second", "third"]);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn failed_unlock_preserves_the_cached_names_and_can_be_retried() {
        let path = scratch("failure");
        let mut game = store(&path);
        game.unlock("first").unwrap();
        let backup = path.with_extension("bak");
        fs::rename(&path, &backup).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(game.unlock("second").is_err());
        assert!(game.is_unlocked("first"));
        assert!(!game.is_unlocked("second"));
        fs::remove_dir(&path).unwrap();
        fs::rename(backup, &path).unwrap();
        game.unlock("second").unwrap();
        assert_eq!(stored_names(&path), ["first", "second"]);
        fs::remove_file(path).unwrap();
    }

    /// A fresh store path; leftovers from earlier runs are removed.
    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "fbl-achievements-{}-{name}.json",
            std::process::id()
        ));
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
        store(&path).unlock("first_visit").unwrap();
        assert_eq!(stored_names(&path), ["first_visit"]);
        assert!(store(&path).is_unlocked("first_visit"));
        assert!(!store(&path).is_unlocked("other"));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn recording_twice_stores_the_name_once() {
        let path = scratch("dup");
        store(&path).unlock("art").unwrap();
        store(&path).unlock("art").unwrap();
        assert_eq!(stored_names(&path), ["art"]);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn recording_appends_and_keeps_order() {
        let path = scratch("order");
        for name in ["prologue", "art", "ending"] {
            store(&path).unlock(name).unwrap();
        }
        assert_eq!(stored_names(&path), ["prologue", "art", "ending"]);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn a_missing_store_holds_nothing_and_is_not_created() {
        let path = scratch("missing");
        assert!(!store(&path).is_unlocked("anything"));
        assert!(!path.exists());
    }

    #[test]
    fn a_corrupt_store_reads_empty_and_is_rewritten_on_record() {
        let path = scratch("corrupt");
        fs::write(&path, "{ not json").expect("write junk");
        assert!(!store(&path).is_unlocked("x"));
        store(&path).unlock("x").unwrap();
        assert_eq!(stored_names(&path), ["x"]);
        let _ = fs::remove_file(&path);
    }
}
