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
    let work = Scratch::new("xvfb");
    let cache = work.path().join("build");
    std::fs::create_dir(&cache).unwrap();
    let audio = work.path().join("alsa.conf");
    std::fs::write(&audio, "pcm.!default { type null }\n").unwrap();
    let binary = cases();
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
