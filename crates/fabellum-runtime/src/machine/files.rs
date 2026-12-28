// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! JSON is the commit point. Each thumbnail has an immutable generation,
//! so a reader can never see a previous checkpoint with the next picture.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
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

fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create_new(path)?;
    if let Err(err) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        let _ = fs::remove_file(path);
        return Err(err);
    }
    Ok(())
}

pub(super) fn commit(
    path: &Path,
    png: Option<&[u8]>,
    encode: impl FnOnce(Option<u64>) -> io::Result<Vec<u8>>,
) -> io::Result<()> {
    let id = u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos(),
    )
    .map_err(io::Error::other)?;
    let temp = path.with_extension(format!("{id:x}.tmp"));
    let preview = image(path, id);
    if let Some(bytes) = png {
        put(&preview, bytes)?;
    }
    let result = encode(png.map(|_| id)).and_then(|data| {
        if data.len() as u64 > LIMIT {
            return Err(io::Error::other("save too large"));
        }
        put(&temp, &data)?;
        let result = fs::rename(&temp, path);
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    });
    if result.is_err() && png.is_some() {
        let _ = fs::remove_file(preview);
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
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
