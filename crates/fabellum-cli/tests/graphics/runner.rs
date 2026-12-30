// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{Command, Scratch};

fn cases() -> Command {
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args([
        "graphics::",
        "--ignored",
        "--skip",
        "graphics::runner::",
        "--test-threads=1",
    ]);
    cmd
}

#[test]
fn windowed_cases_are_discoverable() {
    assert!(count() > 0);
}

fn count() -> usize {
    let output = cases().arg("--list").output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .filter(|line| line.starts_with("graphics::") && line.ends_with(": test"))
        .count()
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "Linux/Xvfb required for input and pixels"
)]
fn gui_e2e() {
    let expected = count();
    assert!(expected > 0);
    run_virtual(&cases(), expected, "");
}

pub(crate) fn run_virtual(binary: &Command, expected: usize, selection: &str) {
    // Strict tests can run concurrently in libtest. Hold the display until
    // the child exits, so another suite cannot remove its temporary cache.
    let _display = super::DISPLAY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let work = Scratch::new("xvfb");
    let cache = work.path().join("build");
    std::fs::create_dir(&cache).unwrap();
    let audio = work.path().join("alsa.conf");
    std::fs::write(&audio, "pcm.!default { type null }\n").unwrap();
    let run = Command::new("timeout")
        .args([
            "--kill-after=15s",
            "15m",
            "xvfb-run",
            "-a",
            "-s",
            "-screen 0 1280x800x24 +extension GLX",
        ])
        .arg(binary.get_program())
        .args(binary.get_args())
        .env("FBL_ACCEPTANCE_CASE", selection)
        .env("FBL_E2E_CACHE", cache)
        .env("FBL_E2E_GRAPHICS", "1")
        .env("LIBGL_ALWAYS_SOFTWARE", "1")
        .env("ALSA_CONFIG_PATH", audio)
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .expect("install coreutils, xvfb and xauth");
    let stdout = String::from_utf8_lossy(&run.stdout);
    eprintln!("{stdout}{}", String::from_utf8_lossy(&run.stderr));
    assert!(
        run.status.success(),
        "Xvfb suite exited with {}",
        run.status
    );
    assert!(stdout.contains(&format!("test result: ok. {expected} passed;")));
}

// A strict run checks pending cases without changing the CI catalogue.
// The regular child excludes graphics::runner:: so it cannot recurse.
pub(crate) fn strict(name: &str) {
    if cfg!(target_os = "linux") {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args(["--ignored", "--exact", "graphics::runner::pending_pixels"]);
        run_virtual(&cmd, 1, name);
    } else {
        eprintln!("Pixels require Linux and Xvfb");
    }
}

#[test]
#[ignore = "internal child of the strict Xvfb runner"]
fn pending_pixels() {
    use crate::scenarios::roadmap::{CASES, matrix};
    let name = std::env::var("FBL_ACCEPTANCE_CASE").unwrap();
    if let Some(group) = name.strip_prefix("dialogue/") {
        super::dialogue::render(group);
    } else if let Some(group) = name.strip_prefix("reference/") {
        super::imported::render_batch(&matrix::reference::batch(group));
    } else if name == "interactions" {
        super::imported::render_batch(&matrix::combined());
    } else {
        let case = CASES
            .into_iter()
            .find(|c| format!("{c:?}") == name)
            .unwrap();
        super::imported::render_case(case);
    }
}
