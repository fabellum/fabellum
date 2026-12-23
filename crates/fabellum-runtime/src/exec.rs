// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Minimal safe executor for terminal stories.

use std::future::Future;
use std::task::{Context, Poll, Waker};

/// Runs `future` to completion on the current thread.
///
/// Terminal rendering never truly suspends — stdin blocks inside the poll —
/// so a poll loop with yielding is honest here. Graphics stories run inside
/// the macroquad event loop instead and never call this.
pub fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = Box::pin(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::block_on;
    use std::future::Future;
    use std::pin::Pin;
    use std::task::{Context, Poll};

    #[test]
    fn runs_a_ready_future_to_completion() {
        assert_eq!(block_on(async { 21 * 2 }), 42);
    }

    struct PendingTwice {
        polls: usize,
    }

    impl Future for PendingTwice {
        type Output = usize;

        fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<usize> {
            let this = self.get_mut();
            this.polls += 1;
            if this.polls < 3 {
                Poll::Pending
            } else {
                Poll::Ready(this.polls)
            }
        }
    }

    #[test]
    fn drives_pending_futures_until_ready() {
        assert_eq!(block_on(PendingTwice { polls: 0 }), 3);
    }
}
