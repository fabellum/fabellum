// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Save slots: JSON checkpoints of story variables, the resume label, and the
//! display state (music track, backdrop, sprites on stage).
//!
//! A checkpoint stores the label the story was in, every variable, and the
//! [`Checkpoint`] snapshot — music, backdrop, and sprites — so a load rebuilds
//! the picture and soundtrack as of the save (Ren'Py keeps display state too).
//! Loading restores the variables and the checkpoint, then jumps back to the
//! label's top (saves are label-granular: transpiled code keeps no
//! instruction pointer). Slots live in `saves/<slot>.json` under the game's
//! working directory.

use std::cmp::Ordering;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The non-story half of a checkpoint: what was playing and what was on
/// stage. Stored inside the save so a load rebuilds the picture; Ren'Py keeps
/// display state in the save for the same reason.
///
/// `crate = "serde"` keeps the derive off the `extern crate` fallback path:
/// that fallback carries an `#[allow]` which would clash with the workspace's
/// forbidden lints.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(crate = "serde")]
pub struct Checkpoint {
    /// Track that was playing when the checkpoint was written, if any.
    #[serde(default)]
    pub music: Option<String>,
    /// Backdrop on screen: its image name and optional variant (`street
    /// night` → `("street", Some("night"))`).
    #[serde(default)]
    pub scene: Option<(String, Option<String>)>,
    /// Sprites on stage: character name and optional expression, in show
    /// order.
    #[serde(default)]
    pub sprites: Vec<(String, Option<String>)>,
}

/// What a loaded checkpoint knows: where the story resumes and the display
/// state to rebuild.
pub struct SaveState {
    /// Label to jump to; the story re-runs from its top.
    pub label: String,
    /// Music, backdrop, and sprites as of the save.
    pub checkpoint: Checkpoint,
}

/// Writes checkpoint `slot`: captures the variables through `capture` and
/// stores them together with `label` and the display `checkpoint`.
///
/// Failures (unwritable slot, full disk) warn on stderr and leave the story
/// running.
pub fn write(
    label: &str,
    slot: &str,
    checkpoint: &Checkpoint,
    capture: impl FnOnce(&mut Map<String, Value>),
) {
    let mut variables = Map::new();
    capture(&mut variables);
    let save = serde_json::json!({
        "label": label,
        "checkpoint": checkpoint,
        "variables": variables,
    });
    let path = slot_path(slot);
    if let Some(dir) = path.parent()
        && let Err(error) = fs::create_dir_all(dir)
    {
        eprintln!("fabellum: cannot save {slot}: {error}");
        return;
    }
    let text = match serde_json::to_string_pretty(&save) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("fabellum: cannot save {slot}: {error}");
            return;
        }
    };
    if let Err(error) = fs::write(&path, text) {
        eprintln!("fabellum: cannot save {slot}: {error}");
    } else {
        eprintln!("fabellum: saved {slot}");
    }
}

/// Reads checkpoint `slot`: restores variables through `restore` and returns
/// its state. A missing or corrupt slot warns on stderr and returns `None`,
/// leaving the story running.
pub fn read(slot: &str, restore: impl FnOnce(&Map<String, Value>)) -> Option<SaveState> {
    let path = slot_path(slot);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("fabellum: no save {slot} ({error})");
            return None;
        }
    };
    let parsed: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("fabellum: corrupt save {slot}: {error}");
            return None;
        }
    };
    let Some(label) = parsed.get("label").and_then(Value::as_str) else {
        eprintln!("fabellum: corrupt save {slot}: missing label");
        return None;
    };
    let empty = Map::new();
    let variables = parsed
        .get("variables")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let checkpoint = parsed
        .get("checkpoint")
        .and_then(|value| serde_json::from_value::<Checkpoint>(value.clone()).ok())
        .unwrap_or_default();
    restore(variables);
    eprintln!("fabellum: loaded {slot}");
    Some(SaveState {
        label: label.to_string(),
        checkpoint,
    })
}

/// Whether checkpoint `slot` exists and reads back: valid JSON with a label.
/// Stories gate their load menus on this so empty slots say so instead of
/// failing silently.
#[must_use]
pub fn has(slot: &str) -> bool {
    let Ok(text) = fs::read_to_string(slot_path(slot)) else {
        return false;
    };
    serde_json::from_str::<Value>(&text)
        .is_ok_and(|parsed| parsed.get("label").and_then(Value::as_str).is_some())
}

/// One listed checkpoint: the slot's name and the label it resumes at.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotMeta {
    /// The slot name (the file stem under `saves/`).
    pub slot: String,
    /// The label the checkpoint resumes at.
    pub label: String,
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
        listed.push(SlotMeta {
            slot: stem.to_string_lossy().to_string(),
            label: label.to_string(),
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

/// `saves/<slot>.json` under the working directory.
fn slot_path(slot: &str) -> PathBuf {
    PathBuf::from("saves").join(format!("{}.json", safe_name(slot)))
}

/// Maps a slot name to a filename-safe stem: anything outside
/// `[A-Za-z0-9_-]` becomes `_`.
fn safe_name(slot: &str) -> String {
    slot.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use serde_json::{Map, Value};

    use super::{Checkpoint, has, read, slots, write};

    /// Tests share the crate's working directory, so slots stay unique.
    fn cleanup(slot: &str) {
        let _ = fs::remove_file(format!("saves/{slot}.json"));
    }

    #[test]
    fn round_trips_label_and_every_variable_type() {
        write("start", "unit-round-trip", &Checkpoint::default(), |vars| {
            vars.insert("trust".into(), Value::from(5));
            vars.insert("rate".into(), Value::from(1.5));
            vars.insert("ready".into(), Value::from(true));
            vars.insert("title".into(), Value::from("Act I"));
        });
        let mut seen = Map::new();
        let state = read("unit-round-trip", |vars| {
            for key in ["trust", "rate", "ready", "title"] {
                if let Some(value) = vars.get(key) {
                    seen.insert(key.into(), value.clone());
                }
            }
        });
        assert_eq!(state.expect("checkpoint exists").label, "start");
        assert_eq!(seen.get("trust"), Some(&Value::from(5)));
        assert_eq!(seen.get("rate"), Some(&Value::from(1.5)));
        assert_eq!(seen.get("ready"), Some(&Value::from(true)));
        assert_eq!(seen.get("title"), Some(&Value::from("Act I")));
        cleanup("unit-round-trip");
    }

    #[test]
    fn the_display_checkpoint_rides_along_in_the_save() {
        let checkpoint = Checkpoint {
            music: Some("assets/audio/theme.wav".to_string()),
            scene: Some(("street".to_string(), Some("night".to_string()))),
            sprites: vec![("mei".to_string(), Some("happy".to_string()))],
        };
        write("mid", "unit-checkpoint", &checkpoint, |_| {});
        let state = read("unit-checkpoint", |_| {}).expect("checkpoint exists");
        assert_eq!(state.label, "mid");
        assert_eq!(state.checkpoint, checkpoint);
        cleanup("unit-checkpoint");
    }

    #[test]
    fn a_save_without_a_checkpoint_restores_defaults() {
        fs::create_dir_all("saves").expect("saves dir");
        fs::write(
            "saves/unit-legacy.json",
            r#"{"label": "mid", "variables": {}}"#,
        )
        .expect("write legacy save");
        let state = read("unit-legacy", |_| {}).expect("legacy save loads");
        assert_eq!(state.label, "mid");
        assert_eq!(state.checkpoint, Checkpoint::default());
        cleanup("unit-legacy");
    }

    #[test]
    fn has_reports_whether_a_slot_loads() {
        assert!(!has("unit-has-missing"));
        write("mid", "unit-has", &Checkpoint::default(), |_| {});
        assert!(has("unit-has"));
        cleanup("unit-has");
        fs::create_dir_all("saves").expect("saves dir");
        fs::write("saves/unit-has-corrupt.json", "{ not json").expect("write junk");
        assert!(!has("unit-has-corrupt"));
        cleanup("unit-has-corrupt");
    }

    #[test]
    fn missing_slot_restores_nothing() {
        let state = read("unit-missing-slot", |_| {});
        assert!(state.is_none());
    }

    #[test]
    fn corrupt_slot_restores_nothing() {
        fs::create_dir_all("saves").expect("saves dir");
        fs::write("saves/unit-corrupt.json", "{ not json").expect("write junk");
        let state = read("unit-corrupt", |_| {});
        assert!(state.is_none());
        cleanup("unit-corrupt");
    }

    #[test]
    fn slot_names_become_safe_filenames() {
        write("mid", "unit/weird:slot", &Checkpoint::default(), |vars| {
            vars.insert("x".into(), Value::from(1));
        });
        let path = Path::new("saves/unit_weird_slot.json");
        assert!(path.exists(), "checkpoint lands at {}", path.display());
        let state = read("unit/weird:slot", |_| {}).expect("round trip");
        assert_eq!(state.label, "mid");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn slots_list_valid_checkpoints_sorted_numerically() {
        write("act1", "1", &Checkpoint::default(), |_| {});
        write("act2", "2", &Checkpoint::default(), |_| {});
        write("act10", "10", &Checkpoint::default(), |_| {});
        fs::create_dir_all("saves").expect("saves dir");
        fs::write("saves/bad.json", "{ not json").expect("write junk");
        fs::write("saves/note.txt", "not a save").expect("write note");
        let names: Vec<(String, String)> = slots()
            .into_iter()
            .filter(|meta| ["1", "2", "10"].contains(&meta.slot.as_str()))
            .map(|meta| (meta.slot, meta.label))
            .collect();
        assert_eq!(
            names,
            vec![
                ("1".to_string(), "act1".to_string()),
                ("2".to_string(), "act2".to_string()),
                ("10".to_string(), "act10".to_string()),
            ]
        );
        for slot in ["1", "2", "10", "bad"] {
            cleanup(slot);
        }
        let _ = fs::remove_file("saves/note.txt");
    }
}
