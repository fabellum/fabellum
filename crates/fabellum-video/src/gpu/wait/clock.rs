// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Active story time excludes the intervals spent in the overlay.
pub(super) struct WaitClock {
    previous: f64,
    elapsed: f64,
}

impl WaitClock {
    pub(super) fn new(now: f64) -> Self {
        Self {
            previous: now,
            elapsed: 0.0,
        }
    }

    pub(super) fn remaining(&self, timed: Option<f64>) -> Option<std::time::Duration> {
        std::time::Duration::try_from_secs_f64((timed? - self.elapsed).max(0.0)).ok()
    }

    pub(super) fn expired(&mut self, now: f64, timed: Option<f64>, overlay: bool) -> bool {
        let delta = now - self.previous;
        self.previous = now;
        if overlay {
            return false;
        }
        self.elapsed += delta.max(0.0);
        timed.is_some_and(|seconds| self.elapsed >= seconds)
    }
}

#[cfg(test)]
mod clock_tests {
    #[test]
    fn closing_an_overlay_preserves_the_unspent_pause() {
        let mut clock = super::WaitClock::new(100.0);
        let pause = Some(10.0);
        assert!(!clock.expired(104.0, pause, false));
        assert!(!clock.expired(150.0, pause, true));
        assert_eq!(
            clock.remaining(pause),
            Some(std::time::Duration::from_secs(6))
        );
        assert!(!clock.expired(155.0, pause, false));
        assert!(clock.expired(156.0, pause, false));
        assert!(!clock.expired(200.0, None, false));
    }
}
