// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Install the embedded sources locally, preserving mtimes for warm builds.
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Write},
    path::Path,
};

const FILES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/sdk.rs"));

// Only compatible SDK sources can share Cargo's path dependency artifacts.
pub(super) fn cache_key() -> String {
    let mut hash = DefaultHasher::new();
    FILES.hash(&mut hash);
    format!("sdk-{:016x}", hash.finish())
}

pub(super) fn install(build: &Path, graphics: bool) -> io::Result<()> {
    let root = build.join("sdk");
    directory(&root)?;
    for &(relative, data) in FILES {
        if !graphics
            && (relative.starts_with("crates/fabellum-video/") || relative.starts_with("vendor/"))
        {
            continue;
        }
        let mut path = root.clone();
        let mut parts = relative.split('/').peekable();
        while let Some(part) = parts.next() {
            path.push(part);
            if parts.peek().is_some() {
                directory(&path)?;
            }
        }
        if let Ok(meta) = path.symlink_metadata() {
            if !meta.is_file() {
                return Err(io::Error::other(format!(
                    "invalid SDK file {}",
                    path.display()
                )));
            }
            if meta.len() == data.len() as u64 && fs::read(&path)? == data {
                continue;
            }
            fs::remove_file(&path)?;
        }
        fs::File::create_new(&path)?.write_all(data)?;
    }
    Ok(())
}

fn directory(path: &Path) -> io::Result<()> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_dir() => Ok(()),
        Ok(_) => Err(io::Error::other(format!(
            "invalid SDK directory {}",
            path.display()
        ))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => fs::create_dir(path),
        Err(e) => Err(e),
    }
}

#[test]
fn bundle_includes_both_crates_and_font_license() {
    for file in [
        "crates/fabellum-runtime/src/lib.rs",
        "vendor/quad-snd/src/mixer.rs",
        "vendor/quad-snd/LICENSE",
        "crates/fabellum-video/src/lib.rs",
        "crates/fabellum-video/assets/fonts/LICENSE",
        "crates/fabellum-video/assets/fonts/DejaVuSans.ttf",
    ] {
        assert!(
            FILES
                .iter()
                .any(|(path, data)| *path == file && !data.is_empty()),
            "{file}"
        );
    }
}
