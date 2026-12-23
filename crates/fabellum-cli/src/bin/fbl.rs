// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Short alias for the Fabellum CLI: `fbl` behaves like `fabellum`.
//!
//! Thin placeholder — when real commands land, both entry points will
//! delegate to a shared library.

fn main() {
    const VERSION: &str = env!("CARGO_PKG_VERSION");
    println!("fabellum v{VERSION} — Stories, compiled.");
}
