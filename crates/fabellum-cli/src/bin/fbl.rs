// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Short alias for the Fabellum CLI: `fbl` behaves like `fabellum`.
//!
//! Delegates to the same [`fabellum_cli::execute`] entry point.

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(fabellum_cli::execute(&argv));
}
