// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Scene transitions: named effects that carry the old backdrop into the new one.
//!
//! Every effect is a composite of stretched draws — macroquad tints textures
//! per vertex, so cross-fades and clipped wipes need no custom shaders.

use macroquad::color::Color;
use macroquad::color::colors::WHITE;
use macroquad::math::{Rect, vec2};
use macroquad::shapes::draw_rectangle;
use macroquad::texture::{DrawTextureParams, Texture2D, draw_texture_ex};
use macroquad::window::{next_frame, screen_height, screen_width};

/// A scene transition from the spec (§6): how the old backdrop yields to the new.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Transition {
    /// The switch is instant.
    None,
    /// The screen darkens to black, then returns with the new scene.
    Fade,
    /// The old scene cross-fades into the new one.
    Dissolve,
    /// The new scene is revealed by a vertical edge sweeping left to right.
    Wipe,
    /// The new scene slides in from the right over the old one.
    Slide,
}

impl Transition {
    /// Maps a spec transition name; `None` when the name is unknown.
    #[must_use]
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name {
            "none" => Some(Self::None),
            "fade" => Some(Self::Fade),
            "dissolve" => Some(Self::Dissolve),
            "wipe" => Some(Self::Wipe),
            "slide" => Some(Self::Slide),
            _ => None,
        }
    }
}

/// Linear progress through a `total`-frame transition at `frame`, clamped to 1.0.
#[must_use]
pub(crate) fn progress(frame: f32, total: f32) -> f32 {
    if total <= 0.0 {
        return 1.0;
    }
    (frame / total).min(1.0)
}

/// Black-overlay alpha for [`Transition::Fade`] at progress `t`: the screen
/// darkens to black at the halfway point, then returns with the new scene.
#[must_use]
pub(crate) fn fade_overlay(t: f32) -> f32 {
    if t < 0.5 { t * 2.0 } else { (1.0 - t) * 2.0 }
}

/// Maps a `with <name>` clause to a transition, announcing known names when
/// `announce` is set (smoke mode) and warning on unknown names.
#[must_use]
pub(crate) fn resolve_transition(name: Option<&str>, announce: bool) -> Transition {
    let Some(name) = name else {
        return Transition::None;
    };
    if let Some(kind) = Transition::parse(name) {
        if announce {
            eprintln!("fabellum: transition {name}");
        }
        return kind;
    }
    eprintln!("fabellum: unknown transition {name}, switching instantly");
    Transition::None
}

/// Plays `state` frame by frame until the transition completes, then clears it.
pub(crate) async fn play_transition(state: &mut Option<TransitionState>) {
    while let Some(current) = state.as_mut() {
        if current.done() {
            break;
        }
        current.draw();
        next_frame().await;
        current.tick();
    }
    *state = None;
}

/// An in-flight transition: the two scenes being blended and the frame clock.
///
/// The clock counts in rendered frames as `f32`; whole numbers up to 2^24 are
/// exact in `f32`, so `tick` never drifts.
pub(crate) struct TransitionState {
    from: Option<std::rc::Rc<Texture2D>>,
    to: Option<std::rc::Rc<Texture2D>>,
    kind: Transition,
    frame: f32,
    total: f32,
}

impl TransitionState {
    /// Starts a transition from `from` to `to` lasting `total` frames.
    #[must_use]
    pub(crate) fn new(
        from: Option<std::rc::Rc<Texture2D>>,
        to: Option<std::rc::Rc<Texture2D>>,
        kind: Transition,
        total: f32,
    ) -> Self {
        Self {
            from,
            to,
            kind,
            frame: 0.0,
            total,
        }
    }

    /// Whether the transition has played out its frames.
    #[must_use]
    pub(crate) fn done(&self) -> bool {
        self.frame >= self.total
    }

    /// Advances the frame clock by one rendered frame.
    pub(crate) fn tick(&mut self) {
        self.frame += 1.0;
    }

    /// Composites this frame of the transition onto the screen.
    pub(crate) fn draw(&self) {
        let width = screen_width();
        let height = screen_height();
        let t = progress(self.frame, self.total);
        match self.kind {
            Transition::None => draw_stretched(self.to.as_deref(), width, height),
            Transition::Fade => {
                // First half shows the old scene darkening; second half shows
                // the new scene emerging from black.
                let shown = if t < 0.5 {
                    self.from.as_deref()
                } else {
                    self.to.as_deref()
                };
                draw_stretched(shown, width, height);
                let overlay = Color::new(0.0, 0.0, 0.0, fade_overlay(t));
                draw_rectangle(0.0, 0.0, width, height, overlay);
            }
            Transition::Dissolve => {
                draw_stretched(self.to.as_deref(), width, height);
                let alpha = Color::new(1.0, 1.0, 1.0, (1.0 - t).max(0.0));
                draw_tinted(self.from.as_deref(), 0.0, 0.0, width, height, alpha);
            }
            Transition::Wipe => {
                draw_stretched(self.to.as_deref(), width, height);
                self.draw_wipe_remainder(width, height, t);
            }
            Transition::Slide => {
                draw_stretched(self.from.as_deref(), width, height);
                let x = (1.0 - t) * width;
                draw_tinted(self.to.as_deref(), x, 0.0, width, height, WHITE);
            }
        }
    }

    /// Wipe: the old scene's right of the sweeping edge stays on screen.
    fn draw_wipe_remainder(&self, width: f32, height: f32, t: f32) {
        let Some(from) = self.from.as_deref() else {
            return;
        };
        let edge = t * width;
        let (tex_w, tex_h) = (from.width(), from.height());
        // Scenes stretch to the screen, so texture space maps linearly.
        let cut = t * tex_w;
        let source = Rect {
            x: cut,
            y: 0.0,
            w: tex_w - cut,
            h: tex_h,
        };
        let params = DrawTextureParams {
            dest_size: Some(vec2(width - edge, height)),
            source: Some(source),
            ..Default::default()
        };
        draw_texture_ex(from, edge, 0.0, WHITE, params);
    }
}

/// Draws `texture` stretched over the whole screen.
fn draw_stretched(texture: Option<&Texture2D>, width: f32, height: f32) {
    draw_tinted(texture, 0.0, 0.0, width, height, WHITE);
}

/// Draws `texture` at `(x, y)` sized `w`×`h` tinted by `color`.
fn draw_tinted(texture: Option<&Texture2D>, x: f32, y: f32, w: f32, h: f32, color: Color) {
    if let Some(texture) = texture {
        let params = DrawTextureParams {
            dest_size: Some(vec2(w, h)),
            ..Default::default()
        };
        draw_texture_ex(texture, x, y, color, params);
    }
}

#[cfg(test)]
mod tests {
    use super::{Transition, fade_overlay, progress, resolve_transition};

    #[test]
    fn parses_every_standard_name() {
        assert_eq!(Transition::parse("none"), Some(Transition::None));
        assert_eq!(Transition::parse("fade"), Some(Transition::Fade));
        assert_eq!(Transition::parse("dissolve"), Some(Transition::Dissolve));
        assert_eq!(Transition::parse("wipe"), Some(Transition::Wipe));
        assert_eq!(Transition::parse("slide"), Some(Transition::Slide));
    }

    #[test]
    fn unknown_names_are_rejected() {
        assert_eq!(Transition::parse("fadee"), None);
        assert_eq!(Transition::parse(""), None);
        assert_eq!(Transition::parse("FADE"), None);
    }

    #[test]
    fn progress_is_linear_and_clamped() {
        assert_eq!(progress(0.0, 30.0), 0.0);
        assert_eq!(progress(15.0, 30.0), 0.5);
        assert_eq!(progress(30.0, 30.0), 1.0);
        assert_eq!(progress(45.0, 30.0), 1.0);
        assert_eq!(progress(5.0, 0.0), 1.0);
    }

    #[test]
    fn resolves_clause_names_without_announcing() {
        assert_eq!(resolve_transition(None, false), Transition::None);
        assert_eq!(resolve_transition(Some("fade"), false), Transition::Fade);
        assert_eq!(resolve_transition(Some("wipe"), false), Transition::Wipe);
        assert_eq!(resolve_transition(Some("bogus"), false), Transition::None);
    }

    #[test]
    fn fade_darkens_to_black_and_returns() {
        assert_eq!(fade_overlay(0.0), 0.0);
        assert_eq!(fade_overlay(0.25), 0.5);
        assert_eq!(fade_overlay(0.5), 1.0);
        assert_eq!(fade_overlay(0.75), 0.5);
        assert_eq!(fade_overlay(1.0), 0.0);
    }
}
