// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Compact rollback checkpoints. Keep the recent payloads in RAM and
//! append older ones to one private temporary file, indexed by end offset.
use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) const BUDGET: usize = 4 * 1024 * 1024;

struct Spill {
    file: Option<File>,
    path: PathBuf,
}
impl Spill {
    fn open() -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("fbl-rollback-{}-{id}", std::process::id()));
            match options.open(&path) {
                Ok(file) => {
                    #[cfg(unix)]
                    std::fs::remove_file(&path)?;
                    return Ok(Self {
                        file: Some(file),
                        path,
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
    }
}

impl Drop for Spill {
    fn drop(&mut self) {
        drop(self.file.take());
        if !cfg!(unix) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

pub(super) struct History {
    hot: VecDeque<Box<[u8]>>,
    ends: Vec<u64>,
    spill: Option<Spill>,
    bytes: usize,
    limit: usize,
}
impl History {
    pub fn new(limit: usize) -> Self {
        Self {
            hot: VecDeque::new(),
            ends: Vec::new(),
            spill: None,
            bytes: 0,
            limit,
        }
    }
    fn file(&mut self) -> io::Result<&mut File> {
        if self.spill.is_none() {
            self.spill = Some(Spill::open()?);
        }
        self.spill
            .as_mut()
            .and_then(|s| s.file.as_mut())
            .ok_or_else(|| io::Error::other("rollback file closed"))
    }

    pub fn push(&mut self, bytes: Vec<u8>) -> io::Result<()> {
        self.bytes += bytes.len();
        self.hot.push_back(bytes.into_boxed_slice());
        while self.bytes > self.limit {
            let start = self.ends.last().copied().unwrap_or_default();
            let file = self.file()?;
            file.seek(SeekFrom::Start(start))?;
            let data = self
                .hot
                .pop_front()
                .ok_or_else(|| io::Error::other("empty history"))?;
            self.bytes -= data.len();
            self.file()?.write_all(&data)?;
            self.ends.push(start + data.len() as u64);
        }
        Ok(())
    }

    pub fn get(&mut self, index: usize) -> io::Result<Vec<u8>> {
        if index >= self.ends.len() {
            return self
                .hot
                .get(index - self.ends.len())
                .map(|b| b.to_vec())
                .ok_or_else(|| io::Error::other("invalid rollback index"));
        }
        let start = if index == 0 { 0 } else { self.ends[index - 1] };
        let len = usize::try_from(self.ends[index] - start).map_err(io::Error::other)?;
        let mut data = vec![0; len];
        let file = self.file()?;
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(&mut data)?;
        Ok(data)
    }

    pub fn truncate(&mut self, index: usize) {
        while self.hot.len() > index.saturating_sub(self.ends.len()) {
            if let Some(data) = self.hot.pop_back() {
                self.bytes -= data.len();
            }
        }
        if index < self.ends.len() {
            self.ends.truncate(index);
            let size = self.ends.last().copied().unwrap_or_default();
            if let Some(file) = self.spill.as_mut().and_then(|s| s.file.as_mut()) {
                let _ = file.set_len(size);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_waits_survive_spill_and_future_entries_are_discarded() {
        let mut history = History::new(8);
        for n in 0..100u8 {
            history.push(vec![n; 4]).unwrap();
        }
        assert_eq!(history.get(99).unwrap(), [99; 4]);
        assert_eq!(history.get(2).unwrap(), [2; 4]);
        assert_eq!(history.get(0).unwrap(), [0; 4]);
        history.truncate(3);
        assert!(history.get(3).is_err());
        history.push(vec![201; 13]).unwrap();
        assert_eq!(history.get(3).unwrap(), [201; 13]);
        assert_eq!(history.get(2).unwrap(), [2; 4]);
        assert!(history.get(99).is_err());
    }
}
