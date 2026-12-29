# Fabellum

**Stories, compiled.**

A visual novel engine written in Rust. You write your story in a plain-text script,
and the compiler turns it into native builds for Windows, macOS, and Linux.

Fabellum is a spiritual successor to [Ren'Py](https://renpy.org): same idea — a tiny,
readable scripting language and a fast path from "I have a story" to "my story is a game" —
but with a native toolchain instead of an interpreter. No 400 MB installer, no bundled Python
runtime, no "please download 200 MB before you can play". The game is a binary that starts instantly.

> **Status:** early development. The script format and API will change. Star the repo to follow along.

---

## Why Fabellum

- ⚡ **Native speed.** Compiled, not interpreted. Instant launch, small memory footprint, smooth on weak hardware.
- 📦 **Native builds.** Windows, macOS, and Linux from a single codebase. WebAssembly support is under development.
- 🪶 **The script is the game.** Stories live in `.fbl` files — plain-text Fabellum Script: diffable, reviewable, version-controllable, AI-tool friendly.
- 🆓 **The engine is free forever** under AGPLv3. No royalties, no license server, no telemetry, no account required to build.

## Quick start

```bash
# From a checkout of this repository:
cargo install --path crates/fabellum-cli
fabellum new hello
fabellum run hello             # transpile, compile, and play
```

`fabellum run` builds your story with the system Rust toolchain and plays it
right in the terminal. Use `fabellum run hello --graphics` to play in a
window or `fabellum build hello` to build without launching. Both renderers
use the same native state machine. Current saves live in `saves/fsm/`.
Older label-based saves are unsupported.

The installed CLI carries the runtime and graphics sources, bundled font
and licenses. You can move the CLI away from the checkout. Building games
still requires Rust, Cargo, third-party crates and native platform libraries.
Each build installs the required sources under `.fabellum/build/sdk`.
Keep your changes outside this generated directory.

Graphics games use Kira for WAV and Ogg Vorbis playback. On Debian and
Ubuntu, install `pkg-config` and `libasound2-dev` before building with
`--graphics`. Native games stream background tracks longer than ten
seconds from disk. Short clips are decoded once and shared.

To share intermediate Cargo artifacts across trusted projects, set
`FBL_BUILD_CACHE` to an absolute directory, for example
`export FBL_BUILD_CACHE="$HOME/.cache/fabellum"`. This uses Cargo's
`build.build-dir` support. Each project keeps its own executable under
`.fabellum/build/target` even when games have the same name.
The CLI separates cache entries by SDK contents and assigns each shared
build a project-specific Cargo version. Moving a project triggers a fresh
game build and preserves its save identity.

## Your first scene

```fbl
# scenes/study.fbl

label start:
    scene study at dusk with fade
    narrator "The rain hadn't stopped for three days."

    show mei happy
    mei "You're late."

    menu:
        "Open the letter.":
            trust += 1
            jump letter
        "Ask about the noise.":
            jump noise

label letter:
    mei "(She never mentioned a letter.)"
    jump end_chapter
```

Everything else — images, audio, fonts, localization tables, save slots, the gallery,
achievements — is a library call away.

## How it compares

| | Ren'Py | Fabellum |
|---|---|---|
| Runtime | Python interpreter, bundled | Native, compiled |
| Startup | Seconds on cold start | Instant |
| Mobile | Possible, awkward | Not yet implemented |
| Ecosystem | 20 years of libraries and tutorials | Starting from zero |
| Script | `.rpy`, Python-flavoured | `.fbl` (Fabellum Script), minimal and typed |

We're not trying to be a general-purpose engine. Fabellum does one thing — visual novels
and narrative games — and does it fast.

## Development

The engine is developed test-first. Every commit passes the same three checks
the CI pipeline runs:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets
cargo test --workspace
```

To run them automatically before every commit, install the pre-commit hook
once per checkout:

```bash
git config core.hooksPath .githooks
```

Use `cargo test` for the standard suite and `cargo test --features e2e`
to include graphics checks. Linux CI runs the games under Xvfb. On macOS
the feature compiles and links the games without opening windows.
See [Testing](docs/testing.md) for pixel checks and individual scenarios.

## Licensing

- **The engine is AGPL-3.0.** See [LICENSE](LICENSE).
- **Your games are not covered by it.** Everything you make with Fabellum — scripts, art,
  audio, builds — is entirely yours. Release it for free, sell it, or keep the source closed.
  No royalties, ever. See [LICENSE-OUTPUT](LICENSE-OUTPUT).
- **Fabellum Studio** (the browser editor) and **Fabellum Press** (cloud builds) are separate
  products with their own terms and subscriptions. They are not required to use the engine.

## Community

- Discord: [discord.gg/7fdxVYhsCh](https://discord.gg/7fdxVYhsCh)
- Issues and RFCs: [github.com/fabellum/fabellum](https://github.com/fabellum/fabellum)

---

*Fabellum — from the Latin `fabula`, a story; `fabella`, a little tale. Little stories, made everywhere.*
