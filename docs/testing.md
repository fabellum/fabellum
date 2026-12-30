# End-to-end tests

Run `cargo test` from the repository root for the standard suite. It
includes terminal games, imports, generated Rust, snapshot and rollback
tests, graphics source generation and the PNG reader. No windows open.

## Audio

Run `cargo test -p fabellum-video --lib audio` to decode generated WAV
data and compare stereo samples through Kira without opening a device.
Cover multiple wraps per callback, a two-second loop across 66 callbacks
of 4096 frames, and empty or malformed input. The graphics suite also
exercises music, ambient sound, effects and voice in a generated game.

## GUI feature

Run `cargo test --features e2e` to opt in. On Linux the `gui_e2e`
test runs the same test binary under Xvfb. It selects only the ignored
graphics cases and checks the exact pass count. The outer harness still
lists the windowed cases as ignored. The `gui_e2e` result represents the
nested run. Use `cargo test --features e2e graphics:: -- --nocapture`
to see its output. CI enables this feature.

On macOS this feature compiles and links all graphics fixtures without
opening windows. Pixel and input tests remain ignored. The macOS renderer
uses native windows even when XQuartz is installed.

On Ubuntu install `xvfb xauth libgl1-mesa-dri libglx-mesa0 libasound2-dev`
and the Rust toolchain. Games run serially on one virtual display, with
software rendering, a null audio device and a temporary build cache.
The runner stops after 15 minutes. Every case has fresh saves and assets.

Run `cargo test -p fabellum-cli --test cli_e2e graphics:: -- --ignored --list`
to list windowed cases. Run `cargo test --features e2e graphics:: -- --nocapture`
to include only graphics checks.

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
  windowed test with `#[ignore = "virtual display: cargo test --features e2e"]`.
  Add a named story to the `stories!` block in `tests/graphics/stories.rs`.
  It will join both the default transpilation check and the optional link
  check. Create a `graphics_project`, write the story and contrasting
  PNGs, then call `play(project.path())`. Use the runner for pixel tests.
- Capture several stages in one playthrough with distinct `save` slots.
  Use `preview_path(&slot_path(project.path(), name))` to resolve the
  published PNG. Read the PNGs with `Frame::read`. Probe inside shapes in 960 × 600
  coordinates. The helper tolerates eight levels per RGB channel and maps
  coordinates to the captured resolution. For text, check a region for ink.
  Check the same region after the expected change, such as hiding a sprite.
  Asset logs establish loading only. A frame assertion establishes visibility.
- Keep audio assertions limited to loading and signal data. The null device
  cannot establish how playback sounds on a physical device.

A new regression should first fail on the original behavior. Keep the fixture
small enough to run on CI. Record large memory and latency experiments
separately so routine tests stay bounded.

## CLI relocation and save operations

The relocation test copies the CLI, builds two games named `demo` concurrently against
one intermediate build directory and launches both local executables.
The SDK ships with the CLI, so rebuild the CLI after changing runtime or
video sources. The slot listing test waits for a signal from the story
executor. A synchronous listing would block that signal. The generated
interface adapter also checks that saves and loads use the storage wait
hook and resume the original input.

## Native state machine

Run `cargo test -p fabellum-cli --test cli_e2e scenarios::machine` for
terminal traces, snapshot validation, inputs and page boundaries.
See [architecture](../ARCHITECTURE.md) for the execution model.

To compare GPU frames without writing saves, build with `--graphics`
in the virtual display suite. Set `FBL_AUTOCLOSE=1` and `FBL_SMOKE_FRAMES` to an
existing empty directory on the child process. The renderer writes `1.png`,
`2.png`, etc. immediately before automatically advancing a line, pause or menu.
It fails on collisions, capture errors or more than 64 frames. The test
`graphics::layers::machine_builds_and_plays_graphics` checks seven frames in one
game. Frame 6 must show both rows and retain the dialogue. On failure,
compare the reported bright pixel counts with the smoke log for each frame.
The new glyph case checks that a capture between lines preserves both new and cached letters.
The centered textbox case checks that opaque dialogue cannot hide either choice.
Use `cargo test --features e2e graphics::` on Linux. A successful build alone
does not verify pixels or input.

With `FBL_AUTOCLOSE=1`, set `FBL_SMOKE_TEXTURE_BYTES` to exercise eviction
with small fixtures. The eviction case allows one 16×16 RGBA texture (1024
bytes), changes scenes twice and verifies the returned backdrop and a single
warning for a corrupt gallery tile. The default cache budget is 256 MiB of
decoded RGBA data. Visible textures and transitions stay pinned even above
budget. Decoder buffers and driver allocations are outside this estimate.
The renderer polls up to four background requests per frame, checks file
timestamps at most once per second per cached path and retries a failed load
after five seconds or when a timestamp change is detected.

The proportional dialogue case checks two equal-length lines. Only the wide
letters should reach a second row, and neither line should enter the right
margin. The display-free overlay tests resize the window between selection
and activation, then check the selected save or rollback target.

The generated `window.rs.txt` adapter requests row zero after 4096 pauses
and a final line. It verifies the absolute rollback position and the number
of waits replayed after the oldest half of the journal has expired.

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

## Scaling

Run `cargo test -p fabellum-cli --features e2e --test scaling -- --nocapture`
for seven small builds and the sampler tests. The mixed scene builds dependencies and runs again with edited dialogue.
Dialogue, pauses, label chains, 64 conditional menus and one menu with
256 conditional choices reuse them. Each generated game runs with
closed input. The test checks its output and reports generation time, build
time and Rust and binary sizes.

Even if the workspace test fails, CI runs the ignored `large_games` test separately in the test job. See
`.github/workflows/ci.yml` for the Docker invocation. A cgroup v2 limit of
at most 3 GiB is mandatory. The ten-minute timeout includes dependency builds.
The suite covers 800 mixed groups, 65,536 lines, 800 pauses, 10,000 labels,
2,048 consecutive conditional menus and one menu with 2,048 choices.
The menu cases hide every choice and must reach the final line without input.
The container peak includes page cache and earlier builds. Linux samples
the CLI and its descendants every 50 ms. RSS values are unavailable on macOS.

- `tree_rss_kib` is the maximum sampled sum of live RSS, including Cargo,
  rustc and the linker. Shared pages can be counted more than once.
- `rustc_hwm_kib` is the largest observed VmHWM of one rustc process.

The sampler can miss short-lived processes and peaks between observations.
Large builds fail on missing samples or when the sampled process tree exceeds
1 GiB or a single compiler exceeds 768 MiB. The first Linux run peaked at
563,620 KiB and 373,464 KiB respectively across the five builds. The 3 GiB
container limit includes page cache and remains a separate safety measure.

## Ren'Py acceptance tests

The [acceptance contract](renpy-acceptance.md) describes the cases, the
expected output and how to enable a feature in the regular test suite.
To drive an implementation from failing tests, start with one group.

```sh
cargo test --locked -p fabellum-cli --test cli_e2e --features e2e roadmap::composite:: -- --ignored --test-threads=1
```

See the [Ren’Py compatibility inventory](renpy-compatibility.md) for additional strict project, terminal and pixel tests.
