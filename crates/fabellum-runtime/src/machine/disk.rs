// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! One validation path for listing, availability and load.

use super::{Action, Durable, Snapshot, files, view::View};
use crate::save::SlotMeta;
use serde::{Deserialize, Serialize};
use std::io::{self, Read};
use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const VERSION: u32 = 1;
#[derive(Serialize, Deserialize)]
#[serde(crate = "serde", deny_unknown_fields)]
struct Save<S> {
    checksum: u64,
    version: u32,
    game: String,
    revision: u64,
    slot: String,
    saved_at: u64,
    thumbnail: Option<u64>,
    story: S,
    wait: Wait,
    view: View,
}

#[derive(Serialize, Deserialize)]
#[serde(crate = "serde")]
enum Wait {
    AfterSave,
    AfterOverlay,
    Dialogue,
    Menu,
    Pause(Option<Duration>),
}

impl<S: Durable> Save<S> {
    fn pending(&self) -> Option<Action> {
        let (action, pc, offset) = self.story.state_cue(self.story.site())?;
        if !self.story.valid(pc, offset) || !self.view.valid::<S>() {
            return None;
        }
        match (&self.wait, &action) {
            (Wait::AfterOverlay, Action::Overlay) | (Wait::Pause(None), Action::Pause(None)) => {
                Some(action)
            }
            (Wait::AfterSave, Action::Save(name)) if *name == self.slot => Some(action),
            (Wait::Dialogue, Action::Say(..))
                if self.view.dialogue() == Some(self.story.site()) =>
            {
                Some(action)
            }
            (Wait::Menu, Action::Menu(_, choices)) if !choices.is_empty() => Some(action),
            (Wait::Pause(Some(left)), Action::Pause(Some(total))) if left <= total => {
                Some(Action::Pause(Some(*left)))
            }
            _ => None,
        }
    }

    fn image(&self) -> Option<std::path::PathBuf> {
        self.thumbnail
            .map(|id| files::image(&files::path(&self.slot), id))
    }
}

fn read<S: Durable>(path: &Path) -> Option<Save<S>> {
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(files::LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > files::LIMIT {
        return None;
    }
    decode::<S>(&bytes, path)
}

// Detect accidental edits to otherwise valid values (e.g. a missing stack
// frame). This is not authentication. Always check the typed graph as well.
fn checksum<S: Serialize>(data: &Save<S>) -> io::Result<u64> {
    use std::hash::{DefaultHasher, Hasher};
    let mut hash = DefaultHasher::new();
    hash.write(&serde_json::to_vec(data).map_err(io::Error::other)?);
    Ok(hash.finish())
}

fn decode<S: Durable>(bytes: &[u8], path: &Path) -> Option<Save<S>> {
    let mut data: Save<S> = serde_json::from_slice(bytes).ok()?;
    let stored = std::mem::take(&mut data.checksum);
    if data.version != VERSION
        || data.game != S::GAME
        || data.revision != S::REVISION
        || files::path(&data.slot) != path
        || checksum(&data).ok()? != stored
    {
        return None;
    }
    data.pending()?;
    Some(data)
}

pub(super) fn load<S: Durable>(slot: &str) -> Option<(Snapshot<S>, View)> {
    let data = read::<S>(&files::path(slot))?;
    let pending = Some(data.pending()?);
    Some((
        Snapshot {
            story: data.story,
            pending,
        },
        data.view,
    ))
}

pub(super) fn slots<S: Durable>() -> Vec<SlotMeta> {
    let Ok(items) = fs::read_dir(files::ROOT) else {
        return vec![];
    };
    let mut slots = Vec::new();
    for item in items.flatten() {
        let path = item.path();
        if path.extension().is_none_or(|ext| ext != "json") {
            continue;
        }
        if let Some(data) = read::<S>(&path) {
            let thumbnail = data
                .image()
                .filter(|path| path.is_file())
                .map(|p| p.to_string_lossy().into_owned());
            slots.push(SlotMeta {
                slot: data.slot,
                label: S::GAME.into(),
                saved_at: Some(data.saved_at),
                thumbnail,
            });
        }
    }
    slots.sort_by(|a, b| {
        let key = |s: &str| s.parse::<u64>().unwrap_or(u64::MAX);
        key(&a.slot).cmp(&key(&b.slot)).then(a.slot.cmp(&b.slot))
    });
    slots
}

pub(super) fn write<S: Durable>(
    slot: &str,
    snapshot: &Snapshot<S>,
    view: &View,
    png: Option<&[u8]>,
) -> io::Result<()> {
    let wait = match snapshot.pending {
        Some(Action::Save(_)) => Wait::AfterSave,
        Some(Action::Overlay) => Wait::AfterOverlay,
        Some(Action::Say(..)) => Wait::Dialogue,
        Some(Action::Menu(..)) => Wait::Menu,
        Some(Action::Pause(left)) => Wait::Pause(left),
        _ => return Err(io::Error::other("not at a save boundary")),
    };
    let root = Path::new(files::ROOT);
    fs::create_dir_all(root)?;
    // Include both saves/ and fsm/, even on a retry after a failed sync.
    for dir in root.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        crate::atomic::sync_parent(dir)?;
    }
    let path = files::path(slot);
    let old = read::<S>(&path).and_then(|s| s.image());
    files::commit(&path, png, |thumbnail| {
        let mut data = Save {
            checksum: 0,
            version: VERSION,
            game: S::GAME.into(),
            revision: S::REVISION,
            slot: slot.to_owned(),
            saved_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_secs(),
            thumbnail,
            story: &snapshot.story,
            wait,
            view: view.clone(),
        };
        data.checksum = checksum(&data)?;
        let bytes = serde_json::to_vec(&data).map_err(io::Error::other)?;
        // Non-finite floats, for example, encode as null in JSON.
        let check: Save<S> = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
        check
            .pending()
            .ok_or_else(|| io::Error::other("invalid snapshot"))?;
        Ok(bytes)
    })?;
    if let Some(image) = old {
        let _ = fs::remove_file(image);
    }
    eprintln!("fabellum: saved {slot}");
    Ok(())
}
