# End-to-end tests

Run `cargo test --workspace -- --test-threads=2` for the default suite.
It includes terminal playthroughs, import, native builds, the graphics fixture
compiler and the PNG reader. Rust lists windowed cases as ignored.

## Terminal backend parity

Run `scripts/test-terminal-fsm.sh` after the workspace suite. CI runs both.
The script selects the same CLI tests with `--fsm` on build and run. A slot
format check verifies that the generated game actually uses the selected
backend. New terminal tests join the shared suite automatically. Use
`script_save` for backend-specific JSON assertions. Verify a real load via
stderr and the subsequent output. Only legacy replay prints the preceding
line again. `FBL_SMOKE_LOAD` works exclusively in graphics tests. Tests
under `scenarios::machine` select their own backends and run in the workspace
suite, including the comparison of music and scene order after a load.

## Graphics without windows

Run `scripts/test-graphics.sh --list` to see the cases selected per backend.
Append a name prefix such as `layers` to filter the list. On macOS or Linux,
`scripts/test-graphics.sh --build-only` compiles and links the full set of
graphics stories in one temporary project without launching a game. Several
cases share a story. A build checks the generated Rust and dependencies.
Only the virtual display run checks rendered pixels and interactive input.

## Virtual display

On Ubuntu install `xvfb xauth libgl1-mesa-dri libglx-mesa0 libasound2-dev`
alongside Rust and build tools. From the repository root run

```sh
scripts/test-graphics.sh
scripts/test-graphics.sh layers
```

The optional argument filters test names below `graphics::`. An empty
selection fails. The script runs shared cases on both backends. Cases under
`graphics::layers::machine_` explicitly select the native backend and run
once. Each run has fresh game data. Games run serially under Xvfb with Mesa software
rendering and an ALSA null device. It uses a private build cache for the
duration of the suite. A 15-minute timeout bounds the run. The same script
runs in Linux CI. On macOS, use the default suite locally and the Linux
runner for pixel checks.

## Writing a scenario

- Start from a short story in a new scratch project. Give each test a unique
  tag. Keep files, including saves and achievements, inside the game directory.
- For imports, write the source tree, run the CLI and check both the resulting
  script and diagnostics. Play the imported story when control flow changes.
- In `crates/fabellum-cli/tests/scenarios/mod.rs`, use
  `Story::build("tag", source)` once and `story.play("2\n")` for each input.
  Each call starts a process with the same saves. Check the selected branch,
  absence of competing branches, and what happens on EOF.
- For graphics, copy the pattern in `tests/graphics/layers.rs`. Mark the
  windowed test with `#[ignore = "virtual display: scripts/test-graphics.sh"]`.
  Add a named story to the `stories!` block in `tests/graphics/stories.rs`.
  It will join both the default transpilation check and the optional link
  check. Create a `graphics_project`, write the story and small, contrasting
  PNGs, then call `play(project.path())`. Use `test_cli` for direct CLI calls
  so backend selection also applies to `run`. Run through the script.
- Capture several stages in one playthrough with distinct `save` slots.
  Use `preview_path(&slot_path(project.path(), name))` to resolve the
  published PNG for either format. Read the PNGs with `Frame::read`. Probe inside shapes in 960 × 600
  coordinates. The helper tolerates eight levels per RGB channel and maps
  coordinates to the captured resolution. For text, check a region for ink.
  Check the same region after the expected change, such as hiding a sprite.
  Asset logs establish loading only. A frame assertion establishes visibility.
- Keep audio assertions limited to loading and signal data. The null device
  cannot establish how playback sounds on a physical device.

A new regression should first fail on the original behavior. Keep the fixture
small enough to run on CI. Record large memory and latency experiments
separately so routine tests stay bounded.

## Native state machine

Run `cargo test -p fabellum-cli --test cli_e2e scenarios::machine` for terminal
trace comparisons, snapshot and input checks, and page boundaries. To try the
experimental backend, copy `examples/branching.fbl` to a project's `story.fbl`
and run `fabellum run --fsm` there. See [the supported subset](../ARCHITECTURE.md).

To compare actual GPU frames without writing saves, build with `--fsm --graphics`
in the virtual display suite. Set `FBL_AUTOCLOSE=1` and `FBL_SMOKE_FRAMES` to an
existing empty directory on the child process. The renderer writes `1.png`,
`2.png`, etc. immediately before automatically advancing a line, pause or menu.
It fails on collisions, capture errors or more than 64 frames. The test
`graphics::layers::machine_builds_and_plays_graphics` checks seven frames in one
game. Use `scripts/test-graphics.sh layers` on Linux. A successful build alone
does not verify pixels or input.

Run `cargo test -p fabellum-cli --test cli_e2e machine::saves` for disk
validation, nested returns and repeated loads. The generated game's test
adapter in `tests/scenarios/machine/interface.rs.txt` injects UI requests at
each wait. It checks resumption, rollback and timer values without a display.
The virtual-display test `graphics::layers::machine_restores_a_menu_and_sprites_after_restart`
runs a game twice. It checks the PNG preview and compares the overlapping
sprites and menu before and after restoring the slot. The timer case saves
during a timed pause, loads in a fresh process and checks that a second save
has less time left. Frame capture verifies the pause and following dialogue.
Smoke mode advances automatically, so this checks saved time and presentation
without measuring wall-clock playback duration.

After `cargo build -p fabellum-cli`, run `scripts/test-fsm-scaling.sh` for small
native smoke builds. The first builds dependencies and the rest reuse them.
The CI-only large suite requires cgroup v2 with at most 3 GiB of memory. CI
limits the script to five minutes. It exercises 800 mixed groups, 65,536
lines of dialogue, 800 timed pauses and a chain of 10,000 labels. Container
peak includes the toolchain and page cache, so record process RSS separately.

On Linux the scaling script samples the CLI and its descendants from
`/proc` at intervals of about 50 ms. Each build reports two figures in KiB.

- `tree_rss_kib` is the maximum sampled sum of live RSS, including Cargo,
  rustc and the linker. Shared pages can be counted more than once.
- `rustc_hwm_kib` is the largest observed VmHWM of one rustc process.

The sampler can miss short-lived processes and peaks between observations.
It expects a fresh compilation in each case and fails if it observes no
compiler. Run `bash scripts/test-build-rss.sh` to check the sampler against
synthetic process snapshots on Linux or macOS.
