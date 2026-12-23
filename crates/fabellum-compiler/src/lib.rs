// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Compiler for Fabellum Script (`.fbl` files).
//!
//! Pipeline: `.fbl` → tokens → AST → semantic layer/IR → generated Rust
//! source, which `rustc`/`cargo` compiles into a native binary.

pub mod analyze;
pub mod ast;
pub mod codegen;
pub mod lexer;
pub mod parser;
