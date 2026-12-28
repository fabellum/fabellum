// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Checkpoint state, journal updates, and replay for a running story.

use super::Game;
use crate::journal::{Journal, JournalEntry, JournalKind, Utterance};
use crate::render::Renderer;
use crate::save::{Checkpoint, Resume, Variables};

impl<R: Renderer> Game<R> {
    /// The rollback journal: every input statement the player saw (spec §4.15).
    #[must_use]
    pub fn journal(&self) -> &Journal {
        &self.journal
    }

    /// The display snapshot a checkpoint carries: the track playing, the
    /// backdrop, and the sprites on stage (Ren'Py stores display state in the
    /// save for the same reason).
    #[must_use]
    pub fn snapshot(&self) -> Checkpoint {
        Checkpoint {
            music: self.music.clone(),
            scene: self.scene.clone(),
            sprites: self.sprites.clone(),
            zorders: self.zorders.clone(),
        }
    }

    /// Restores a checkpoint's music, backdrop, and sprites — the picture and
    /// soundtrack as of the save — so a load lands on the screen it was saved
    /// from, not whatever the menu left on stage.
    pub async fn restore(&mut self, checkpoint: Checkpoint) {
        self.restore_music(checkpoint.music).await;
        if let Some((image, variant)) = &checkpoint.scene {
            self.commit_scene(image, variant.as_deref(), None).await;
        }
        self.zorders.clear();
        // A save without a backdrop has no scene command to clear the
        // old slots. Rebuild them in saved order even for returning actors.
        let previous = std::mem::take(&mut self.sprites);
        if !self.replaying() {
            for (name, _) in previous {
                self.renderer.hide(&name, None).await;
            }
        }
        for (character, expression) in &checkpoint.sprites {
            let depth = checkpoint.zorders.get(character).copied();
            self.present(character, expression.as_deref(), None, None, depth)
                .await;
        }
    }

    /// Restores the music a checkpoint captured: plays `track`, or stops when
    /// it is `None` — but only when it differs from what already plays, so a
    /// load never restarts the same track (the restart crackle included).
    pub async fn restore_music(&mut self, track: Option<String>) {
        if self.replaying() {
            return;
        }
        if track.as_ref() == self.music.as_ref() {
            return;
        }
        self.music = track;
        match self.music.as_deref() {
            Some(track) => self.renderer.play_music(track, None).await,
            None => self.renderer.stop_music(None).await,
        }
    }

    /// Rewinds the story to journal entry `target`: the journal drops
    /// everything from `target` on, and the next replay pass re-executes the
    /// story silently until `target` renders again. Story variables are the
    /// caller's responsibility — generated code resets them before calling
    /// this. The rewind prints a diagnostic line, like saves and loads do.
    pub fn rollback_to(&mut self, target: usize) {
        self.journal.truncate_to(target);
        self.journal.start_replay(target);
        self.pre_rollback_sprites = std::mem::take(&mut self.sprites);
        self.zorders.clear();
        self.call_windows.clear();
        self.renderer
            .update_journal(self.journal.entries(), self.journal.len());
        eprintln!("fabellum: rolled back to {target}");
    }

    /// Resets the journal for a load: drops everything the old run recorded
    /// and starts counting from `base`, so the new run's indices stay aligned
    /// with the checkpoint's saved base (spec §4.15b).
    ///
    /// When `resume` is `Some`, the load arms a replay to the saved utterance
    /// (counted from the resumed label's top) and hands the replay the menu
    /// picks the save recorded — the history they were made in is gone. The
    /// load also clears any sprites left over from an earlier rewind: the
    /// checkpoint rebuilds the stage, so nothing should be hidden at resume.
    pub fn reset_journal(&mut self, base: usize, resume: Option<Resume>) {
        let (point, menu_choices, after_save) = resume.map_or((None, Vec::new(), None), |resume| {
            (Some(resume.point), resume.menu_choices, resume.after_save)
        });
        self.journal.reset(base, point, menu_choices);
        if let Some(slot) = after_save {
            self.journal.resume_after_save(slot);
        }
        self.pre_rollback_sprites = Vec::new();
        self.call_windows.clear();
        self.renderer.update_journal(self.journal.entries(), 0);
    }

    /// Where a save written right now resumes: the utterance the player saved
    /// on — counted from the current label's top, because a load re-runs the
    /// label from there — plus the picks the label's earlier menus recorded,
    /// which a load replay answers instead of re-asking. `None` before the
    /// label's first utterance: a load then runs the label from the top.
    ///
    /// When the player saves while a menu is displayed, the resume point is the
    /// utterance **before** the menu, not the menu itself. This ensures the
    /// dialogue leading up to the menu is replayed and displayed, giving the
    /// player the context they need to make a choice. The menu itself will be
    /// replayed as a live utterance and wait for input normally.
    #[must_use]
    pub(crate) fn label_resume(&self, script_slot: Option<&str>) -> Option<Resume> {
        let point = self.label_utterances.checked_sub(1)?;

        // If the last utterance is a menu, resume at the utterance before it.
        // This ensures the dialogue before the menu is displayed on load.
        let last_is_menu = self
            .journal
            .entries()
            .last()
            .is_some_and(|entry| entry.kind == JournalKind::Menu);
        // A script save in a chosen branch must consume the menu pick.
        // An overlay save still belongs to the pending input.
        let after_save = script_slot.filter(|_| last_is_menu);
        let point = match (last_is_menu, after_save) {
            (true, Some(_)) => self.label_utterances,
            (true, None) => point.saturating_sub(1),
            _ => point,
        };

        Some(Resume {
            after_save: after_save.map(str::to_owned),
            point,
            menu_choices: self.label_menu_choices(point),
        })
    }

    pub(crate) fn suppress_save(&mut self, slot: &str) -> bool {
        self.journal.suppress_save(slot)
    }

    /// The player's picks for the current label's menus before utterance
    /// `point`, in order — the menus a load replay suppresses.
    fn label_menu_choices(&self, point: usize) -> Vec<usize> {
        let start = self.label_base.min(self.journal.len());
        let end = start.saturating_add(point).min(self.journal.len());
        self.journal.entries()[start..end]
            .iter()
            .filter(|entry| entry.kind == JournalKind::Menu)
            .filter_map(|entry| entry.choice)
            .collect()
    }

    /// Records the story state at the moment `label` begins. Generated code
    /// calls this at a label's top when the label saves, so a save written
    /// inside the label can carry the entry state beside its save-point
    /// variables.
    pub fn remember_label_entry(&mut self, label: &str, variables: Variables) {
        self.label_entries.insert(label.to_string(), variables);
    }

    /// The entry state `label` marked, if any; a save written inside `label`
    /// stores it beside the save-point variables, and a load restores it
    /// before replaying the label.
    #[must_use]
    pub fn label_entry(&self, label: &str) -> Option<&Variables> {
        self.label_entries.get(label)
    }

    /// Takes the renderer's pending save request (the slot its overlay asked
    /// to save to), clearing it; renderers without an overlay report none.
    #[must_use]
    pub fn take_save_request(&mut self) -> Option<String> {
        self.renderer.take_save_request()
    }

    /// Takes the renderer's pending load request (the slot its overlay asked
    /// to load from), clearing it; renderers without an overlay report none.
    #[must_use]
    pub fn take_load_request(&mut self) -> Option<String> {
        self.renderer.take_load_request()
    }

    /// Takes the renderer's pending rollback request (the journal index its
    /// overlay asked to rewind to), clearing it; renderers without an overlay
    /// report none.
    #[must_use]
    pub fn take_rollback_request(&mut self) -> Option<usize> {
        self.renderer.take_rollback_request()
    }

    /// Re-waits at the current story point: the generated overlay check calls
    /// this right after writing a save, so saving never advances the story —
    /// the player keeps reading the line they saved on. Renderers without a
    /// window return immediately.
    pub async fn rewait(&mut self) {
        self.renderer.rewait().await;
    }

    /// Grabs the current frame as PNG bytes (the save thumbnail); renderers
    /// without a window report none.
    #[must_use]
    pub fn screenshot(&self) -> Option<Vec<u8>> {
        self.renderer.screenshot()
    }

    /// Announces an input statement to the journal and reports whether it
    /// renders now: a rewind replay suppresses everything before the target
    /// and re-syncs the display at the target itself (spec §4.15).
    pub(super) async fn announce(&mut self, entry: JournalEntry) -> bool {
        // The label window counts every utterance, suppressed ones included:
        // a load replay re-executes them all, so the saved position — and the
        // menu picks before it — are indices in that full count.
        self.label_utterances += 1;
        let utterance = self.journal.begin(entry);
        if utterance == Utterance::Suppressed {
            return false;
        }
        if utterance == Utterance::Resumed {
            self.sync_display().await;
        }
        self.renderer
            .update_journal(self.journal.entries(), self.journal.len() - 1);
        true
    }

    /// Rebuilds the picture at the rewind target once replay gets there:
    /// repaint the backdrop, hide the sprites from before the rollback, and
    /// present the target's own sprites. Music is not touched.
    async fn sync_display(&mut self) {
        // Capture the target's sprites before repainting the backdrop: the
        // scene commit empties the stage, so reading the set afterwards would
        // always come up empty and drop the target's own sprites.
        let target = self.sprites.clone();
        let depths = std::mem::take(&mut self.zorders);
        let scene = self.scene.clone();
        if let Some((image, variant)) = &scene {
            self.commit_scene(image, variant.as_deref(), None).await;
        }
        let stale = std::mem::take(&mut self.pre_rollback_sprites);
        for (character, _) in &stale {
            self.renderer.hide(character, None).await;
        }
        for (character, expression) in &target {
            let depth = depths.get(character).copied();
            self.present(character, expression.as_deref(), None, None, depth)
                .await;
        }
    }

    /// True while a rewind replay is running: renderer calls stay silent so
    /// the story re-executes without flickering the screen.
    pub(super) fn replaying(&self) -> bool {
        self.journal.is_replaying()
    }
}
