// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! JSON is the commit point. Each thumbnail has an immutable generation,
//! so a reader can never see a previous checkpoint with the next picture.

use crate::atomic::{generation, put, replace};
use std::path::{Path, PathBuf};
use std::{fs, io};

pub(super) const ROOT: &str = "saves/fsm";
pub(super) const LIMIT: u64 = 16 * 1024 * 1024;

pub(super) fn path(slot: &str) -> PathBuf {
    use std::fmt::Write as _;
    let mut name = String::new();
    for byte in slot.as_bytes() {
        let _ = write!(name, "{byte:02x}");
    }
    if name.is_empty() {
        name.push('_');
    }
    Path::new(ROOT).join(format!("{name}.json"))
}

pub(super) fn image(path: &Path, id: u64) -> PathBuf {
    path.with_extension(format!("{id:x}.png"))
}

pub(super) fn commit(
    path: &Path,
    png: Option<&[u8]>,
    encode: impl FnOnce(Option<u64>) -> io::Result<Vec<u8>>,
) -> io::Result<()> {
    commit_with(path, png, encode, crate::atomic::sync_parent)
}

fn commit_with(
    path: &Path,
    png: Option<&[u8]>,
    encode: impl FnOnce(Option<u64>) -> io::Result<Vec<u8>>,
    mut flush: impl FnMut(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let id = generation()?;
    let data = encode(png.map(|_| id))?;
    if data.len() as u64 > LIMIT {
        return Err(io::Error::other("save too large"));
    }
    if let Some(bytes) = png {
        let preview = image(path, id);
        put(&preview, bytes)?;
        if let Err(error) = flush(&preview).and_then(|()| replace(path, id, &data)) {
            let _ = fs::remove_file(preview);
            return Err(error);
        }
    } else {
        replace(path, id, &data)?;
    }
    // Even on flush failure the published JSON may already be visible.
    // Keep both generations until we know which one survived.
    flush(path)
}
#[cfg(test)]
mod tests {
    use super::*;
    // A crash discards directory changes since the last successful sync.
    // Model both possible outcomes of an interrupted final flush.
    #[test]
    fn crash_recovery_keeps_a_matching_preview_at_each_boundary() {
        for stop in 1..=3 {
            let dir = std::env::temp_dir().join(format!("fbl-crash-{}-{stop}", std::process::id()));
            fs::create_dir(&dir).unwrap();
            let slot = dir.join("41.json");
            let encode = |id: Option<u64>| Ok(id.unwrap().to_le_bytes().to_vec());
            commit(&slot, Some(b"old"), encode).unwrap();
            let pair = || {
                let id = u64::from_le_bytes(fs::read(&slot).unwrap().try_into().unwrap());
                (id, fs::read(image(&slot, id)).unwrap())
            };
            let old = pair();
            let mut durable = old.clone();
            let mut step = 0;
            let result = commit_with(&slot, Some(b"new"), encode, |entry| {
                step += 1;
                if step == 1 {
                    assert_eq!(pair(), old);
                    assert_eq!(fs::read(entry).unwrap(), b"new");
                } else {
                    assert_eq!(entry, slot);
                    assert_eq!(pair().1, b"new");
                }
                if step == stop {
                    return Err(io::Error::other("interrupted sync"));
                }
                durable = pair();
                Ok(())
            });
            assert_eq!(result.is_ok(), stop == 3);
            assert_eq!(durable.1, if stop == 3 { b"new" } else { b"old" });
            assert_eq!(pair().1, if stop == 1 { b"old" } else { b"new" });
            assert_eq!(fs::read(image(&slot, old.0)).unwrap(), b"old");
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn slot_without_preview_reports_a_failed_directory_sync() {
        let dir = std::env::temp_dir().join(format!("fbl-no-png-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let slot = dir.join("41.json");
        let result = commit_with(
            &slot,
            None,
            |_| Ok(b"new".to_vec()),
            |_| Err(io::Error::other("interrupted sync")),
        );
        assert!(result.is_err());
        assert_eq!(fs::read(slot).unwrap(), b"new");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn atomic_slot_keeps_the_old_pair_on_an_interrupted_write() {
        let dir = std::env::temp_dir().join(format!("fbl-fsm-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let data = dir.join("41.json");
        commit(&data, Some(b"first"), |_| Ok(b"old".to_vec())).unwrap();
        let failed = commit(&data, Some(b"second"), |_| {
            Err(io::Error::other("interrupted"))
        });
        assert!(failed.is_err());
        assert_eq!(fs::read(&data).unwrap(), b"old");
        let files = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect::<Vec<_>>();
        assert_eq!(files.len(), 2);
        let png = files
            .iter()
            .find(|p| p.extension().unwrap() == "png")
            .unwrap();
        assert_eq!(fs::read(png).unwrap(), b"first");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn slots_have_distinct_case_insensitive_names() {
        let mut paths = std::collections::HashSet::new();
        for slot in ["да", "ок", "__", "A", "a", "../a", "/", ""] {
            let file = path(slot);
            assert_eq!(file.parent(), Some(Path::new(ROOT)));
            assert!(paths.insert(file.to_string_lossy().to_lowercase()));
        }
    }
}
