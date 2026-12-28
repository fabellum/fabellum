// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The music fade-out ramp: a frame loop that walks a sound's volume from
//! full down to silence, then stops it.

use macroquad::audio::{Sound, set_sound_volume, stop_sound};
use macroquad::time::get_frame_time;
use macroquad::window::next_frame;

use crate::audio::{BACKGROUND_VOLUME, fade_fraction};

use super::Gpu;
use super::smoke_state::FRAME_CAP;

impl Gpu {
    /// Ramps `sound`'s volume from [`BACKGROUND_VOLUME`] down to silence over
    /// `seconds`, then stops it. Like scene transitions, the ramp blocks the
    /// story for its duration. Smoke mode cuts it short at the autoclose
    /// boundary (and gives up past [`SMOKE_FRAME_CAP`]); a pending save ends
    /// the ramp so the checkpoint still lands.
    pub(super) async fn fade_out(&mut self, sound: Sound, seconds: f32) {
        // The ramp accumulates frame deltas in f32: the volume API is f32,
        // and one precision throughout avoids lossy float conversions.
        let mut elapsed = 0.0;
        loop {
            let remaining = 1.0 - fade_fraction(elapsed, seconds);
            set_sound_volume(&sound, BACKGROUND_VOLUME * remaining);
            self.draw();
            next_frame().await;
            elapsed += get_frame_time();
            self.textures.poll_pending();
            self.frames += 1;
            self.exit_if_quitting();
            if self.save_request.is_some() {
                break;
            }
            if self.smoke.autoclose() {
                if self.frames.is_multiple_of(20) {
                    break;
                }
                if self.frames > FRAME_CAP {
                    std::process::exit(1);
                }
                continue;
            }
            if elapsed >= seconds {
                break;
            }
        }
        self.frames = 0;
        stop_sound(&sound);
    }
}
