// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Minimal executor for terminal stories.

use std::future::Future;

/// Runs `future` to completion on the current thread.
///
/// A current-thread Tokio runtime: story code suspends genuinely — stdin
/// reads run on tokio's blocking pool while the story task parks, and
/// spawned tasks run while the story awaits them. The time driver is on so
/// timed pauses can sleep (spec §4.4b). Graphics stories run inside the
/// macroquad event loop instead and never call this.
///
/// # Panics
///
/// Panics if the runtime fails to build; it does not in practice.
pub fn block_on<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("the current-thread runtime builds")
        .block_on(future)
}

#[cfg(test)]
mod tests {
    use super::block_on;

    #[test]
    fn runs_a_ready_future_to_completion() {
        assert_eq!(block_on(async { 21 * 2 }), 42);
    }

    #[test]
    fn drives_futures_that_suspend_and_wake() {
        // The runtime re-polls a suspended future when its waker fires, so
        // yielding futures run to completion.
        let count = block_on(async {
            tokio::task::yield_now().await;
            tokio::task::yield_now().await;
            3
        });
        assert_eq!(count, 3);
    }

    #[test]
    fn block_on_provides_a_real_runtime_context() {
        // Story code may suspend on async stdin or spawn tasks; both need an
        // actual runtime under the future, not just a poll loop.
        let doubled = block_on(async {
            let handle = tokio::spawn(async { 21 });
            handle.await.expect("the task finishes") * 2
        });
        assert_eq!(doubled, 42);
    }

    #[test]
    fn sleeps_on_the_time_driver() {
        // A timed pause sleeps on this runtime (spec §4.4b); without the
        // time driver the sleep panics instead of waiting.
        let started = std::time::Instant::now();
        block_on(async {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        });
        assert!(started.elapsed() >= std::time::Duration::from_millis(20));
    }
}
