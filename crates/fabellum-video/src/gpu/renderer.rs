// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The renderer interface backed by the GPU session.

use super::Gpu;
use crate::assets::{character_candidates, scene_candidates};
use crate::audio::OneShot;
use crate::backdrop::scene_color;
use fabellum_runtime::journal::JournalEntry;
use fabellum_runtime::render::{Composite, GalleryItem, Renderer, ShowCue, Style};
use std::future::Future;

impl Renderer for Gpu {
    async fn wait_for_storage<T>(&mut self, work: impl Future<Output = T>) -> T {
        use std::task::{Context, Poll, Waker};
        let mut work = std::pin::pin!(work);
        loop {
            if let Poll::Ready(value) = work.as_mut().poll(&mut Context::from_waker(Waker::noop()))
            {
                return value;
            }
            self.draw();
            macroquad::window::next_frame().await;
            self.poll_textures();
        }
    }

    fn set_slot_source(&mut self, list: fn() -> Vec<fabellum_runtime::save::SlotMeta>) {
        self.slots = Some(list);
    }
    fn clear_stage(&mut self) {
        self.clear_sprites();
        self.screens.clear();
        self.bg = macroquad::color::colors::BLACK;
        self.scene_texture = None;
        self.menu.clear();
        self.menu_caption = None;
        self.hover = None;
        self.speaker.clear();
        self.dialogue.clear();
        self.style = Style::default();
        self.remaining = None;
        self.overlay = None;
    }
    async fn show_screen(
        &mut self,
        name: &str,
        items: &[fabellum_runtime::render::ScreenItem],
        positions: &[fabellum_runtime::render::Placement],
    ) {
        use fabellum_runtime::render::ScreenItem;
        use num_traits::ToPrimitive;
        let mut draws = Vec::new();
        for (item, position) in items.iter().zip(positions) {
            let Some((x, y)) = position else { continue };
            let (x, y) = (
                x.to_f32().unwrap_or_default(),
                y.to_f32().unwrap_or_default(),
            );
            match item {
                ScreenItem::Image(path) => {
                    if let Some(texture) = self.textures.load(&[(*path).to_owned()]).await {
                        draws.push(super::ScreenDraw::Image(texture, x, y));
                    }
                }
                ScreenItem::Text(text) => draws.push(super::ScreenDraw::Text(text, x, y)),
            }
        }
        if let Some((_, old)) = self.screens.iter_mut().find(|(key, _)| key == name) {
            *old = draws;
        } else {
            self.screens.push((name.to_owned(), draws));
        }
    }
    fn hide_screen(&mut self, name: &str) {
        self.screens.retain(|(key, _)| key != name);
    }
    fn restore_dialogue(&mut self, speaker: Option<&str>, text: &str) {
        self.speaker = speaker.unwrap_or_default().into();
        self.dialogue = text.into();
    }
    fn remaining_pause(&self) -> Option<std::time::Duration> {
        self.remaining
    }

    async fn narrate(&mut self, text: &str) {
        self.menu.clear();
        self.menu_caption = None;
        self.hover = None;
        self.speaker.clear();
        self.dialogue = text.into();
        self.wait_advance().await;
    }

    async fn say(&mut self, speaker: &str, text: &str) {
        self.menu.clear();
        self.menu_caption = None;
        self.hover = None;
        self.speaker = speaker.to_string();
        self.dialogue = text.into();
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
    async fn show(&mut self, cue: ShowCue<'_>) {
        let ShowCue {
            character,
            tag,
            expression,
            transform,
            zorder,
            ..
        } = cue;
        let texture = self
            .textures
            .load(&character_candidates(character, expression))
            .await;
        self.place_sprite(
            character,
            tag,
            super::SpriteArt {
                texture,
                canvas: None,
            },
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

    /// Rasterizes the composite canvas once, then shows it as the
    /// backdrop (spec §4.3a).
    async fn scene_composite(
        &mut self,
        name: &str,
        composite: &Composite,
        transition: Option<&str>,
    ) {
        let texture = super::composite::rasterize(composite).await;
        self.commit_scene(scene_color(name), texture, transition)
            .await;
    }

    async fn show_defined(&mut self, cue: ShowCue<'_>, path: &str) {
        let ShowCue {
            character,
            tag,
            expression,
            transform,
            zorder,
            ..
        } = cue;
        let texture = self.textures.load(&[path.to_string()]).await;
        self.place_sprite(
            character,
            tag,
            super::SpriteArt {
                texture,
                canvas: None,
            },
            expression,
            transform,
            zorder,
        )
        .await;
    }

    /// Rasterizes the composite canvas once, then shows the
    /// resulting texture at the canvas' natural size (spec §4.3a).
    async fn show_composite(&mut self, cue: ShowCue<'_>, composite: &Composite) {
        let ShowCue {
            character,
            tag,
            expression,
            transform,
            zorder,
            ..
        } = cue;
        let texture = super::composite::rasterize(composite).await;
        let canvas = super::composite::canvas(composite);
        self.place_sprite(
            character,
            tag,
            super::SpriteArt { texture, canvas },
            expression,
            transform,
            zorder,
        )
        .await;
    }

    async fn hide(&mut self, character: &str, _transition: Option<&str>) {
        // `character` is the instance key: a tag, or the character name for
        // untagged shows (spec §4.3).
        self.sprites.retain(|sprite| sprite.tag != character);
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

    async fn play_music(&mut self, track: &str, fades: fabellum_runtime::render::Fades) {
        self.music.play(&mut self.sounds, track, fades).await;
    }

    async fn stop_music(&mut self, fadeout: Option<f32>) {
        self.music.stop(fadeout);
    }

    async fn play_ambient(&mut self, track: &str, fades: fabellum_runtime::render::Fades) {
        self.ambient.play(&mut self.sounds, track, fades).await;
    }

    async fn stop_ambient(&mut self, fadeout: Option<f32>) {
        self.ambient.stop(fadeout);
    }

    async fn stop_sound(&mut self, fadeout: Option<f32>) {
        self.sounds.stop_effects(fadeout);
    }

    async fn play_sound(&mut self, path: &str) {
        self.sounds.play_once(path, OneShot::Effect).await;
    }

    async fn play_voice(&mut self, path: &str) {
        self.sounds.play_once(path, OneShot::Voice).await;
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

    fn sync_journal(&mut self, entries: &[JournalEntry]) {
        self.update_journal(entries, 0);
    }

    fn update_journal(&mut self, entries: &[JournalEntry], changed_from: usize) {
        let start = changed_from.min(self.journal.len()).min(entries.len());
        let journal = std::rc::Rc::make_mut(&mut self.journal);
        journal.truncate(start);
        journal.extend_from_slice(&entries[start..]);
    }

    fn screenshot(&self) -> Option<Vec<u8>> {
        crate::capture::render_png(|| self.draw())
    }
}
