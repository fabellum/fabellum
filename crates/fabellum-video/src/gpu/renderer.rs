// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The renderer interface backed by the GPU session.

use super::{Gpu, Session};
use crate::assets::{character_candidates, scene_candidates};
use crate::backdrop::scene_color;
use fabellum_runtime::journal::JournalEntry;
use fabellum_runtime::render::{GalleryItem, Renderer, Style, Transform};
use macroquad::audio::play_sound_once;
use std::future::Future;

impl Renderer for Gpu {
    fn set_slot_source(&mut self, list: fn() -> Vec<fabellum_runtime::save::SlotMeta>) {
        self.slots = Some(list);
    }
    fn clear_stage(&mut self) {
        self.clear_sprites();
        self.bg = macroquad::color::colors::BLACK;
        self.scene_texture = None;
        self.menu.clear();
        self.menu_caption = None;
        self.hover = None;
        self.speaker.clear();
        self.text.clear();
        self.style = Style::default();
        self.remaining = None;
        self.overlay = None;
    }
    fn restore_dialogue(&mut self, speaker: Option<&str>, text: &str) {
        self.speaker = speaker.unwrap_or_default().into();
        self.text = text.into();
    }
    fn remaining_pause(&self) -> Option<std::time::Duration> {
        self.remaining
    }

    async fn narrate(&mut self, text: &str) {
        self.menu.clear();
        self.menu_caption = None;
        self.hover = None;
        self.speaker.clear();
        self.text = text.to_string();
        self.wait_advance().await;
    }

    async fn say(&mut self, speaker: &str, text: &str) {
        self.menu.clear();
        self.menu_caption = None;
        self.hover = None;
        self.speaker = speaker.to_string();
        self.text = text.to_string();
        self.wait_advance().await;
    }

    async fn scene(&mut self, image: &str, variant: Option<&str>, transition: Option<&str>) {
        self.set_scene(
            scene_color(image),
            &scene_candidates(image, variant),
            transition,
        )
        .await;
    }

    /// Sprite transitions (character change/exit animations) are not animated
    /// yet: the transition is accepted and the sprite switches instantly.
    async fn show(
        &mut self,
        character: &str,
        expression: Option<&str>,
        transform: Option<&Transform>,
        _transition: Option<&str>,
        zorder: Option<i32>,
    ) {
        self.place_sprite(
            character,
            &character_candidates(character, expression),
            expression,
            transform,
            zorder,
        )
        .await;
    }

    async fn scene_defined(&mut self, name: &str, path: &str, transition: Option<&str>) {
        self.set_scene(scene_color(name), &[path.to_string()], transition)
            .await;
    }

    async fn show_defined(
        &mut self,
        character: &str,
        path: &str,
        expression: Option<&str>,
        transform: Option<&Transform>,
        _transition: Option<&str>,
        zorder: Option<i32>,
    ) {
        self.place_sprite(
            character,
            &[path.to_string()],
            expression,
            transform,
            zorder,
        )
        .await;
    }

    async fn hide(&mut self, character: &str, _transition: Option<&str>) {
        self.sprites.retain(|sprite| sprite.name != character);
        self.paint_order = super::paint_order(&self.sprites);
        self.pump(4).await;
    }

    async fn choose(&mut self, caption: Option<&str>, prompts: &[&str]) -> usize {
        self.menu = prompts.iter().map(|prompt| (*prompt).to_string()).collect();
        self.menu_caption = caption.map(str::to_string);
        self.hover = None;
        self.wait_choice().await
    }

    async fn pause(&mut self) {
        // A pause changes no state: the current picture stays on screen until
        // the player advances (click, Space, or Enter).
        self.wait_advance().await;
    }

    async fn pause_for(&mut self, seconds: f64) {
        // Ren'Py parity: the pause ends when the duration elapses, but the
        // player can cut it short with a click, Space, or Enter; Esc still
        // opens the save/load overlay.
        self.wait_timed(seconds).await;
    }

    async fn overlay(&mut self) {
        // The `overlay` statement (spec §4.12): the save/load overlay opens
        // on its own and the story waits until the player is done with it.
        self.wait_overlay().await;
    }

    async fn gallery(&mut self, items: &[GalleryItem]) {
        // The `gallery` statement (spec §4.12b): the CG tiles open on their
        // own and the story waits until the player is done with them.
        self.wait_gallery(items).await;
    }

    fn set_main_menu(&mut self, on: bool) {
        // `main_menu on/off`: main-menu mode routes Esc to the quit
        // confirmation instead of the in-game save/load overlay.
        self.main_menu = on;
    }

    fn set_window_visible(&mut self, visible: bool) {
        // `window show/hide`: toggle the dialogue textbox. The text and
        // speaker are kept so a later `window show` restores the last line.
        self.window_visible = visible;
    }

    async fn play_music(&mut self, track: &str, fadeout: Option<f32>) {
        // Replaying the current track changes nothing, fade or not.
        if self.music.is_playing(track) {
            return;
        }
        // A positive fadeout crossfades: detach the outgoing track so it
        // keeps playing while the new one starts, then ramp it down.
        let outgoing = match fadeout {
            Some(seconds) if seconds > 0.0 => self.music.detach_current(),
            _ => None,
        };
        self.music.play(&mut self.sounds, track).await;
        if let Some(sound) = outgoing {
            let seconds = fadeout.unwrap_or_default();
            self.fade_out(sound, seconds).await;
        }
    }

    async fn stop_music(&mut self, fadeout: Option<f32>) {
        match fadeout {
            Some(seconds) if seconds > 0.0 => {
                if let Some(sound) = self.music.detach_current() {
                    self.fade_out(sound, seconds).await;
                }
            }
            _ => self.music.stop(),
        }
    }

    async fn play_ambient(&mut self, track: &str, fadeout: Option<f32>) {
        // Replaying the current track changes nothing, fade or not.
        if self.ambient.is_playing(track) {
            return;
        }
        // A positive fadeout crossfades: detach the outgoing track so it
        // keeps playing while the new one starts, then ramp it down.
        let outgoing = match fadeout {
            Some(seconds) if seconds > 0.0 => self.ambient.detach_current(),
            _ => None,
        };
        self.ambient.play(&mut self.sounds, track).await;
        if let Some(sound) = outgoing {
            let seconds = fadeout.unwrap_or_default();
            self.fade_out(sound, seconds).await;
        }
    }

    async fn stop_ambient(&mut self, fadeout: Option<f32>) {
        match fadeout {
            Some(seconds) if seconds > 0.0 => {
                if let Some(sound) = self.ambient.detach_current() {
                    self.fade_out(sound, seconds).await;
                }
            }
            _ => self.ambient.stop(),
        }
    }

    async fn play_sound(&mut self, path: &str) {
        if let Some(sound) = self.sounds.load(path).await {
            play_sound_once(&sound);
        }
    }

    async fn play_voice(&mut self, path: &str) {
        if let Some(sound) = self.sounds.load(path).await {
            play_sound_once(&sound);
        }
    }

    async fn set_style(&mut self, style: &Style) {
        self.style.clone_from(style);
    }

    fn preload_scene(
        &mut self,
        image: &str,
        variant: Option<&str>,
        path: Option<&str>,
    ) -> impl Future<Output = ()> {
        let candidates = match path {
            Some(path) => vec![path.to_string()],
            None => scene_candidates(image, variant),
        };
        self.textures.preload(&candidates);
        std::future::ready(())
    }

    fn preload_character(
        &mut self,
        character: &str,
        expression: Option<&str>,
        path: Option<&str>,
    ) -> impl Future<Output = ()> {
        let candidates = match path {
            Some(path) => vec![path.to_string()],
            None => character_candidates(character, expression),
        };
        self.textures.preload(&candidates);
        std::future::ready(())
    }

    fn take_save_request(&mut self) -> Option<String> {
        self.save_request.take()
    }

    fn take_load_request(&mut self) -> Option<String> {
        self.load_request.take()
    }

    fn take_rollback_request(&mut self) -> Option<usize> {
        self.rollback_request.take()
    }

    async fn rewait(&mut self) {
        // The overlay check re-waits here after writing a save, so the line
        // stays on screen instead of advancing. A scripted run has no player
        // to wait for: the pass continues at once.
        if self.smoke.session() == Session::Smoke {
            return;
        }
        self.wait_advance().await;
    }

    fn sync_journal(&mut self, entries: &[JournalEntry]) {
        self.update_journal(entries, 0);
    }

    fn update_journal(&mut self, entries: &[JournalEntry], changed_from: usize) {
        let start = changed_from.min(self.journal.len()).min(entries.len());
        self.journal.truncate(start);
        self.journal.extend_from_slice(&entries[start..]);
    }

    fn screenshot(&self) -> Option<Vec<u8>> {
        // The framebuffer is only valid until the next swap, and this runs
        // after the presented frame was already swapped out. Redraw the
        // current scene state, then read it back in the same breath so the
        // capture sees real pixels instead of an undefined (black) buffer.
        self.draw();
        let image = macroquad::texture::get_screen_data();
        // glReadPixels hands the frame back bottom-up while every other
        // image in the engine is top-down: flip the rows before encoding,
        // or the thumbnail lands mirrored on the Y axis.
        let mut pixels = image.bytes;
        crate::capture::flip_rows(&mut pixels, usize::from(image.width));
        crate::capture::encode_png(&pixels, u32::from(image.width), u32::from(image.height))
    }
}
