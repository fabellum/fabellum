// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Save slots: JSON checkpoints of story variables, the resume label, and the
//! display state (music track, backdrop, sprites on stage).
//!
//! A checkpoint stores the label the story was in, every variable, and the
//! [`Checkpoint`] snapshot — music, backdrop, and sprites — so a load rebuilds
//! the picture and soundtrack as of the save (Ren'Py keeps display state too).
//! Loading restores the variables and the checkpoint, then jumps back to the
//! label and replays to the [`Resume`] point: the utterance the player saved
//! on renders again and the story continues from there. Saves written before
//! resume points existed (and saves taken before the label's first utterance)
//! carry no point, so the load runs the label from the top.
//!
//! A save also carries the label's entry state — the variables as of the
//! label's top — and the load restores that before replaying, so the
//! replayed prefix's side effects apply exactly once instead of on top of the
//! save-point state. Saves written before entry marks existed restore the
//! save-point variables, the legacy behaviour. Slots live in
//! `saves/<slot>.json` under the game's working directory, stamped with
//! `saved_at` (Unix seconds) and paired with an optional `saves/<slot>.png`
//! thumbnail of the frame at save time.

mod listing;
mod naming;

pub use listing::{SlotMeta, has, slots};

use std::fs;
use std::io::ErrorKind;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{game::Game, render::Renderer};
use naming::{read_path, slot_path, thumbnail_path};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The story variables in a checkpoint, keyed by their names in the script.
pub type Variables = Map<String, Value>;

/// Script-specific checkpoint data. Generated stories implement this once.
pub trait CheckpointStory {
    /// Copies the current variables into a checkpoint.
    fn capture(&self, variables: &mut Variables);

    /// Restores variables present in the checkpoint.
    fn restore(&mut self, variables: &Variables);

    /// Reinitializes variables before replaying the story for rollback.
    fn reset(&mut self);
}

impl CheckpointStory for () {
    fn capture(&self, _variables: &mut Variables) {}
    fn restore(&mut self, _variables: &Variables) {}
    fn reset(&mut self) {}
}

/// What a save extracts from the story: the variables as of the save, and —
/// when the label marked one at its entry — the entry state the load restores
/// before replaying.
pub struct Capture {
    /// Variables as of the save.
    pub variables: Variables,
    /// Story state as of the label's entry, if the label marked one.
    pub entry: Option<Variables>,
}

/// Records the story state at the moment `label` begins. Generated code
/// calls this at a label's top when the label saves: a save written inside
/// the label then stores this entry state beside the save-point variables,
/// and a load restores it before replaying, so the replayed prefix's side
/// effects apply exactly once.
pub fn mark_label_entry(game: &mut Game<impl Renderer>, label: &str, story: &impl CheckpointStory) {
    let mut variables = Map::new();
    story.capture(&mut variables);
    game.remember_label_entry(label, variables);
}

/// Saves the current story and display state in the given slot.
pub fn write_story(
    game: &mut Game<impl Renderer>,
    label: &str,
    slot: &str,
    story: &impl CheckpointStory,
) {
    if !game.suppress_save(slot) {
        capture_story(
            game,
            label,
            slot,
            story,
            game.label_resume(Some(slot)).as_ref(),
        );
    }
}

fn capture_story(
    game: &Game<impl Renderer>,
    label: &str,
    slot: &str,
    story: &impl CheckpointStory,
    resume: Option<&Resume>,
) {
    let entry = game.label_entry(label).cloned();
    write(
        label,
        slot,
        &game.snapshot(),
        game.journal().base(),
        resume,
        |payload| {
            story.capture(&mut payload.variables);
            payload.entry = entry;
        },
        game.screenshot(),
    );
}

/// Restores a slot and schedules its label. Returns whether the slot loaded:
/// a slot whose label the story does not know is refused — with a warning —
/// before anything is touched, leaving the story running where it was.
pub async fn load_story(
    game: &mut Game<impl Renderer>,
    slot: &str,
    story: &mut impl CheckpointStory,
) -> bool {
    let Some(state) = read(slot) else {
        return false;
    };
    if !game.knows_label(&state.label) {
        eprintln!(
            "fabellum: cannot load {slot}: unknown label `{}`",
            state.label
        );
        return false;
    }
    eprintln!("fabellum: loaded {slot}");
    story.restore(&state.variables);
    game.restore(state.checkpoint).await;
    game.reset_journal(state.journal_base, state.resume);
    game.jump(&state.label);
    true
}

/// Handles requests at an input point. Returns whether the current label
/// should exit to let the dispatcher resume a loaded or rewound story.
pub async fn handle_overlay(
    game: &mut Game<impl Renderer>,
    label: &str,
    story: &mut impl CheckpointStory,
) -> bool {
    // Re-wait at this input point so another save captures the same checkpoint.
    while let Some(slot) = game.take_save_request() {
        capture_story(game, label, &slot, story, game.label_resume(None).as_ref());
        game.rewait().await;
    }
    if let Some(slot) = game.take_load_request()
        && load_story(game, &slot, story).await
    {
        return true;
    }
    if let Some(target) = game.take_rollback_request() {
        story.reset();
        game.rollback_to(target);
        game.begin("start");
        return true;
    }
    false
}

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
    /// Explicit sprite depths by character. Older saves use the default layer.
    #[serde(default, skip_serializing_if = "std::collections::HashMap::is_empty")]
    pub zorders: std::collections::HashMap<String, i32>,
}

/// Where a loaded story picks up: the utterance to re-render and the menu
/// picks the replay answers its suppressed menus with.
///
/// A load re-runs the saved label from its top; the replay suppresses the
/// input statements before `point`, renders the one at `point` — the line the
/// player saved on — and continues live from there. Menus before `point` never
/// reach the player again, so the save carries their recorded picks: the
/// journal history they were made in was cleared with the old run.
///
/// `crate = "serde"` keeps the derive off the `extern crate` fallback path
/// (see [`Checkpoint`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "serde")]
pub struct Resume {
    /// A selected branch resumes immediately after this script save.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_save: Option<String>,
    /// Input-statement index within the resumed label to re-render; the
    /// statements before it replay silently.
    pub point: usize,
    /// Picks for the label's menus before `point`, in order; a load replay
    /// answers its suppressed menus with them.
    #[serde(default)]
    pub menu_choices: Vec<usize>,
}

/// What a loaded checkpoint knows: where the story resumes, the display state
/// to rebuild, and the journal position to resume at.
pub struct SaveState {
    /// Label to jump to; the story re-runs from its top, replaying to the
    /// `resume` point.
    pub label: String,
    /// Music, backdrop, and sprites as of the save.
    pub checkpoint: Checkpoint,
    /// Journal entry count when the save was written; a load resumes the
    /// journal here so rewind indices stay aligned across the load. Saves
    /// written before journal checkpoints existed carry 0.
    pub journal_base: usize,
    /// The utterance the load replays to; `None` for saves written before
    /// resume points existed, so the load runs the label from the top.
    pub resume: Option<Resume>,
    /// The story variables to restore: the label's entry state when the save
    /// carries one, else the save-point variables. The caller validates the
    /// label against the story before restoring them.
    pub variables: Variables,
}

/// Writes checkpoint `slot`: captures the variables through `capture` —
/// together with the label's entry state when the label marked one — and
/// stores them with `label`, the display `checkpoint`, the journal position
/// `journal_base`, the [`Resume`] point the load replays to, and a `saved_at`
/// timestamp. `thumbnail` (PNG bytes) lands beside the slot as
/// `saves/<slot>.png` for the overlay's pictures; a save without one removes
/// a stale picture left by a previous save in the same slot.
///
/// The JSON is staged in `saves/<slot>.json.tmp` and renamed over the slot,
/// so a reader never sees a half-written save and an interrupted write
/// leaves the previous save intact.
///
/// Failures (unwritable slot, full disk) warn on stderr and leave the story
/// running; a thumbnail that will not write never sinks the save itself.
pub fn write(
    label: &str,
    slot: &str,
    checkpoint: &Checkpoint,
    journal_base: usize,
    resume: Option<&Resume>,
    capture: impl FnOnce(&mut Capture),
    thumbnail: Option<Vec<u8>>,
) {
    let mut payload = Capture {
        variables: Map::new(),
        entry: None,
    };
    capture(&mut payload);
    let mut save = serde_json::json!({
        "label": label,
        "saved_at": now_secs(),
        "journal_base": journal_base,
        "checkpoint": checkpoint,
        "variables": payload.variables,
    });
    // The entry state rides beside the save-point variables when the label
    // marked one: the load restores it before replaying, so the replayed
    // prefix's side effects apply exactly once.
    if let Some(entry) = payload.entry
        && let Ok(value) = serde_json::to_value(&entry)
    {
        save["label_entry"] = value;
    }
    // A save with no resume point keeps the exact shape legacy saves had: the
    // load runs the label from the top.
    if let Some(resume) = resume
        && let Ok(value) = serde_json::to_value(resume)
    {
        save["resume"] = value;
    }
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
    // Stage the JSON in a temp file and rename it over the slot: a reader
    // never sees a half-written save, and a write interrupted mid-way
    // leaves the previous save intact. Reads ignore `.tmp` files, so the
    // stage is harmless litter; a failed rename cleans it up.
    let mut temp = path.as_os_str().to_os_string();
    temp.push(".tmp");
    if let Err(error) = fs::write(&temp, &text) {
        eprintln!("fabellum: cannot save {slot}: {error}");
        return;
    }
    if let Err(error) = fs::rename(&temp, &path) {
        eprintln!("fabellum: cannot save {slot}: {error}");
        let _ = fs::remove_file(&temp);
        return;
    }
    match thumbnail {
        Some(bytes) => {
            if let Err(error) = fs::write(thumbnail_path(slot), bytes) {
                eprintln!("fabellum: cannot save thumbnail for {slot}: {error}");
            }
        }
        // An overwrite without a thumbnail must not keep the previous
        // picture: the overlay would list the stale frame as current.
        None => {
            if let Err(error) = fs::remove_file(thumbnail_path(slot))
                && error.kind() != ErrorKind::NotFound
            {
                eprintln!("fabellum: cannot clear thumbnail for {slot}: {error}");
            }
        }
    }
    eprintln!("fabellum: saved {slot}");
}

/// Reads checkpoint `slot` and returns its state without touching the story:
/// the caller validates the label against the story, then restores
/// [`SaveState::variables`]. A missing or corrupt slot warns on stderr and
/// returns `None`, leaving the story running.
pub fn read(slot: &str) -> Option<SaveState> {
    let path = read_path(slot);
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
    // The load restores the entry state when the save carries one: the
    // replay then re-derives the save-point state exactly once. Absent means
    // a save from before entry marks existed — restore the save-point state.
    let entry = parsed.get("label_entry").and_then(Value::as_object);
    let checkpoint = parsed
        .get("checkpoint")
        .and_then(|value| serde_json::from_value::<Checkpoint>(value.clone()).ok())
        .unwrap_or_default();
    let journal_base = parsed
        .get("journal_base")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .try_into()
        .unwrap_or(0);
    // Absent, null, or unparsable all mean "no resume point": the load runs
    // the label from the top, exactly like a save from before resume points.
    let resume = parsed
        .get("resume")
        .and_then(|value| serde_json::from_value::<Resume>(value.clone()).ok());
    let variables = entry.unwrap_or(variables).clone();
    Some(SaveState {
        label: label.to_string(),
        checkpoint,
        journal_base,
        resume,
        variables,
    })
}

/// Seconds since the Unix epoch; 0 when the clock predates 1970.
fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use serde_json::Value;

    use crate::{block_on, game::Game};

    use super::{
        Checkpoint, CheckpointStory, Resume, Variables, has, load_story, mark_label_entry, naming,
        read, slots, write, write_story,
    };

    /// Tests share the crate's working directory, so slots stay unique.
    fn cleanup(slot: &str) {
        let _ = fs::remove_file(format!("saves/{slot}.json"));
        let _ = fs::remove_file(format!("saves/{slot}.png"));
    }

    #[test]
    fn round_trips_label_and_every_variable_type() {
        write(
            "start",
            "unit-round-trip",
            &Checkpoint::default(),
            0,
            None,
            |payload| {
                payload.variables.insert("trust".into(), Value::from(5));
                payload.variables.insert("rate".into(), Value::from(1.5));
                payload.variables.insert("ready".into(), Value::from(true));
                payload
                    .variables
                    .insert("title".into(), Value::from("Act I"));
            },
            None,
        );
        let state = read("unit-round-trip").expect("checkpoint exists");
        assert_eq!(state.label, "start");
        assert_eq!(state.variables.get("trust"), Some(&Value::from(5)));
        assert_eq!(state.variables.get("rate"), Some(&Value::from(1.5)));
        assert_eq!(state.variables.get("ready"), Some(&Value::from(true)));
        assert_eq!(state.variables.get("title"), Some(&Value::from("Act I")));
        cleanup("unit-round-trip");
    }

    #[test]
    fn the_display_checkpoint_rides_along_in_the_save() {
        let checkpoint = Checkpoint {
            music: Some("assets/audio/theme.wav".to_string()),
            scene: Some(("street".to_string(), Some("night".to_string()))),
            sprites: vec![("mei".to_string(), Some("happy".to_string()))],
            zorders: [("mei".to_owned(), -2)].into(),
        };
        write("mid", "unit-checkpoint", &checkpoint, 2, None, |_| {}, None);
        let state = read("unit-checkpoint").expect("checkpoint exists");
        assert_eq!(state.label, "mid");
        assert_eq!(state.checkpoint, checkpoint);
        assert_eq!(state.journal_base, 2);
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
        let state = read("unit-legacy").expect("legacy save loads");
        assert_eq!(state.label, "mid");
        assert_eq!(state.checkpoint, Checkpoint::default());
        assert_eq!(state.journal_base, 0);
        cleanup("unit-legacy");
    }

    #[test]
    fn has_reports_whether_a_slot_loads() {
        assert!(!has("unit-has-missing"));
        write(
            "mid",
            "unit-has",
            &Checkpoint::default(),
            0,
            None,
            |_| {},
            None,
        );
        assert!(has("unit-has"));
        cleanup("unit-has");
        fs::create_dir_all("saves").expect("saves dir");
        fs::write("saves/unit-has-corrupt.json", "{ not json").expect("write junk");
        assert!(!has("unit-has-corrupt"));
        cleanup("unit-has-corrupt");
    }

    #[test]
    fn missing_slot_restores_nothing() {
        let state = read("unit-missing-slot");
        assert!(state.is_none());
    }

    /// A save carries the label and the journal position it was written at.
    #[test]
    fn a_save_records_the_label_and_its_journal_position() {
        write(
            "opening",
            "unit-point",
            &Checkpoint::default(),
            42,
            None,
            |_| {},
            None,
        );
        let state = read("unit-point").expect("checkpoint exists");
        assert_eq!(state.label, "opening");
        assert_eq!(state.journal_base, 42);
        cleanup("unit-point");
    }

    /// A save written before journal checkpoints existed carries position 0,
    /// so the load falls back to jumping to the label's top.
    #[test]
    fn a_legacy_save_carries_the_first_position() {
        fs::create_dir_all("saves").expect("saves dir");
        fs::write(
            "saves/unit-legacy-point.json",
            r#"{"label": "opening", "variables": {}}"#,
        )
        .expect("write legacy save");
        let state = read("unit-legacy-point").expect("legacy save loads");
        assert_eq!(state.label, "opening");
        assert_eq!(state.journal_base, 0);
        assert_eq!(state.resume, None);
        cleanup("unit-legacy-point");
    }

    /// A save carries the utterance its load replays to, and the menu picks
    /// the replay answers its suppressed menus with.
    #[test]
    fn a_save_records_where_the_load_resumes() {
        let resume = Resume {
            after_save: None,
            point: 1,
            menu_choices: vec![0, 1],
        };
        write(
            "opening",
            "unit-resume",
            &Checkpoint::default(),
            2,
            Some(&resume),
            |_| {},
            None,
        );
        let state = read("unit-resume").expect("checkpoint exists");
        assert_eq!(state.resume, Some(resume));
        cleanup("unit-resume");
    }

    /// A save without a resume point keeps the legacy shape: no `resume` key
    /// in the file at all.
    #[test]
    fn a_save_without_a_resume_point_writes_no_key() {
        write(
            "opening",
            "unit-no-resume",
            &Checkpoint::default(),
            0,
            None,
            |_| {},
            None,
        );
        let text = fs::read_to_string("saves/unit-no-resume.json").expect("save exists");
        let parsed: Value = serde_json::from_str(&text).expect("valid JSON");
        assert!(parsed.get("resume").is_none(), "unexpected resume key");
        cleanup("unit-no-resume");
    }

    #[test]
    fn corrupt_slot_restores_nothing() {
        fs::create_dir_all("saves").expect("saves dir");
        fs::write("saves/unit-corrupt.json", "{ not json").expect("write junk");
        let state = read("unit-corrupt");
        assert!(state.is_none());
        cleanup("unit-corrupt");
    }

    #[test]
    fn slot_names_become_safe_filenames() {
        write(
            "mid",
            "unit/weird:slot",
            &Checkpoint::default(),
            0,
            None,
            |payload| {
                payload.variables.insert("x".into(), Value::from(1));
            },
            None,
        );
        let path = naming::slot_path("unit/weird:slot");
        assert!(path.exists(), "checkpoint lands at {}", path.display());
        assert_eq!(
            path,
            Path::new("saves/unit%2Fweird%3Aslot.json"),
            "unexpected slot filename"
        );
        let state = read("unit/weird:slot").expect("round trip");
        assert_eq!(state.label, "mid");
        let _ = fs::remove_file(path);
    }

    /// Slots whose names differ only in non-ASCII characters must not
    /// collapse into one file: «да» and «ок» keep their own saves.
    #[test]
    fn non_ascii_slots_keep_their_own_files() {
        write(
            "act-yes",
            "да",
            &Checkpoint::default(),
            0,
            None,
            |payload| {
                payload.variables.insert("who".into(), Value::from("yes"));
            },
            Some(vec![1u8; 16]),
        );
        write(
            "act-ok",
            "ок",
            &Checkpoint::default(),
            0,
            None,
            |payload| {
                payload.variables.insert("who".into(), Value::from("ok"));
            },
            Some(vec![2u8; 16]),
        );
        assert!(has("да"));
        assert!(has("ок"));
        assert_eq!(
            fs::read(naming::thumbnail_path("да")).expect("да thumbnail"),
            vec![1u8; 16]
        );
        assert_eq!(
            fs::read(naming::thumbnail_path("ок")).expect("ок thumbnail"),
            vec![2u8; 16]
        );
        let state = read("да").expect("да loads");
        assert_eq!(state.label, "act-yes");
        assert_eq!(state.variables.get("who"), Some(&Value::from("yes")));
        let mut listed: Vec<String> = slots()
            .into_iter()
            .map(|meta| meta.slot)
            .filter(|slot| slot == "да" || slot == "ок")
            .collect();
        listed.sort();
        assert_eq!(listed, vec!["да".to_string(), "ок".to_string()]);
        for slot in ["да", "ок"] {
            let _ = fs::remove_file(naming::slot_path(slot));
        }
    }

    /// A slot written under the old underscore-sanitized name still loads:
    /// the new encoding only changes where saves are written from now on.
    #[test]
    fn legacy_sanitized_slot_names_still_load() {
        fs::create_dir_all("saves").expect("saves dir");
        fs::write(
            "saves/unit_old_slot.json",
            r#"{"label": "mid", "variables": {}}"#,
        )
        .expect("write legacy save");
        let state = read("unit/old:slot").expect("legacy save loads");
        assert_eq!(state.label, "mid");
        fs::remove_file("saves/unit_old_slot.json").expect("cleanup");
    }

    #[test]
    fn slots_list_valid_checkpoints_sorted_numerically() {
        write("act1", "1", &Checkpoint::default(), 0, None, |_| {}, None);
        write("act2", "2", &Checkpoint::default(), 0, None, |_| {}, None);
        write("act10", "10", &Checkpoint::default(), 0, None, |_| {}, None);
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

    #[test]
    fn write_stamps_the_save_with_the_current_time() {
        write(
            "start",
            "unit-stamp",
            &Checkpoint::default(),
            0,
            None,
            |_| {},
            None,
        );
        let text = fs::read_to_string("saves/unit-stamp.json").expect("save exists");
        let parsed: Value = serde_json::from_str(&text).expect("valid JSON");
        let stamp = parsed
            .get("saved_at")
            .and_then(Value::as_u64)
            .expect("saved_at stamp");
        // Somewhere between 2024-01-01 and 2100-01-01: a real clock reading.
        assert!(stamp > 1_704_067_200, "stamp looks unset: {stamp}");
        assert!(stamp < 4_102_444_800, "stamp is far future: {stamp}");
        cleanup("unit-stamp");
    }

    #[test]
    fn write_stores_the_thumbnail_beside_the_slot() {
        let pixels = vec![7u8; 16];
        write(
            "start",
            "unit-thumb",
            &Checkpoint::default(),
            0,
            None,
            |_| {},
            Some(pixels.clone()),
        );
        let bytes = fs::read("saves/unit-thumb.png").expect("thumbnail exists");
        assert_eq!(bytes, pixels);
        cleanup("unit-thumb");
    }

    #[test]
    fn write_without_a_thumbnail_leaves_no_picture() {
        write(
            "start",
            "unit-nothumb",
            &Checkpoint::default(),
            0,
            None,
            |_| {},
            None,
        );
        assert!(!Path::new("saves/unit-nothumb.png").exists());
        cleanup("unit-nothumb");
    }

    /// A slot overwritten without a thumbnail must not keep the previous
    /// picture: the overlay would list the stale frame as the current one.
    #[test]
    fn overwriting_a_slot_without_a_thumbnail_removes_the_stale_picture() {
        write(
            "start",
            "unit-stale",
            &Checkpoint::default(),
            0,
            None,
            |_| {},
            Some(vec![7u8; 16]),
        );
        assert!(Path::new("saves/unit-stale.png").exists());
        write(
            "mid",
            "unit-stale",
            &Checkpoint::default(),
            0,
            None,
            |_| {},
            None,
        );
        assert!(
            !Path::new("saves/unit-stale.png").exists(),
            "stale thumbnail survived the overwrite"
        );
        let state = read("unit-stale").expect("slot still loads");
        assert_eq!(state.label, "mid");
        cleanup("unit-stale");
    }

    /// The JSON write is staged in a temp file and renamed over the slot, so
    /// a reader never sees a half-written save; the stage must not litter.
    #[test]
    fn a_successful_write_leaves_no_temp_file_beside_the_slot() {
        write(
            "start",
            "unit-atomic",
            &Checkpoint::default(),
            0,
            None,
            |_| {},
            None,
        );
        let strays: Vec<String> = fs::read_dir("saves")
            .expect("saves dir")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| {
                name.starts_with("unit-atomic")
                    && Path::new(name)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("tmp"))
            })
            .collect();
        assert!(strays.is_empty(), "temp files left behind: {strays:?}");
        cleanup("unit-atomic");
    }

    /// A stray truncated temp file beside a slot — the trace of a write
    /// interrupted mid-way — must not disturb reads or listings: only the
    /// `.json` file is a save, and the previous save stays intact.
    #[test]
    fn a_stray_temp_file_beside_a_slot_does_not_disturb_reads() {
        write(
            "start",
            "unit-stray",
            &Checkpoint::default(),
            0,
            None,
            |_| {},
            Some(vec![7u8; 16]),
        );
        fs::write("saves/unit-stray.json.tmp", "{\"label\": \"corrupt").expect("stray temp file");
        let state = read("unit-stray").expect("slot still loads");
        assert_eq!(state.label, "start");
        let meta = slots()
            .into_iter()
            .find(|meta| meta.slot == "unit-stray")
            .expect("slot listed");
        assert_eq!(meta.thumbnail.as_deref(), Some("saves/unit-stray.png"));
        let _ = fs::remove_file("saves/unit-stray.json.tmp");
        cleanup("unit-stray");
    }

    #[test]
    fn slots_report_the_stamp_and_thumbnail() {
        write(
            "act1",
            "unit-meta",
            &Checkpoint::default(),
            0,
            None,
            |_| {},
            Some(vec![7u8; 16]),
        );
        let meta = slots()
            .into_iter()
            .find(|meta| meta.slot == "unit-meta")
            .expect("slot listed");
        assert!(meta.saved_at.is_some(), "stamp missing");
        assert_eq!(meta.thumbnail.as_deref(), Some("saves/unit-meta.png"));
        cleanup("unit-meta");
    }

    #[test]
    fn legacy_saves_list_without_stamp_or_thumbnail() {
        fs::create_dir_all("saves").expect("saves dir");
        fs::write(
            "saves/unit-legacy-list.json",
            r#"{"label": "mid", "variables": {}}"#,
        )
        .expect("write legacy save");
        let meta = slots()
            .into_iter()
            .find(|meta| meta.slot == "unit-legacy-list")
            .expect("legacy save listed");
        assert_eq!(meta.saved_at, None);
        assert_eq!(meta.thumbnail, None);
        cleanup("unit-legacy-list");
    }

    /// A story whose only variable is a score, so entry-state tests can move
    /// it between marking the label and writing the save.
    #[derive(Default)]
    struct ScoreStory {
        score: i64,
    }

    impl CheckpointStory for ScoreStory {
        fn capture(&self, variables: &mut Variables) {
            variables.insert("score".into(), Value::from(self.score));
        }
        fn restore(&mut self, variables: &Variables) {
            self.score = variables
                .get("score")
                .and_then(Value::as_i64)
                .unwrap_or_default();
        }
        fn reset(&mut self) {
            self.score = 0;
        }
    }

    /// A save stores the label's entry state beside the save-point variables,
    /// and the load restores the entry state: the replay re-derives the save
    /// point from it, so the replayed prefix applies exactly once.
    #[test]
    fn a_save_stores_the_label_entry_beside_the_save_point_variables() {
        write(
            "start",
            "unit-entry",
            &Checkpoint::default(),
            0,
            None,
            |payload| {
                payload.variables.insert("score".into(), Value::from(1));
                payload.entry = serde_json::json!({"score": 0}).as_object().cloned();
            },
            None,
        );
        let text = fs::read_to_string("saves/unit-entry.json").expect("save exists");
        let parsed: Value = serde_json::from_str(&text).expect("valid JSON");
        assert_eq!(parsed["variables"]["score"], Value::from(1));
        assert_eq!(parsed["label_entry"]["score"], Value::from(0));
        let state = read("unit-entry").expect("checkpoint exists");
        assert_eq!(state.label, "start");
        assert_eq!(state.variables.get("score"), Some(&Value::from(0)));
        cleanup("unit-entry");
    }

    /// A save without an entry snapshot restores the save-point variables —
    /// the legacy load behaviour for saves written before entry marks.
    #[test]
    fn a_save_without_an_entry_snapshot_restores_the_save_point_variables() {
        write(
            "start",
            "unit-no-entry",
            &Checkpoint::default(),
            0,
            None,
            |payload| {
                payload.variables.insert("score".into(), Value::from(1));
            },
            None,
        );
        let text = fs::read_to_string("saves/unit-no-entry.json").expect("save exists");
        let parsed: Value = serde_json::from_str(&text).expect("valid JSON");
        assert!(parsed.get("label_entry").is_none(), "unexpected entry key");
        let state = read("unit-no-entry").expect("checkpoint exists");
        assert_eq!(state.variables.get("score"), Some(&Value::from(1)));
        cleanup("unit-no-entry");
    }

    /// A save pointing at a label the story never registered is refused
    /// before anything is touched: no variables restored, no jump scheduled —
    /// the game keeps running where it was instead of stranding the player.
    #[test]
    fn a_save_pointing_at_an_unknown_label_is_refused() {
        write(
            "nowhere",
            "unit-ghost",
            &Checkpoint::default(),
            0,
            None,
            |payload| {
                payload.variables.insert("score".into(), Value::from(99));
            },
            None,
        );
        let mut game = Game::new();
        game.register_labels(&["start"]);
        let mut story = ScoreStory::default();
        assert!(!block_on(load_story(&mut game, "unit-ghost", &mut story)));
        assert_eq!(story.score, 0, "refused load restored story variables");
        assert!(game.take_label().is_none(), "refused load scheduled a jump");
        cleanup("unit-ghost");
    }

    /// The control for the refusal: a save pointing at a registered label
    /// restores its variables and schedules its label.
    #[test]
    fn a_save_pointing_at_a_registered_label_loads() {
        write(
            "mid",
            "unit-known",
            &Checkpoint::default(),
            0,
            None,
            |payload| {
                payload.variables.insert("score".into(), Value::from(5));
            },
            None,
        );
        let mut game = Game::new();
        game.register_labels(&["mid"]);
        let mut story = ScoreStory::default();
        assert!(block_on(load_story(&mut game, "unit-known", &mut story)));
        assert_eq!(story.score, 5);
        assert_eq!(game.take_label().as_deref(), Some("mid"));
        cleanup("unit-known");
    }

    /// Marking a label records the story state at its top; a save written
    /// inside the label carries that entry state beside the save-point
    /// variables (entry 0, save point 1 — the AUD-04 pair).
    #[test]
    fn a_marked_label_entry_rides_along_in_the_save() {
        let mut game = Game::new();
        let mut story = ScoreStory::default();
        mark_label_entry(&mut game, "start", &story);
        story.score = 1;
        write_story(&mut game, "start", "unit-marked", &story);
        let text = fs::read_to_string("saves/unit-marked.json").expect("save exists");
        let parsed: Value = serde_json::from_str(&text).expect("valid JSON");
        assert_eq!(parsed["label_entry"]["score"], Value::from(0));
        assert_eq!(parsed["variables"]["score"], Value::from(1));
        cleanup("unit-marked");
    }
}
