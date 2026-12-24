// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Minimal executor for terminal stories.

use std::future::Future;

/// Runs `future` to completion on the current thread.
///
/// A current-thread Tokio runtime: story code suspends genuinely — stdin
/// reads run on tokio's blocking pool while the story task parks, and
/// spawned tasks run while the story awaits them. Graphics stories run
/// inside the macroquad event loop instead and never call this.
///
/// # Panics
///
/// Panics if the runtime fails to build; it does not in practice, as no IO
/// or time driver is enabled.
pub fn block_on<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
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
}
