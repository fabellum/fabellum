# Ren'Py project compatibility

Target [Ren'Py 8.6.2](https://www.renpy.org/release/8.6.2), [release tag 8.6.2.26112614](https://github.com/renpy/renpy/releases/tag/8.6.2.26112614).
The scope starts with source projects. The CLI currently walks `.rpy` files
and merges them into one FBL script. Archive extraction, compiled scripts,
foreign save files and platform services need separate decisions.

This is a working inventory. A test covers its particular example. The
examples are original specifications derived from the manual and source
review. They have not yet been recorded against a running reference SDK.
The [online manual](https://www.renpy.org/doc/html/) changes over time.
Verify ambiguous behaviour against the tagged SDK before changing an
expectation. Keep reference saves, preferences and persistent data isolated.

## Running acceptance

For SDK comparisons, see [Differential acceptance](renpy-differential.md).
The commands below run the written Fabellum contracts independently.

From the repository root, the first command runs all new examples including
known gaps. The second isolates a single case. The third runs the earlier
strict matrix. The last runs promoted regression tests.

```sh
cargo test --locked -p fabellum-cli --test cli_e2e --features e2e parity:: -- --include-ignored --test-threads=1
cargo test --locked -p fabellum-cli --test cli_e2e --features e2e parity::data::python_branch -- --include-ignored
cargo test --locked -p fabellum-cli --test cli_e2e --features e2e roadmap:: -- --include-ignored --test-threads=1
cargo test --locked --workspace --features e2e
```

[Terminal examples](../crates/fabellum-cli/tests/scenarios/parity/)
run through multi-file import, warning checks, graphics source generation,
native terminal compilation and exact output comparison. Input sequences
reuse the game directory but start new processes. The trace is Fabellum's
terminal representation of the expected decisions, text and media events.
It cannot establish timing, layout, sound playback or visual fidelity.
The [CLI filesystem tests](../crates/fabellum-cli/tests/cli_e2e.rs)
separately exercise discovery and output publication.

[Visual examples](../crates/fabellum-cli/tests/scenarios/roadmap/matrix/reference.rs)
have two stages. `generation` checks both backends. `pixels` exists only
on Linux with `e2e` and uses Xvfb. It compares a first playthrough with
one restarted from a slot saved at the first interaction. A generation
pass alone says nothing about the rendered frame. Each strict pixel group
uses its own isolated display. Run them serially.

For a new terminal example, give `example!` a unique name, a script,
definitions and input/output pairs. A second file beginning with `translate `
is treated as a translation catalog. Include a discriminating branch
or an exact effect trace. Exercise both outcomes when player input matters.
Use `#[ignore="specific missing behaviour"]` for a pending example.
Remove that marker only after the strict test passes. Preserve inputs,
expected results and budgets. For visual groups promote generation and
pixels independently, moving verified pixels into the shared graphics
suite. The older [matrix](renpy-acceptance.md) uses `Case::gaps()` instead.

## Evidence at the initial baseline

| Group | Regular checks | Pending checks | What the examples discriminate |
| --- | ---: | ---: | --- |
| [Flow](../crates/fabellum-cli/tests/scenarios/parity/flow.rs) | 3 | 6 | Cross-file menu routes, loop boundaries, dynamic scope, computed transfers, label results, local labels, menu sets and return sites |
| [Data](../crates/fabellum-cli/tests/scenarios/parity/data.rs) | 0 | 10 | Python block effects, init priorities, stores, aliasing, floor division, rebinding, short circuiting, chained comparisons and persistence |
| [Interface](../crates/fabellum-cli/tests/scenarios/parity/interface.rs) | 3 | 8 | Escapes, comments, Unicode, speaker names, interpolation, translation units, screen scope, use, loops and action lists |
| [Media](../crates/fabellum-cli/tests/scenarios/parity/media.rs) | 1 | 5 | Channel order, computed paths, dictionary lookup, conditional choice, initialization, voice and repeated music |
| Visual generation | 3 | 4 | Placement, relative order, attribute inheritance, expressions, layered images and screen changes |
| Linux pixel groups | 0 | 7 | The same visual scripts, 11 rows with 20 wait frames per playthrough |

The first strict macOS run passed 10 checks. Of the 33 failures, 31
stopped at import diagnostics and two at code generation. Seven Linux
pixel groups still need a run. Counts describe the initial baseline only.
Use `-- --list` with the same test filter for current names. The earlier
matrix and the native FBL tests are additional evidence.

## Additional route and expression checks

[Routes](../crates/fabellum-cli/tests/scenarios/parity/routes.rs) adds five regular
and four pending cases. Choosing identical captions must preserve button
identity. A jump inside a call must retain the caller. A label ending
without a return must reach the next label in the same file.

[Values](../crates/fabellum-cli/tests/scenarios/parity/values.rs) adds four regular
and twelve pending cases. Each expression runs twice with different store
values. The required trace is `yes` then `no`. Both an unconditional branch
and a stale result fail this check.

Of these 25 cases, eight raised import diagnostics and five failed generation.
Three built and ran with wrong output (`fallthrough`, `negative_modulo`,
`true_division`). Run just this batch with

```sh
cargo test --locked -p fabellum-cli --test cli_e2e -- parity::routes:: parity::values:: --include-ignored
```

## Saving and revisiting imported choices

Run all [checkpoint scenarios](../crates/fabellum-cli/tests/scenarios/parity/checkpoints/)
from the engine repository. Omit `--include-ignored` to run only the
promoted cases. To isolate one failure, append its module and name to
the filter, for example `parity::checkpoints::lifecycle::after_load_hook`.

```sh
cargo test --locked -p fabellum-cli --test cli_e2e parity::checkpoints:: -- --include-ignored
```

Each example imports two source files, checks graphics generation and
builds the native terminal game. A test renderer drives the generated
game through its public UI requests in a separate executable. Cargo
compiles the driver once per story. Each phase starts a fresh process in
the same temporary project. Only files can carry state between processes.
The slots use Fabellum's format. These tests do not read Ren'Py save files
or measure pixel output or audio quality.

| Phase | Expected behaviour |
| --- | --- |
| Record and fork | Save on the menu, pick left and save on line A. Reload the menu, pick right and save on line B. Replay neither the initial sound nor the prefix when restoring. |
| Read each branch | Repaint the correct line, then reach the corresponding ending. |
| Missing and switch | Retry a menu after a missing load without committing the choice. In another run load the right slot from the left branch. |
| Rewind twice | From a fresh game rewind to the menu and choose right. From a loaded menu rewind to its new history origin and choose left. |
| Overwrite and read | Load left, save over right, then check that right now leads to ending A. |
| Truncate and recover | Truncate right to one byte and retry its load from a menu. Check that the original left slot still works in another process. |

The initial 20 cases include nine regular checks and eleven pending.
Nine pending examples stop at import diagnostics. Returning a value from
a label reaches generation but leaves `_return` undefined. The
[`after_load` hook](https://www.renpy.org/doc/html/label.html#special-labels)
example reaches playback and detects a missing increment after the first
load. Slots saved again after a load must preserve that increment.

To add a case, use `checkpoint!` with a script and definitions. Start
with `"boot"`, play `"once.wav"`, then narrate `"before"`. Offer exactly
`Left` and `Right`. Show `"A"` or `"B"` at the save point and derive
`"done A"` or `"done B"` from restored state. The driver checks every
expected interaction in order and rejects extra or missing steps.
Keep a failing case individually selectable until all its phases pass.

## Dialogue and localization

Run the [dialogue cases](../crates/fabellum-cli/tests/scenarios/parity/dialogue/)
with the same CLI target. Filters such as `parity::dialogue::translation::`
or `parity::dialogue::speakers::string_speaker` select smaller groups.

```sh
cargo test --locked -p fabellum-cli --test cli_e2e --features e2e parity::dialogue:: -- --include-ignored --test-threads=1
```

| Group | Regular | Pending | Behaviour under test |
| --- | ---: | ---: | --- |
| Speakers | 1 | 10 | Literal and variable names, anonymous speech, dynamic names, affixes, inheritance, conditions, narrator and continuations |
| Text | 6 | 6 | Quotes, whitespace, Unicode, escaped brackets, nested formatting, pacing markers and menu captions |
| Interpolation | 0 | 11 | Updated values, scope, indexing, numeric formats, case flags, literal markup, recursive substitution and choices |
| Translation | 1 | 10 | Inactive and default catalogs, switching and resetting languages, split files, context keys, fallback, dialogue IDs, side effects and speaker names |
| Graphics generation | 1 | 2 | Width control, relative size and nested colours |
| Linux pixels | 0 | 3 | Compare glyphs in consecutive frames on an isolated display |

The first 45 tests compare exact terminal transcripts. The proposed terminal
format keeps visible words and speaker names, omits formatting commands and
preserves the branch selected by each button. The pacing case checks the
words only. The Unicode case compares code points, without inferring font
coverage or reading direction. The translation cases supply project paths
directly to the importer, including files in nested `tl/` directories.
The existing CLI tests cover filesystem discovery separately.

The [visual probes](../crates/fabellum-cli/tests/graphics/dialogue.rs)
compare the first and third lines to detect leaked styles. On the second
line they measure the relative widths of narrow and wide glyphs, both
dimensions of doubled text, or the red, green, red and white sequence of
nested spans. A generation failure blocks its corresponding pixel probe.
Two synthetic tests exercise the measurement code without Xvfb. Only a
rendered game establishes the actual on-screen result.

The initial macOS run exposed four silent differences. The game used
`pilot` instead of its current string value, preserved redundant spaces
and literal space escapes, displayed `Pay [cost]` instead of `Pay 5`, and
ignored default-language menu translations. The remaining 35 failing
checks stopped at an import diagnostic. Compare these examples with a
reference SDK before certifying compatibility.

## Stage, transitions and sound

Run just this group with

```sh
cargo test --locked -p fabellum-cli --test cli_e2e --features e2e -- parity::channels:: parity::transitions:: parity::visual::stage:: --include-ignored --test-threads=1
```

| Group | Regular | Pending | Scope |
| --- | ---: | ---: | --- |
| [Channels](../crates/fabellum-cli/tests/scenarios/parity/channels.rs) | 7 | 4 | Music selected by a route or call, interruption and repetition of effects, voice lines, Unicode paths, audio definitions, Python controls and restart after stop |
| [Transitions](../crates/fabellum-cli/tests/scenarios/parity/transitions.rs) | 7 | 1 | Inline and standalone effects, instant boundaries, numeric arguments, a named transition, tagged exits and branching |
| [Stage generation](../crates/fabellum-cli/tests/scenarios/roadmap/matrix/stage.rs) | 7 | 9 | Scene clearing, tag replacement, placement, depth, screens, layers, transition endpoints, geometry and ATL |
| Stage pixels on Linux | 0 | 16 | Each stage project is checked on first play and after loading a slot in another process |

The [fade protocol test](../crates/fabellum-cli/tests/scenarios/parity/fades.rs.txt)
executes a generated story. It checks music fade-in, crossfade parameters,
independent sound and music stop durations and a subsequent track without
fades. The terminal transcript alone omits these durations. Neither test
measures the waveform or proves that a device can play the asset.

The stage cases specify 39 frames per pass across all projects. One
additional integrity test checks frame counts and sample coordinates
without running a game. It is excluded from the compatibility counts.
In the initial strict run, 21 of 35 non-pixel cases passed. The other
14 stopped at import diagnostics. An early diagnostic, such as a skipped
transform property, can prevent later statements from being tested.

The geometry cases probe inside and outside solid sprites. ATL samples
cover opacity, movement after a pause, interruption at an absolute time
and a finite repeated block. The transition cases inspect the final
composition and the commands sent by the game. They cannot establish
the blend curve or whether multiple changes animated together. Keep
the pixel tests pending until verified on Linux with Xvfb.

## Python and initialization

Run all 41 cases, including pending contracts, with

```sh
cargo test --locked -p fabellum-cli --test cli_e2e parity::python:: -- --include-ignored
```

[These fixtures](../crates/fabellum-cli/tests/scenarios/parity/python)
supply `definitions.rpy` and `script.rpy` in filename order. Each requires a
warning-free import, graphics code generation and exact terminal output.
The harness checks observable branches and menu routes without executing
Python on behalf of the importer.

| Module | Regular | Pending | Scope |
| --- | ---: | ---: | --- |
| `initialization` | 3 | 9 | Literal and computed defaults, fresh runs, priorities, file order, offsets and named stores |
| `functions` | 0 | 10 | Arguments, scope, closures, recursion, short circuiting, exceptions, imports, loops and menu guards |
| `collections` | 0 | 11 | Copying, slices, unpacking, comprehensions, maps, sets, stable sorting, truth tests, generators and inventory choices |
| `objects` | 0 | 8 | Independent and shared instances, properties, inheritance, truth tests, callable objects, bound methods and spending |

At the initial run all 38 pending cases stopped at import warnings.
Later stages remain unverified for them. The three regular cases use
literal declarations, assignments and calls between labels. They do
not establish general Python support. SDK comparison and pixel checks
are outside this group.

## Source and behaviour map

Each row names example coverage or a specific next observation. Open means
this inventory has no acceptance evidence for the entire behaviour.
Existing Fabellum implementations may cover parts of an open row.

| Area and reference | Current evidence or next required observation |
| --- | --- |
| [Files and grammar](https://www.renpy.org/doc/html/language_basics.html) | `quoted_hash` and existing continuation tests. Open logical lines, multiline strings, escaped whitespace, offsets, alternate file roots and diagnostics across files. |
| [Lifecycle](https://www.renpy.org/doc/html/lifecycle.html) | `init_order` is pending. See `python::initialization` for file ordering, offsets and defaults. Check splash, main menu, restart and after-load hooks. |
| [Control flow](https://www.renpy.org/doc/html/label.html) | `flow` and `routes` cover a subset. Add argument expansion, special labels, context changes and restored return sites. |
| [Menus](https://www.renpy.org/doc/html/menus.html) and [conditions](https://www.renpy.org/doc/html/conditional.html) | Filtered choices and loops have examples. Add disabled options, choice arguments, empty menus and selection history across loads. |
| [Python and stores](https://www.renpy.org/doc/html/python.html) | `data` is pending. Separate expression support from arbitrary Python execution. See `python` for stores, functions, containers and classes. Extend coverage to engine callbacks, project modules and JSONDB. |
| [Persistent data](https://www.renpy.org/doc/html/persistent.html) | `persistent_counter` uses separate processes. Open merging, missing fields, shared persistence and independence from rollback. |
| [Dialogue](https://www.renpy.org/doc/html/dialogue.html) | `speaker_name` is pending. See the speaker cases above. Add attributes, transitions, auto-advance and callbacks. |
| [Text](https://www.renpy.org/doc/html/text.html) | Add timing checks for pauses, outlines, ruby, vertical layout, fallback fonts, bidirectional text and custom tags. |
| [Translation](https://www.renpy.org/doc/html/translation.html) | `translated_block` and `translated_choice` are pending. Extend the dialogue cases to alternate IDs, locale-specific resources, font switches and voice paths. |
| [Images](https://www.renpy.org/doc/html/displaying_images.html) | Earlier Composite and tag cases cover a subset. `visual` adds expression replacement, attribute retention and behind. The stage cases add scene clearing and layer isolation. Check image discovery, scene lists and missing-image fallback. |
| [Transforms](https://www.renpy.org/doc/html/transforms.html) and [properties](https://www.renpy.org/doc/html/transform_properties.html) | Existing pending matrix covers dynamic depth, chains and a subset of ATL. Add event transitions, independent time bases, cropping, clipping, rotation, anchors and callbacks. |
| [Layered images](https://www.renpy.org/doc/html/layeredimage.html) and [displayables](https://www.renpy.org/doc/html/displayables.html) | `layered` checks group defaults and replacement. Open automatic attributes, conditions, proxies, masks, tiling, dynamic displayables and oversampling. |
| [Transitions](https://www.renpy.org/doc/html/transitions.html) | Capture old, midpoint and new frames on a deterministic clock. Test skipped transitions, per-layer effects and paired with clauses. |
| [3D](https://www.renpy.org/doc/html/3dstage.html), [color](https://www.renpy.org/doc/html/matrixcolor.html), [Live2D](https://www.renpy.org/doc/html/live2d.html) | Open camera, depth, shaders, premultiplied alpha, meshes, external model dependencies and animation blending. |
| [Screens](https://www.renpy.org/doc/html/screens.html) and [actions](https://www.renpy.org/doc/html/screen_actions.html) | Screen fixtures cover selected choices and parameters. Check refresh on a new interaction, scope, use, loops, action lists, zorder, modality, focus, sensitivity, keyboard and timers. |
| [Styles](https://www.renpy.org/doc/html/style.html) and [built-in screens](https://www.renpy.org/doc/html/screen_special.html) | Open inheritance, state prefixes, variants, custom say, choice, input, history, file picker, preferences, confirmations and game menu. |
| [Interaction](https://www.renpy.org/doc/html/drag_drop.html) | Open drag targets, input validation, key bindings, mouse, gestures, viewport scrolling, controller navigation and self-voicing. |
| [Narrative modes](https://www.renpy.org/doc/html/nvl_mode.html) | Open NVL paging, multiple speakers, side images, bubbles, history, replay, galleries, music room and achievement state. |
| [Audio](https://www.renpy.org/doc/html/audio.html), [voice](https://www.renpy.org/doc/html/voice.html), [movies](https://www.renpy.org/doc/html/movie.html) | `media` and `channels` check commands and fade durations. Open queues, channel registration, filters, mixing, synchronization, voice tags, automatic voice, video alpha and skip. Verify PCM and frames separately. |
| [Saves and rollback](https://www.renpy.org/doc/html/save_load_rollback.html) | See the imported checkpoint cases above. Add rollback barriers, roll-forward, replay and user-defined objects. Decide separately whether to migrate existing saves. |
| [Creator statements](https://www.renpy.org/doc/html/cds.html), [custom displayables](https://www.renpy.org/doc/html/cdd.html), [Python scripts](https://www.renpy.org/doc/html/ren_py.html) | Open custom parsers, lifecycle callbacks, event handlers, render invalidation and extension dependencies. Unavailable extensions need actionable diagnostics. |
| [Distribution](https://www.renpy.org/doc/html/build.html) and [configuration](https://www.renpy.org/doc/html/config.html) | Open archive layout, assets, configuration, resolution, preferences, platform variants, native dependencies, updates, downloads, networking, clipboard and purchases. Track platform support separately from script translation. |

## Differences to resolve

- At 960 × 600 a 180 × 380 image aligned to the bottom begins at y=220.
  A vertically centered image begins at y=110. The [built-in positions](https://www.renpy.org/doc/html/transforms.html#built-in-transforms)
  distinguish `center` from `truecenter`. The existing Composite matrix
  uses `center` with a centered canvas. The new `alignment` case samples
  y=160 and y=300. Review changing the old fixture to explicit `truecenter`
  before correcting the importer. Keep its clipping and color assertions.
- A shown screen can depend on a global that changes between interactions.
  `screen_refresh` changes that global twice without another show. The
  current renderer receives placements at show time. Validate refresh and
  restoration together.
- FBL §4.16 defines its own typed equality and bare screen return. Verify
  the origin of each value before translating. A return from a label,
  `Return(value)` in a screen and a menu action have different contexts.
- A warning about skipped Python can change the ending of a game. The
  strict positive examples reject warnings. A successful import exit
  status alone cannot certify semantic equivalence.

## Source review and next evidence

The [tagged translation code](https://github.com/renpy/renpy/blob/8.6.2.26112614/renpy/translation/__init__.py)
was available in part. Additional inspection used the moving upstream
branch for the [parser](https://github.com/renpy/renpy/blob/master/renpy/parser.py),
[execution nodes](https://github.com/renpy/renpy/blob/master/renpy/ast.py),
[context stack](https://github.com/renpy/renpy/blob/master/renpy/execution.py),
[screen parser](https://github.com/renpy/renpy/blob/master/renpy/sl2/slparser.py),
[media statements](https://github.com/renpy/renpy/blob/master/renpy/common/000statements.rpy),
[translations](https://github.com/renpy/renpy/blob/master/renpy/translation/__init__.py)
and [save system](https://github.com/renpy/renpy/blob/master/renpy/loadsave.py).
Only selected paths have been read. Verify against the release before
claiming compatibility for a version.

Next, run the original examples in a clean SDK project with explicit
960 × 600 geometry and generated assets. Record selected choices, label
sequence, text, variables, audio events and frame probes. Replay equivalent
input after a restart and rollback. Compare the observed outcomes to
Fabellum. For larger projects report the first divergent interaction and
the diagnostic file and line. Keep separate counts for import, build,
playback, visual checks and unverified paths.
