// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Rendering seam: how story text reaches the player.

mod image;
mod terminal;

pub use image::{Composite, ImageDef, Layer, LayerImage};
pub use terminal::TerminalRenderer;

use crate::journal::JournalEntry;
use std::future::Future;

/// Content comes from the compiled story, never from a save file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScreenItem {
    Image(&'static str),
    Text(&'static str),
}

pub type Placement = Option<(i64, i64)>;

/// A reusable sprite placement defined by `transform NAME:` (spec §4.3b).
///
/// Every property is optional; a missing property keeps the renderer's
/// default. Values are static in v0.1 — animated tweens come later.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Transform {
    /// The definition name used by `show ... at NAME`.
    pub name: String,
    /// Horizontal anchor of the sprite, from 0.0 (left) to 1.0 (right).
    pub xalign: Option<f32>,
    /// Vertical anchor of the sprite, from 0.0 (top) to 1.0 (bottom).
    pub yalign: Option<f32>,
    /// Horizontal position of the sprite's anchor point, as a fraction of
    /// the screen width (Ren'Py `xpos`). When set it overrides `xalign`:
    /// the sprite's left edge lands at `xpos * screen_width - xanchor *
    /// sprite_width`.
    pub xpos: Option<f32>,
    /// Horizontal anchor point of the sprite, as a fraction of the sprite
    /// width (Ren'Py `xanchor`) — the point placed at `xpos`. Defaults to
    /// 0.5 (center) when `xpos` is set but this is not.
    pub xanchor: Option<f32>,
    /// Vertical position of the sprite's anchor point, as a fraction of the
    /// screen height (Ren'Py `ypos`). When set it overrides `yalign`.
    pub ypos: Option<f32>,
    /// Vertical anchor point of the sprite, as a fraction of the sprite
    /// height (Ren'Py `yanchor`) — the point placed at `ypos`. Defaults to
    /// 0.5 (center) when `ypos` is set but this is not.
    pub yanchor: Option<f32>,
    /// Scale factor: 1.0 is the sprite's natural size.
    pub zoom: Option<f32>,
    /// Rotation in degrees, clockwise.
    pub rotate: Option<f32>,
    /// Opacity: 1.0 is fully opaque, 0.0 is invisible.
    pub alpha: Option<f32>,
}

/// A named textbox style defined by `style NAME:` (spec §4.3c).
///
/// Every property is optional; a missing property keeps the renderer's
/// default. Styles apply from the statement onward, like `music`: restating
/// a style replaces it for everything that follows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Style {
    /// The definition name used by `style NAME:`.
    pub name: String,
    /// Dialogue text size in pixels.
    pub size: Option<f32>,
    /// Dialogue text color as RGB fractions in `0.0..=1.0`.
    pub color: Option<[f32; 3]>,
    /// Speaker name color as RGB fractions in `0.0..=1.0`.
    pub speaker: Option<[f32; 3]>,
    /// Textbox background color as RGB fractions in `0.0..=1.0`.
    pub background: Option<[f32; 3]>,
    /// Textbox background opacity: 1.0 is fully opaque, 0.0 is invisible.
    pub alpha: Option<f32>,
    /// Vertical anchor of the textbox, from 0.0 (top) to 1.0 (bottom).
    pub yalign: Option<f32>,
}

/// One entry of the CG gallery (spec §4.12b): a `cg_`-prefixed image
/// definition, its title (the name without the prefix), and whether the
/// achievement store has unlocked it yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GalleryItem {
    /// The tile's caption: the image name without its `cg_` prefix.
    pub title: String,
    /// The image's asset path, viewed full-screen once unlocked.
    pub path: String,
    /// Whether the achievement store holds the image's name.
    pub unlocked: bool,
}

/// A sprite cue for [`Renderer::show`]: what to put on stage and how.
///
/// The tag is the instance key from `as`; without one the character name
/// keys the instance (spec §4.3).
pub struct ShowCue<'a> {
    /// The character being shown.
    pub character: &'a str,
    /// The instance tag from `as`; `None` keys the instance by the
    /// character name.
    pub tag: Option<&'a str>,
    /// The sprite expression, when the cue names one.
    pub expression: Option<&'a str>,
    /// The placement from `at`, when the cue carries one.
    pub transform: Option<&'a Transform>,
    /// The transition from `with`, when the cue carries one.
    pub transition: Option<&'a str>,
    /// The z-order (layering depth); higher values appear on top.
    pub zorder: Option<i32>,
}

/// Receives everything the story shows; implemented by the terminal renderer,
/// the graphics renderer (`fabellum-video`), and test or embedding recorders.
///
/// Methods are async: a graphics renderer suspends between frames (waiting
/// for a click or a menu pick), while the terminal renderer completes every
/// call without suspending.
pub trait Renderer {
    /// Keep the presentation responsive while a slot operation is pending.
    fn wait_for_storage<T>(&mut self, work: impl Future<Output = T>) -> impl Future<Output = T> {
        work
    }
    /// Whether this adapter can request an earlier journal entry.
    fn supports_rollback(&self) -> bool {
        true
    }
    /// Use the active story's validation rules for every slot picker.
    fn set_slot_source(&mut self, _list: fn() -> Vec<crate::save::SlotMeta>) {}
    /// Reset transient visual state before a validated restore.
    fn clear_stage(&mut self) {}

    fn show_screen(
        &mut self,
        _name: &str,
        _items: &[ScreenItem],
        _positions: &[Placement],
    ) -> impl Future<Output = ()> {
        async {}
    }
    fn hide_screen(&mut self, _name: &str) {}
    /// Paint text without starting a second input wait.
    fn restore_dialogue(&mut self, _speaker: Option<&str>, _text: &str) {}
    /// Unspent time when a timed wait was interrupted by a slot request.
    fn remaining_pause(&self) -> Option<std::time::Duration> {
        None
    }

    /// Shows narration text.
    fn narrate(&mut self, text: &str) -> impl Future<Output = ()>;
    /// Shows one character's line.
    fn say(&mut self, speaker: &str, text: &str) -> impl Future<Output = ()>;
    /// Waits for the player to advance, showing nothing new (spec §4.4b).
    fn pause(&mut self) -> impl Future<Output = ()>;
    /// Waits up to `seconds` for the player to advance, showing nothing new
    /// (spec §4.4b). Renderers that cannot time the wait fall back to the
    /// click wait; the graphics backend also lets input cut it short.
    fn pause_for(&mut self, _seconds: f64) -> impl Future<Output = ()> {
        self.pause()
    }
    /// Shows a scene with optional variant and transition.
    fn scene(
        &mut self,
        image: &str,
        variant: Option<&str>,
        transition: Option<&str>,
    ) -> impl Future<Output = ()>;
    /// Puts `character` on stage with an optional instance tag from `as`,
    /// expression, transform, transition, and z-order (layering depth). Higher
    /// z-order values appear on top. The tag keys the sprite instance; without
    /// one the character name keys it (spec §4.3).
    fn show(&mut self, cue: ShowCue<'_>) -> impl Future<Output = ()>;
    /// Shows the scene registered under `name` by `image NAME = "path"`;
    /// `path` overrides the conventional asset lookup. The default ignores
    /// the path and renders the scene conventionally.
    fn scene_defined(
        &mut self,
        name: &str,
        _path: &str,
        transition: Option<&str>,
    ) -> impl Future<Output = ()> {
        self.scene(name, None, transition)
    }
    /// Shows the sprite registered under `name` by `image NAME = "path"` for
    /// `character`; `path` overrides the conventional asset lookup. The
    /// default ignores the path and shows the character conventionally.
    fn show_defined(&mut self, cue: ShowCue<'_>, _path: &str) -> impl Future<Output = ()> {
        self.show(cue)
    }
    /// Shows the scene registered under `name` by
    /// `image NAME = Composite(...)`: a canvas of layered images drawn as a
    /// single backdrop. The default falls back to the conventional scene.
    fn scene_composite(
        &mut self,
        name: &str,
        _composite: &Composite,
        transition: Option<&str>,
    ) -> impl Future<Output = ()> {
        self.scene(name, None, transition)
    }
    /// Shows the sprite registered under `name` by
    /// `image NAME = Composite(...)` for `character`: a canvas of layered
    /// images drawn as a single sprite. The default falls back to the
    /// conventional show.
    fn show_composite(
        &mut self,
        cue: ShowCue<'_>,
        _composite: &Composite,
    ) -> impl Future<Output = ()> {
        self.show(cue)
    }
    /// Takes `character` off stage, optionally through `transition`.
    fn hide(&mut self, character: &str, transition: Option<&str>) -> impl Future<Output = ()>;
    /// Presents the menu and returns the chosen index. `caption` is the
    /// optional text above the choices (spec §4.5).
    fn choose(&mut self, caption: Option<&str>, prompts: &[&str]) -> impl Future<Output = usize>;
    /// Opens the save/load overlay and waits until the player closes it or
    /// requests a load or rollback (spec §4.12); renderers without an overlay
    /// complete immediately (default).
    fn overlay(&mut self) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Opens the CG gallery for `items` and waits until the player is done
    /// with it (spec §4.12b); renderers without a gallery complete immediately
    /// (default).
    fn gallery(&mut self, _items: &[GalleryItem]) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Switches renderer mode: `true` is main-menu mode (Esc asks before
    /// quitting), `false` is in-game mode (Esc opens the overlay). Renderers
    /// without an overlay ignore it (default).
    fn set_main_menu(&mut self, _on: bool) {}
    /// Shows (`true`) or hides (`false`) the dialogue textbox (spec §4.3a).
    /// Renderers without a textbox ignore it (default).
    fn set_window_visible(&mut self, _visible: bool) {}
    /// Takes the overlay's pending save request (the slot to save to),
    /// clearing it; renderers without an overlay report none (default).
    #[must_use]
    fn take_save_request(&mut self) -> Option<String> {
        None
    }
    /// Takes the overlay's pending load request (the slot to load from),
    /// clearing it; the default reports none.
    #[must_use]
    fn take_load_request(&mut self) -> Option<String> {
        None
    }
    /// Takes the overlay's pending rollback request (the index within the latest journal slice to
    /// rewind to), clearing it; renderers without an overlay report none
    /// (default).
    #[must_use]
    fn take_rollback_request(&mut self) -> Option<usize> {
        None
    }
    /// Mirrors the rollback journal to the renderer so its overlay can list
    /// utterances (spec §4.15); renderers without an overlay ignore it
    /// (default no-op).
    fn sync_journal(&mut self, _entries: &[JournalEntry]) {}
    /// Updates the rollback mirror, keeping the prefix before `changed_from`.
    /// Renderers that only implement full synchronization still receive it.
    fn update_journal(&mut self, entries: &[JournalEntry], _changed_from: usize) {
        self.sync_journal(entries);
    }
    /// Grabs the current frame as PNG bytes for a save thumbnail; renderers
    /// without a window report none (default).
    #[must_use]
    fn screenshot(&self) -> Option<Vec<u8>> {
        None
    }
    /// Starts looping music with independent incoming and outgoing fades.
    fn play_music(&mut self, _track: &str, _fades: Fades) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Stops the background music, optionally fading it out over `fadeout`
    /// seconds (default no-op).
    fn stop_music(&mut self, _fadeout: Option<f32>) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Starts looping ambient with independent incoming and outgoing fades.
    fn play_ambient(&mut self, _track: &str, _fades: Fades) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Stops the ambience channel, optionally fading it out over `fadeout`
    /// seconds (default no-op).
    fn stop_ambient(&mut self, _fadeout: Option<f32>) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Stops active sound effects without interrupting voice or loops.
    fn stop_sound(&mut self, _fadeout: Option<f32>) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Plays a one-shot sound effect at `path`; renderers without audio
    /// ignore it (default no-op).
    fn play_sound(&mut self, _path: &str) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Plays a one-shot voice line at `path`; renderers without audio
    /// ignore it (default no-op). Voice lives on its own method so backends
    /// can treat it differently from sound effects (separate channel, ducking).
    fn play_voice(&mut self, _path: &str) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Applies `style` to the dialogue presentation from this point on;
    /// renderers that cannot restyle ignore it (default no-op).
    fn set_style(&mut self, _style: &Style) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Warms the asset cache for the backdrop `image` with optional `variant`,
    /// in the background. `path` overrides asset resolution when the image is
    /// defined explicitly; renderers without a texture cache ignore it
    /// (default no-op).
    fn preload_scene(
        &mut self,
        _image: &str,
        _variant: Option<&str>,
        _path: Option<&str>,
    ) -> impl Future<Output = ()> {
        std::future::ready(())
    }
    /// Warms the asset cache for `character` with optional `expression`, in
    /// the background. `path` overrides asset resolution when the character is
    /// defined explicitly; renderers without a texture cache ignore it
    /// (default no-op).
    fn preload_character(
        &mut self,
        _character: &str,
        _expression: Option<&str>,
        _path: Option<&str>,
    ) -> impl Future<Output = ()> {
        std::future::ready(())
    }
}

/// Independent loop transition durations in seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fades {
    pub fadein: Option<f32>,
    pub fadeout: Option<f32>,
}
