// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

// Embed the SDK in both CLI binaries. Paths inside the installed bundle
// mirror the workspace so Cargo can resolve inherited package settings.
use std::{env, fmt::Write as _, fs, io, path::Path};

fn collect(path: &Path, files: &mut Vec<String>) -> io::Result<()> {
    for item in fs::read_dir(path)? {
        let item = item?;
        let path = item.path();
        if item.file_type()?.is_dir() {
            collect(&path, files)?;
        } else if item.file_type()?.is_file() && path.extension().is_some_and(|ext| ext == "rs") {
            files.push(
                path.strip_prefix("../..")
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let mut files = vec![
        "Cargo.toml".to_owned(),
        "LICENSE".into(),
        "LICENSE-OUTPUT".into(),
        "crates/fabellum-video/assets/fonts/LICENSE".into(),
        "crates/fabellum-video/assets/fonts/DejaVuSans.ttf".into(),
    ];
    files.push("vendor/quad-snd/LICENSE".into());
    files.push("vendor/quad-snd/README.md".into());
    files.push("vendor/quad-snd/build.rs".into());
    for name in [
        "crates/fabellum-runtime",
        "crates/fabellum-video",
        "vendor/quad-snd",
    ] {
        files.push(format!("{name}/Cargo.toml"));
        let src = format!("../../{name}/src");
        println!("cargo:rerun-if-changed={src}");
        collect(Path::new(&src), &mut files)?;
    }
    files.sort();
    let mut source = String::from("&[\n");
    for path in files {
        println!("cargo:rerun-if-changed=../../{path}");
        writeln!(source,"({path:?},include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"),\"/../../\",{path:?})) as &[u8]),").unwrap();
    }
    source.push(']');
    fs::write(
        Path::new(&env::var_os("OUT_DIR").unwrap()).join("sdk.rs"),
        source,
    )
}
