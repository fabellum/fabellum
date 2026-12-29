// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Slot operations are awaited in order. Only owned data crosses threads.
use crate::{render::Renderer, save::SlotMeta};
use std::{io, sync::OnceLock};
use tokio::runtime::{Builder, Runtime};

fn workers() -> io::Result<&'static Runtime> {
    static POOL: OnceLock<io::Result<Runtime>> = OnceLock::new();
    POOL.get_or_init(|| {
        Builder::new_current_thread()
            .max_blocking_threads(2)
            .thread_name("fabellum-slots")
            .build()
    })
    .as_ref()
    .map_err(|e| io::Error::new(e.kind(), e.to_string()))
}

pub(crate) async fn run<T: Send + 'static>(
    renderer: &mut impl Renderer,
    job: impl FnOnce() -> T + Send + 'static,
) -> io::Result<T> {
    let task = workers()?.spawn_blocking(job);
    renderer
        .wait_for_storage(task)
        .await
        .map_err(io::Error::other)
}

/// Fetch the current validated slot list, or an empty list without a source.
pub async fn slots(
    renderer: &mut impl Renderer,
    source: Option<fn() -> Vec<SlotMeta>>,
) -> Vec<SlotMeta> {
    let Some(list) = source else {
        return Vec::new();
    };
    run(renderer, list).await.unwrap_or_else(|e| {
        eprintln!("fabellum: cannot list save slots: {e}");
        Vec::new()
    })
}
