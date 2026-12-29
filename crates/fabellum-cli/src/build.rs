// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Transpilation and cargo build of a story project.

use crate::args::Backend;
use crate::project::{self, ProjectError};
use fabellum_compiler::codegen::Flavor;
use std::fmt;
use std::path::Path;
use std::process::Command;

/// A failure while preparing or compiling a story project.
#[derive(Debug, Clone, PartialEq)]
pub struct BuildError {
    /// Human-readable description of the problem.
    pub message: String,
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for BuildError {}

impl From<ProjectError> for BuildError {
    fn from(err: ProjectError) -> Self {
        Self {
            message: err.message,
        }
    }
}

fn error(message: impl Into<String>) -> BuildError {
    BuildError {
        message: message.into(),
    }
}

fn stage<T, E: fmt::Display>(result: Result<T, E>) -> Result<T, BuildError> {
    result.map_err(|err| BuildError {
        message: err.to_string(),
    })
}

/// Runs the full compiler pipeline on `.fbl` source: tokens → AST →
/// semantic analysis → generated Rust source in the given [`Flavor`].
///
/// # Errors
///
/// Returns [`BuildError`] carrying the first failing stage's message.
pub fn transpile(source: &str, flavor: Flavor) -> Result<String, BuildError> {
    stage(fabellum_compiler::codegen::machine::compile_for(
        source, flavor,
    ))
}

/// The cargo manifest for a generated story project named `package`,
/// depending on the runtime at `runtime`.
///
/// With `graphics`, the manifest also pulls in the video backend at `video`
/// and macroquad directly: the generated `quad_main` attribute expands to
/// `macroquad::Window::from_config`, which needs `macroquad` in scope. It
/// additionally sets `[profile.dev.package."*"] opt-level = 3` so dependency
/// crates build optimized while the story crate stays fast to rebuild.
#[must_use]
pub fn cargo_manifest(package: &str, runtime: &Path, video: &Path, graphics: bool) -> String {
    manifest_with_version(package, runtime, video, graphics, "0.1.0")
}

fn manifest_with_version(
    package: &str,
    runtime: &Path,
    video: &Path,
    graphics: bool,
    version: &str,
) -> String {
    let runtime = runtime.display().to_string();
    let backend = if graphics {
        let mixer = video
            .parent()
            .and_then(Path::parent)
            .unwrap_or_else(|| Path::new("."))
            .join("vendor/quad-snd")
            .display()
            .to_string();
        let video = video.display().to_string();
        format!(
            "fabellum-video = {{ path = {video:?} }}\n\
             macroquad = \"0.4\"\n\
             \n[patch.crates-io]\n\
             quad-snd = {{ path = {mixer:?} }}\n"
        )
    } else {
        String::new()
    };
    // Debug builds of macroquad/miniquad/winit dominate graphics-game frame
    // times, so dependency crates get opt-level = 3 while the story crate
    // itself stays unoptimized for fast rebuilds.
    let profile: &str = if graphics {
        "\n[profile.dev.package.\"*\"]\nopt-level = 3\n"
    } else {
        ""
    };
    format!(
        "[package]\n\
         name = \"{package}\"\n\
         version = \"{version}\"\n\
         edition = \"2024\"\n\
         \n\
         [dependencies]\n\
         fabellum-runtime = {{ path = {runtime:?} }}\n\
         {backend}\
         {profile}\
         \n\
         [workspace]\nexclude = [\"sdk\"]\n"
    )
}

// Cargo can consider same-name root crates fresh across different directories
// when both main.rs files predate the first compilation. Give each project
// a stable version in shared builds while retaining the game name for saves.
fn configure_cache(cargo: &mut Command, dir: &Path) -> Result<String, BuildError> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    if let Some(cache) = std::env::var_os("FBL_BUILD_CACHE") {
        let cache = Path::new(&cache);
        if !cache.is_absolute() {
            return Err(error("FBL_BUILD_CACHE must be absolute"));
        }
        cargo.env("CARGO_BUILD_BUILD_DIR", cache.join(crate::sdk::cache_key()));
    } else if std::env::var_os("CARGO_BUILD_BUILD_DIR").is_none() {
        return Ok("0.1.0".into());
    }
    let mut hash = DefaultHasher::new();
    dir.canonicalize()
        .map_err(|e| error(format!("cannot resolve build directory: {e}")))?
        .hash(&mut hash);
    Ok(format!("0.1.0-fbl{:016x}", hash.finish()))
}

/// Transpiles `game_dir`/story.fbl and compiles it with cargo.
///
/// # Errors
///
/// Returns [`BuildError`] when the story is missing or unreadable, the
/// pipeline rejects it, files cannot be written, cargo is unavailable, or
/// compilation fails.
pub fn build(game_dir: &Path, release: bool, backend: Backend) -> Result<(), BuildError> {
    let graphics = matches!(backend, Backend::Graphics);
    let entry = game_dir.join(project::ENTRY);
    if !entry.is_file() {
        return Err(error(format!(
            "no {} in {} — create a story project with `fabellum new`",
            project::ENTRY,
            game_dir.display()
        )));
    }
    let source = std::fs::read_to_string(&entry)
        .map_err(|err| error(format!("cannot read {}: {err}", entry.display())))?;
    let flavor = if graphics {
        Flavor::Graphics
    } else {
        Flavor::Terminal
    };
    let generated = transpile(&source, flavor)?;
    let package = project::package_name(game_dir)?;
    let generated_dir = project::gen_dir(game_dir);
    let src = generated_dir.join("src");
    std::fs::create_dir_all(&src)
        .map_err(|err| error(format!("cannot create {}: {err}", src.display())))?;
    crate::sdk::install(&generated_dir, graphics)
        .map_err(|e| error(format!("cannot install embedded SDK: {e}")))?;
    let mut cargo = Command::new("cargo");
    let version = configure_cache(&mut cargo, &generated_dir)?;
    let manifest = generated_dir.join("Cargo.toml");
    std::fs::write(
        &manifest,
        manifest_with_version(
            &package,
            Path::new("sdk/crates/fabellum-runtime"),
            Path::new("sdk/crates/fabellum-video"),
            graphics,
            &version,
        ),
    )
    .map_err(|err| error(format!("cannot write {}: {err}", manifest.display())))?;
    let main = src.join("main.rs");
    std::fs::write(&main, generated)
        .map_err(|err| error(format!("cannot write {}: {err}", main.display())))?;
    cargo.arg("build");
    if release {
        cargo.arg("--release");
    }
    // The generated game owns its artifacts: pin the target dir (relative to
    // cargo's cwd — the generated dir — this is gen_dir/target) so an
    // inherited CARGO_TARGET_DIR cannot move the binary away from where
    // `project::binary` looks for it.
    cargo.arg("--target-dir").arg("target");
    cargo.current_dir(&generated_dir);
    let status = cargo
        .status()
        .map_err(|err| error(format!("cannot run cargo: {err} — is Rust installed?")))?;
    if !status.success() {
        return Err(error("cargo build failed — see the errors above"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{cargo_manifest, transpile};
    use fabellum_compiler::codegen::Flavor;
    use std::path::Path;

    #[test]
    fn transpile_accepts_a_valid_story() {
        let source =
            transpile("label start:\n    narrator \"hi\"\n", Flavor::Terminal).expect("valid");
        assert!(source.contains("struct Story"), "{source}");
        assert!(!source.contains(".await"), "{source}");
    }

    #[test]
    fn graphics_flavor_generates_a_macroquad_main() {
        let source =
            transpile("label start:\n    narrator \"hi\"\n", Flavor::Graphics).expect("valid");
        assert!(source.contains("fabellum_video::window_conf"), "{source}");
        assert!(source.contains("quad_main"), "{source}");
    }

    #[test]
    fn transpile_reports_syntax_errors() {
        let err = transpile("this is not fbl at all", Flavor::Terminal).expect_err("syntax error");
        assert_ne!(err.message, "");
    }

    #[test]
    fn transpile_reports_semantic_errors() {
        let err = transpile("label start:\n    jump nowhere\n", Flavor::Terminal)
            .expect_err("unknown target");
        assert_ne!(err.message, "");
    }

    #[test]
    fn manifest_detaches_from_workspaces_and_names_the_runtime() {
        let manifest = cargo_manifest(
            "demo",
            Path::new("/somewhere/runtime"),
            Path::new("/v"),
            false,
        );
        assert!(manifest.contains("name = \"demo\""), "{manifest}");
        assert!(
            manifest.contains("fabellum-runtime = { path = \"/somewhere/runtime\" }"),
            "{manifest}"
        );
        assert!(manifest.contains("[workspace]"), "{manifest}");
        assert!(manifest.contains("edition = \"2024\""), "{manifest}");
    }

    #[test]
    fn graphics_manifest_uses_the_mixer_from_the_selected_sdk() {
        let manifest = cargo_manifest(
            "demo",
            Path::new("other/crates/runtime"),
            Path::new("other/crates/video"),
            true,
        );
        let mixer = Path::new("other")
            .join("vendor/quad-snd")
            .display()
            .to_string();
        assert!(
            manifest.contains(&format!("quad-snd = {{ path = {mixer:?} }}")),
            "{manifest}"
        );
    }

    #[test]
    fn graphics_manifest_adds_video_and_macroquad() {
        let manifest = cargo_manifest("demo", Path::new("/r"), Path::new("/v"), true);
        assert!(
            manifest.contains("fabellum-video = { path = \"/v\" }"),
            "{manifest}"
        );
        assert!(manifest.contains("macroquad = \"0.4\""), "{manifest}");
        let plain = cargo_manifest("demo", Path::new("/r"), Path::new("/v"), false);
        assert!(!plain.contains("fabellum-video"), "{plain}");
        assert!(!plain.contains("macroquad"), "{plain}");
        assert!(!plain.contains("quad-snd"));
        assert!(manifest.contains("[patch.crates-io]"));
    }

    #[test]
    fn manifest_escapes_windows_style_paths() {
        let manifest = cargo_manifest(
            "demo",
            Path::new(r"C:\games\runtime"),
            Path::new(r"C:\games\video"),
            true,
        );
        assert!(
            manifest.contains(r#"path = "C:\\games\\runtime""#),
            "{manifest}"
        );
        assert!(
            manifest.contains(r#"path = "C:\\games\\video""#),
            "{manifest}"
        );
    }

    #[test]
    fn graphics_manifest_optimizes_dependency_builds() {
        let manifest = cargo_manifest("demo", Path::new("/r"), Path::new("/v"), true);
        assert!(
            manifest.contains("[profile.dev.package.\"*\"]"),
            "{manifest}"
        );
        assert!(manifest.contains("opt-level = 3"), "{manifest}");
        let plain = cargo_manifest("demo", Path::new("/r"), Path::new("/v"), false);
        assert!(!plain.contains("[profile.dev.package"), "{plain}");
    }
}
