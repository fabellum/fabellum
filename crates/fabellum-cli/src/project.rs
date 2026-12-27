// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Project layout: scaffolding new games, locating generated artifacts.

use std::fmt;
use std::path::{Path, PathBuf};

/// The story entry point every project carries.
pub const ENTRY: &str = "story.fbl";

/// The starter story written by `fabellum new`.
pub const TEMPLATE: &str = "\
label start:
    scene room
    narrator \"Welcome to Fabellum.\"
    mei \"This is your first story.\"
    narrator \"Edit story.fbl, then run `fabellum run` again.\"
";

/// A project-level failure: bad name, missing files, or IO problems.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectError {
    /// Human-readable description of the problem.
    pub message: String,
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ProjectError {}

fn error(message: impl Into<String>) -> ProjectError {
    ProjectError {
        message: message.into(),
    }
}

/// Checks that `name` works both as a directory name and as a cargo package
/// name for the generated project.
///
/// # Errors
///
/// Returns [`ProjectError`] when the name is empty, starts with `-`/`_`, or
/// contains characters outside `[A-Za-z0-9_-]`.
pub fn validate_name(name: &str) -> Result<(), ProjectError> {
    if name.is_empty() {
        return Err(error("project name must not be empty"));
    }
    let allowed = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !allowed {
        return Err(error(
            "project name may only contain letters, digits, '-' and '_'",
        ));
    }
    if name.starts_with('-') || name.starts_with('_') {
        return Err(error("project name must not start with '-' or '_'"));
    }
    Ok(())
}

/// Creates a new project directory `dir` holding a starter story and a
/// `.gitignore` for generated artifacts.
///
/// # Errors
///
/// Returns [`ProjectError`] when the name is invalid, the directory already
/// exists, or files cannot be written.
pub fn scaffold(dir: &Path) -> Result<(), ProjectError> {
    let name = dir
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| error("project path has no usable final component"))?;
    validate_name(name)?;
    if dir.exists() {
        return Err(error(format!("{} already exists", dir.display())));
    }
    std::fs::create_dir_all(dir)
        .map_err(|err| error(format!("cannot create {}: {err}", dir.display())))?;
    let entry = dir.join(ENTRY);
    std::fs::write(&entry, TEMPLATE)
        .map_err(|err| error(format!("cannot write {}: {err}", entry.display())))?;
    let ignore = dir.join(".gitignore");
    std::fs::write(&ignore, ".fabellum/\n")
        .map_err(|err| error(format!("cannot write {}: {err}", ignore.display())))?;
    Ok(())
}

/// The directory (under `game_dir`) holding the generated cargo project.
#[must_use]
pub fn gen_dir(game_dir: &Path) -> PathBuf {
    game_dir.join(".fabellum").join("build")
}

/// The compiled story binary for `game_dir`.
///
/// # Errors
///
/// Returns [`ProjectError`] when `game_dir` cannot be resolved to a name.
pub fn binary(game_dir: &Path, release: bool) -> Result<PathBuf, ProjectError> {
    let package = package_name(game_dir)?;
    let profile = if release { "release" } else { "debug" };
    // Cargo names the executable with the platform suffix (`.exe` on
    // Windows, empty elsewhere).
    let exe = format!("{package}{}", std::env::consts::EXE_SUFFIX);
    Ok(gen_dir(game_dir).join("target").join(profile).join(exe))
}

/// The cargo package name for `game_dir`: its resolved final path component.
///
/// # Errors
///
/// Returns [`ProjectError`] when the directory cannot be resolved or its
/// name is not valid for cargo.
pub fn package_name(game_dir: &Path) -> Result<String, ProjectError> {
    let resolved = game_dir
        .canonicalize()
        .map_err(|err| error(format!("cannot resolve {}: {err}", game_dir.display())))?;
    let name = resolved
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| error("project path has no usable final component"))?;
    validate_name(name)?;
    Ok(name.to_string())
}

#[cfg(test)]
mod tests {
    use super::{TEMPLATE, binary, gen_dir, package_name, scaffold, validate_name};
    use std::path::{Path, PathBuf};

    /// A unique scratch directory removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("fbl-project-{}-{}", std::process::id(), tag));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("create scratch");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn accepts_simple_names() {
        assert!(validate_name("hello").is_ok());
        assert!(validate_name("my-game_2").is_ok());
    }

    #[test]
    fn rejects_bad_names() {
        for name in ["", "has space", "dot.dot", "-lead", "_lead", "a/b", "каир"] {
            assert!(validate_name(name).is_err(), "{name:?} should be rejected");
        }
    }

    #[test]
    fn scaffold_creates_entry_and_gitignore() {
        let scratch = Scratch::new("scaffold");
        let game = scratch.path().join("demo");
        scaffold(&game).expect("scaffold");
        let story = std::fs::read_to_string(game.join("story.fbl")).expect("story.fbl");
        assert_eq!(story, TEMPLATE);
        let ignore = std::fs::read_to_string(game.join(".gitignore")).expect(".gitignore");
        assert!(ignore.contains(".fabellum/"), "{ignore}");
    }

    #[test]
    fn scaffold_refuses_to_overwrite() {
        let scratch = Scratch::new("overwrite");
        let game = scratch.path().join("demo");
        scaffold(&game).expect("first scaffold");
        let err = scaffold(&game).expect_err("second scaffold");
        assert!(err.message.contains("already exists"), "{}", err.message);
    }

    #[test]
    fn scaffold_rejects_bad_names() {
        let scratch = Scratch::new("badname");
        let err = scaffold(&scratch.path().join("bad name")).expect_err("bad name");
        assert_ne!(err.message, "");
        assert!(!scratch.path().join("bad name").exists());
    }

    #[test]
    fn template_compiles_through_the_pipeline() {
        let tokens = fabellum_compiler::lexer::tokenize(TEMPLATE).expect("template lexes");
        let program = fabellum_compiler::parser::parse(&tokens).expect("template parses");
        fabellum_compiler::analyze::analyze(&program).expect("template analyzes");
        let source = fabellum_compiler::codegen::generate(&program).expect("template generates");
        assert!(source.contains("async fn start<R: Renderer>("), "{source}");
    }

    #[test]
    fn gen_dir_lives_under_fabellum_build() {
        assert_eq!(
            gen_dir(Path::new("game")),
            Path::new("game/.fabellum/build")
        );
    }

    #[test]
    fn binary_points_into_the_generated_target_dir() {
        let scratch = Scratch::new("binary");
        let game = scratch.path().join("demo");
        scaffold(&game).expect("scaffold");
        let suffix = std::env::consts::EXE_SUFFIX;
        let debug = binary(&game, false).expect("debug binary path");
        assert!(
            debug.ends_with(format!(".fabellum/build/target/debug/demo{suffix}").as_str()),
            "{}",
            debug.display()
        );
        let release = binary(&game, true).expect("release binary path");
        assert!(
            release.ends_with(format!(".fabellum/build/target/release/demo{suffix}").as_str()),
            "{}",
            release.display()
        );
        assert_eq!(package_name(&game).expect("package name"), "demo");
    }
}
