// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! `fabellum` — the Fabellum CLI. Delegates to [`fabellum_cli::execute`].

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(fabellum_cli::execute(&argv));
}
