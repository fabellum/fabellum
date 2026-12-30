# Fabellum Script v0.1 — Specification (Draft)

> **Status: Draft v0.1** — open for review. Syntax and semantics may change before 1.0.
> This is the open specification of the Fabellum Script format (`.fbl`).

## 1. Overview

Fabellum Script (`.fbl`) is the language for writing stories in Fabellum. It is a small,
readable, indentation-based scripting language designed for visual novels and narrative games.

Design goals:

- **Readable and diffable.** Plain text; friendly to version control and code review.
- **Native speed.** `.fbl` is transpiled to Rust, which `rustc` compiles into a native binary.
  The story becomes real Rust code that calls the `fabellum-runtime` library.
- **Familiar to Ren'Py developers.** The syntax is deliberately inspired by Ren'Py (`.rpy`), so
  porting an existing story is mostly a mechanical mapping. A `.rpy` → `.fbl` importer is planned
  (see §8); the language is shaped now to keep that path open.
- **Minimal and typed.** Fewer concepts than a general-purpose language; variables are typed
  (inferred or annotated).

This document specifies **v0.1** — the minimum viable core, enough to write and play a branching
visual novel. Everything beyond the core is listed in §9 as out of scope for this version.

## 2. Lexical structure

### 2.1 Comments

`#` starts a comment that runs to the end of the line.

```fbl
# This is a comment.
scene study  # trailing comment
```

### 2.2 Statements and blocks (indentation)

Fabellum Script is **indentation-based**, like Ren'Py and Python. A block is introduced by a
header line ending in `:` and consists of the indented lines that follow. Indentation must be
consistent. LF, CRLF and CR each count as one line break. **4 spaces** per level is the convention (tabs are accepted but discouraged).

```fbl
label start:
    scene study
    narrator "A quiet room."
```

### 2.3 Identifiers

Identifiers start with a letter or `_`, followed by letters, digits, or `_`. Label names,
character names, and variable names follow this rule.

### 2.4 Literals

- **Strings:** `"double"` or `'single'` quotes. Supported escapes include `\n`, `\r`, `\t`, `\a`, `\b`, `\f`, `\v`, `\"`, `\'` and `\\`.
- **Integers:** `0`, `42`, `-7`, `1_000` (underscores allowed as digit separators).
- **Floats:** `3.14`, `-0.5`, `1.0e3`.
- **Booleans:** `true`, `false`.
- **Null:** `null` (absence of a value).

### 2.5 Keywords

Reserved words: `label`, `scene`, `show`, `hide`, `image`, `transform`, `style`, `table`,
`language`, `narrator`, `music`, `ambient`, `sound`, `voice`, `menu`, `if`, `elif`, `else`, `jump`,
`call`, `return`, `pause`, `while`, `break`, `continue`, `pass`, `let`, `with`, `at`, `and`, `or`, `not`,
`true`, `false`, `null`, `save`, `load`, `preload`, `overlay`, `main_menu`, `gallery`, `screen`.

A line that begins with an identifier that is **not** a keyword, followed by a string, is
character dialogue (§4.4).

## 3. Program structure

A Fabellum project consists of one or more `.fbl` files. **Labels are project-wide** and must be
unique across files (like Ren'Py). Execution begins at the label named `start` (the entry point
may be overridden in project settings).

```fbl
# story.fbl
label start:
    jump chapter1

# chapters/ch1.fbl
label chapter1:
    scene room
    narrator "..."
```

## 4. Core statements

### 4.1 `label`

Introduces a named block — a jump target and a section of the story. A label may declare
parameters (§4.1a).

```fbl
label start:
    ...
```

Labels are visible throughout the project. Falling through a nested label
executes its body and continues with the enclosing block. A jump to that
label from within its body restarts it. Entry from outside the parent
has no implicit continuation in the parent. A saved position preserves
the continuation of the actual path taken.

A nested label starts a new control-flow scope for `break` and `continue`.
Only loops inside that scope are eligible.

### 4.1a Label parameters

A label may declare parameters, each with a literal default value:

```fbl
label endgame(pause_length = 4.0):
    if pause_length > 2:
        narrator "A long wait."
```

A parameter without a default is **required**: every `call` of the label must pass it
(§4.8). In the body a parameter is a variable of the label; its type is inferred from
its default expression — or, when it has no default, from the first `call` argument that
passes it. A parameter and a `let` of the same name share one variable when their types
agree; a collision on type is rejected, and a default-less parameter that no `call` ever
passes has no type to infer — also rejected.

Arguments are evaluated before parameter bindings change. Entry by `jump`
uses declared defaults or the zero value of the inferred type. Re-entering
a nested parameterized label resets its parameters.

### 4.2 `scene`

Sets the background image.

```fbl
scene <image> [at <variant>] [with <transition>]
```

`scene study at dusk with fade` sets the background to image `study`; `at dusk` selects a
variant/position; `with fade` plays a transition while the change happens. Image loading and
variants are a `fabellum-runtime` concern — the spec fixes the syntax.

A `scene` statement resets the dialogue frame: sprites, the menu, and the textbox are
cleared, so the new picture is shown without previous text. The textbox band itself is
drawn only when there is text — a screen without dialogue (a menu, a gallery, a `pause`)
displays the picture as-is.

### 4.3 `show` / `hide`

Displays or removes a character sprite.

```fbl
show <character> <expression> [as <tag>] [at <transform>] [with <transition>]
hide <tag> [with <transition>]
```

`show mei happy` displays character `mei` with expression `happy`; `hide mei` removes them.
`at center` places the sprite with the transform `center` (§4.3b); `with fade` plays a
transition while the sprite appears or leaves (§6). Sprites and expressions are
resolved by the runtime; the spec fixes the syntax.

`as <tag>` names the sprite instance: `show ruby as first` shows one instance named `first`,
and a later `show ruby as first` replaces it, while `show ruby as second` shows a separate
instance that coexists with the first. The tag defaults to the character name, so untagged
behavior is unchanged — `show mei happy` and `show mei sad` replace a single instance.
`hide` removes the instance the tag names; an untagged sprite is removed by its character
name.

The `at` clause may also carry a parameterized placement — `at Fullpan(15.0)` — naming a
Ren'Py transform the story never defines. Like a parameterized transition (§6) it is kept
as one opaque string and passed to the renderer unchanged; an unknown name shows the sprite
at the renderer's default placement.

### 4.3a `image`

Defines an image: binds a name to an asset path. Definitions live at the top level of a file
and are registered once, at startup.

```fbl
image street = "art/street.png"
image eileen happy = "art/happy.png"
```

The name is one or more words joined with spaces, so it matches the lookup keys of `scene`
(`<image> [at variant]`) and `show` (`<character> <expression>`). When a scene or sprite is
shown, a definition is consulted first: the specific key (`street`, `eileen happy`) wins over
the bare name; a miss falls back to the conventional asset lookup. Redefining a name replaces
its path. The lookup itself is a `fabellum-runtime` concern — the spec fixes the syntax.

Names may be statement keywords: `scene menu`, `show pause happy`, and `image pause menu = ...`
all parse, as in Ren'Py, where image and character names may collide with keywords. The
transition keywords `at` and `with`, the tag keyword `as`, the expression operators, and
the literals `true`, `false`, and `null` are never names.

A definition may also bind a name to a composite image — a canvas built from several
layers, like Ren'Py `Composite((W, H), (x, y), ...)`. The canvas size comes first; after
it, each layer follows an optional position `(x, y)` — relative to the canvas top-left,
defaulting to `(0, 0)` — and the layer image:

```fbl
image badge idle = Composite((180, 380), (0, 0), "art/red.png", (60, 140), "art/badge.png")
```

A layer image is one of:

- a path string `"art/red.png"`, drawn at its natural size;
- `Transform("art/red.png", alpha=0.5)` — drawn at the given opacity;
- `Scale("art/red.png", 90, 190)` — stretched to the given pixel size (Ren'Py
  `im.Scale`; Fabellum Script has no module syntax, so the `im.` prefix is dropped);
- a nested `Composite((W, H), ...)`, drawn as one layer of the outer canvas.

Canvas dimensions are positive integers; positions are integers within the signed 32-bit
range and must be followed by a layer image; a composite needs at least one layer.
Composites register like any other definition and draw as a single image from `scene`
and `show`; how the layers are rasterized is a `fabellum-video` concern.

### 4.3b `transform`

Defines a reusable sprite placement, used by `show ... at NAME` (§4.3). Definitions live at
the top level of a file and are registered once, at startup; redefining a name replaces it.

```fbl
transform center:
    xalign 0.5
    yalign 1.0
```

Each line sets one property to a numeric value (optionally negative):

| Property  | Meaning                                                         |
| --------- | --------------------------------------------------------------- |
| `xalign`  | horizontal anchor, 0.0 (left) to 1.0 (right)                     |
| `yalign`  | vertical anchor, 0.0 (top) to 1.0 (bottom)                       |
| `xpos`    | horizontal anchor point, fraction of screen width; overrides `xalign` |
| `xanchor` | horizontal anchor of the sprite, fraction of its width (default 0.5) |
| `ypos`    | vertical anchor point, fraction of screen height; overrides `yalign` |
| `yanchor` | vertical anchor of the sprite, fraction of its height (default 0.5)  |
| `zoom`    | scale factor, 1.0 is the natural size                            |
| `rotate`  | rotation in degrees, clockwise                                   |
| `alpha`   | opacity, 1.0 fully opaque, 0.0 invisible                         |

`xpos`/`ypos` place the sprite's anchor point (Ren'Py `xpos`/`ypos`): the left/top edge
lands at `pos * screen − anchor * sprite`, where the anchor (`xanchor`/`yanchor`, a
fraction of the sprite) defaults to 0.5. An explicit `xpos`/`ypos` overrides the matching
`xalign`/`yalign`; the tied case `xpos 0.5 xanchor 0.5` is exactly `xalign 0.5`.

Unset properties keep the renderer's default. Animated properties (tweens, e.g.
`linear 1.0 xalign 0.5`) are deferred — v0.1 values are static.

### 4.3c `style`

Applies a named textbox style to everything that follows, like `music`: `style` is a
statement, not a definition, and it applies from its position onward. Styles may appear
inside labels (a chapter can restyle the dialogue); a top-level `style` is not supported.
Restating a name replaces the style outright — unset properties fall back to the
renderer's default, they do not carry over from the previous statement.

```fbl
style dark:
    size 28
    color "#ffffff"
    background "#101010"
    alpha 0.9
    yalign 0.5
```

Each line sets one property:

| Property     | Kind   | Meaning                                              |
| ------------ | ------ | ---------------------------------------------------- |
| `size`       | number | dialogue text size in pixels                         |
| `color`      | color  | dialogue text color (`#rrggbb`)                      |
| `speaker`    | color  | speaker name color (`#rrggbb`)                       |
| `background` | color  | textbox background color (`#rrggbb`)                 |
| `alpha`      | number | textbox background opacity, 1.0 fully opaque         |
| `yalign`     | number | textbox vertical anchor, 0.0 (top) to 1.0 (bottom)   |

Colors are `#rrggbb` hex strings; any other format is rejected. Unset properties keep the
renderer's default. The name is kept for organization; it carries no inheritance.

### 4.3d `preload`

Warms the renderer's asset cache in the background, so the first `scene` or `show` that
uses the asset finds it already loaded:

```fbl
preload scene office
preload scene street at night
preload character mei happy
```

`preload scene` takes an image name and an optional `at` variant; `preload character`
takes a character name and an optional expression. Names resolve through image definitions
exactly like `scene` and `show` do (§4.3a). Preloading is a hint: renderers without a
texture cache ignore it, and a missing asset simply falls back to its placeholder when it
is used. It never blocks the story and never fails the run.

### 4.4 Character dialogue

A line beginning with a character identifier (not a keyword) followed by a string is that
character's dialogue.

```fbl
mei "You're late."
```

### 4.4a `narrator`

Narration with no visible speaker.

```fbl
narrator "The rain hadn't stopped for three days."
```

### 4.4b `pause`

Waits for the player to advance, showing nothing new.

```fbl
scene cg_rooftop with fade
pause
```

A `pause` is the "look at the picture" beat: in graphics mode the current frame stays on
screen until the player clicks or presses Space or Enter; in terminal mode it waits for one
line of input. It changes no state — text, speaker, and sprites are untouched — which makes
it the building block of CG galleries.

`pause` also takes a duration in seconds: `pause 2.5` waits at most 2.5 seconds, then the
story continues on its own. In graphics mode the player can still cut the wait short with a
click, Space, or Enter (Ren'Py parity); Esc keeps opening the save/load overlay. In terminal
mode the timer is the advance: the pause waits out the duration even without input. A whole
number is accepted too (`pause 3`).

### 4.5 `menu`

Presents choices; the story continues down the chosen branch.

```fbl
menu:
    "Open the letter.":
        trust += 1
        jump letter
    "Ask about the noise.":
        jump noise
```

Each choice is a `"prompt":` header followed by an indented block. After a choice's block
completes, execution continues with the statement following the `menu` — unless a `jump`, `call`,
or `return` redirects.

A menu may carry a label and at most one say menuitem — a `speaker "text"` line shown before
the choices:

```fbl
menu again:
    mei "Again?"
    "Go again.":
        jump again
    "Stop.":
        return
```

The label turns the menu into a loop: a `jump` to the menu's own label re-displays the menu
(say menuitem included) instead of leaving it; falling off the end of the menu breaks the loop
and the story continues past it. Menu labels are project-wide unique, like other labels.

A menu may also carry at most one caption — a bare string (no `:`) shown above the choices:

```fbl
menu:
    "What now?"
    "Open the letter.":
        jump letter
    "Ask about the noise.":
        jump noise
```

The caption is translated with the prompts and stored with the menu
presentation. It does not create its own journal entry.

A choice may carry a condition — a `"prompt" if <expr>:` header. A menu with at
least one condition evaluates every condition once, in declaration order, at
display time; only the choices whose condition holds are shown, and a choice
without a condition is always available:

```fbl
menu:
    "Agree." if trust > 5:
        jump accept
    "Refuse.":
        jump decline
```

The choice indexes the player picks are relative to the filtered list, not the
source order. When the menu is re-displayed — by a `jump` to its own label — the
conditions are evaluated again, so a choice can appear or disappear between
displays. If no choice is available the menu is silently skipped and execution
continues with the statement following the `menu`; a say menuitem is still shown
before the skip, because it runs ahead of the availability check.

The available indexes are part of the menu's durable state: they are stored in
the save and rebuilt on load, so a loaded checkpoint re-displays the same
filtered prompts without re-evaluating the conditions.

### 4.6 `if` / `elif` / `else`

Conditional branching.

```fbl
if trust > 3:
    mei "I trust you."
elif trust < 0:
    mei "I don't trust you."
else:
    mei "..."
```

A condition is evaluated by **truthiness** (§5): any value may be a condition — `false`, `0`,
`0.0`, and `""` are falsy, everything else truthy.

### 4.7 `jump`

Unconditional transfer of control to a label.

```fbl
jump letter
```

### 4.8 `call` / `return`

`call <label>` transfers control to a label and records a return point (the statement after the
`call`). `return` transfers control back to that point. This is how reusable scenes and recurring
interactions work — the called block runs, then the story resumes where it left off.

```fbl
label start:
    call greet
    narrator "We finally sat down to talk."
    jump end

label greet:
    mei "Hello there!"
    return

label end:
    narrator "To be continued..."
```

A `call` may pass arguments to the label's parameters (§4.1a), positionally and in order:

```fbl
label start:
    call endgame(2.5)

label endgame(pause_length = 4.0):
    narrator "The end."
```

Arguments are expressions evaluated at the call site. A `call` must pass at least the
required parameters and no more arguments than the label has parameters — the compiler
checks both. Ren'Py keyword arguments (`call f(mode = "fast")`) have no Fabellum
equivalent: arguments are positional only.

Falling off the end of a called label acts as an implicit `return`.
Each call stores a continuation and the previous parameter bindings in
a frame. Returning restores these bindings and keeps changes to globals.
The runtime rejects calls beyond 1,024 active frames.

### 4.9 Variables: declaration and assignment

`let` declares a variable; its type is inferred from the initializer (an annotation is allowed).

```fbl
let trust = 0              # inferred: int
let name: string = "mei"   # annotated
let missing: null = null   # equivalent to let missing = null
```

Assignment and compound assignment mutate an existing variable (no `let`):

```fbl
trust = 5
trust += 1
trust -= 2
```

As Ren'Py-compat sugar, an expression statement may be prefixed with `$`:

```fbl
$ trust += 1
$ unlock("gallery_art")
```

`$ expr` is equivalent to the bare `expr` statement. Use `$` for Ren'Py muscle memory and for
engine-API calls; `let` for declarations.

A `let` may also appear at the **top level** (outside any label). Such a statement runs exactly
once at startup, before the entry label, and is the idiomatic home for game-wide defaults and
constants — the counterpart of Ren'Py's `default` / `define` / `init` blocks. Top-level variables
are ordinary variables: labels read and mutate them like any other.

```fbl
let difficulty = 1              # set once at startup, before any label
let hero_name: string = "Mei"

label start:
    if difficulty > 0:
        narrator "Normal mode."
```

### 4.10 Control flow at the end of a block

A menu choice falls through to the next statement after the menu. A label
entered by a call returns to the saved continuation at its end. Without a
pending continuation, reaching the end of a top-level label or executing
`return` ends the playthrough. See §4.1 for nested labels.

The `pass` statement does nothing. It exists so a block — typically a `menu` choice — can have a
body even when no action should follow; imported Ren'Py scripts use it for choices that end
immediately.

### 4.11 `music` / `ambient` / `sound` / `voice`

`music "track"` starts looping background music at `track`, a path relative to the game
directory (e.g. `assets/audio/theme.ogg`). Playing a new track replaces the current one;
repeating the track that is already playing does nothing. `music stop` stops the music.

`ambient` controls a separate looping background channel. Both channels accept
`fadein N` on playback and `fadeout N` on replacement or stop. Durations
are nonnegative literal seconds. Zero applies the change immediately.
Each modifier may appear once, in either order. For example,
`music "next.ogg" fadeout 2 fadein 1` starts the new track immediately,
raises it from silence over one second and fades the old one out over two.
Neither fade blocks the story. Restoring a loop does not repeat its fade-in.
Stopping one channel leaves the other playing even if both use the same file.
Loading restores both loops before showing the scene. A channel already playing
the saved path continues uninterrupted. A silent channel in the save stops
the corresponding loop. One-shot effects and voice lines are not replayed.

A track or effect path may instead be a string expression computed at runtime,
such as `music theme` or `sound "hits/" + rank + ".ogg"`. It must evaluate to a
string; any other type is a compile error. A computed loop persists its
resolved path in the save, because a variable may drift after playback and the
compiled cue table cannot see variables — restoring therefore replays the path
that was actually playing. A computed one-shot effect is evaluated only when it
plays and is never persisted. The `stop` forms and `voice` stay literal paths.

`sound "path"` plays a one-shot sound effect at `path`.
`sound stop` stops all current effects. With `sound stop fadeout N` those
effects fade out over N seconds while the story continues. Both forms leave
voice, music, ambient audio and subsequently started effects alone. Stopping
an empty channel has no effect. Loading and rollback do not repeat the stop.

`voice "path"` plays a one-shot voice line at `path` — typically a recording of a character
speaking, synchronized with the dialogue on screen.

```fbl
label start:
    scene street at night
    music "assets/audio/theme.ogg"
    sound "assets/audio/click.ogg"
    voice "assets/audio/hello.ogg"
```

Renderers without audio ignore these statements; the terminal renderer announces them.

### 4.12 `save` / `load`

`save "slot"` records typed variables, the exact continuation, active
call frames and presentation state. A successful `load "slot"` replaces
the current session and continues **after the saved command**. Loading
does not repeat earlier assignments, choices, sounds or slot writes.

A save from the interface preserves the pending dialogue, menu or pause.
A timed pause stores its remaining duration. A save from an explicit
`overlay` continues after closing that overlay.

```fbl
label start:
    let trust = 0
    scene street
    narrator "Opening."
    save "s1"
    let trust = trust + 5
    menu:
        "Start over":
            jump start
        "Load checkpoint":
            load "s1"
```

Version 1 checkpoints live in `saves/fsm/`. The filename stem is the
lowercase hex encoding of the slot's UTF-8 bytes, or `_` for an empty name.
JSON contains the game identity, story revision, timestamp, checksum and
snapshot. A GPU thumbnail has a generation-specific PNG filename. Publishing
the JSON selects the matching thumbnail.

The runtime checks game, revision, schema, integrity, continuation and
presentation references before applying a save. Old label-based saves are
unsupported. A missing, incompatible or invalid save leaves play intact.
A script load advances to the following statement on failure. A failed
interface load keeps the current wait active. A successful load clears
the rollback history. Both renderers use the same format.

To build a load menu of your own, `has_save("slot")` returns `true` when a usable checkpoint
exists in the slot:

```fbl
label load_menu:
    menu:
        "Auto":
            if has_save("auto"):
                load "auto"
            else:
                narrator "The auto slot is empty."
                jump load_menu
```

Saves are per-project. The GPU backend ships a save/load overlay (Esc): the main screen lists
Save, Load, Rollback, and Resume. Slot grids are on demand: the Save screen shows only the slots
the player has filled plus a single new-slot cell (marked "+"), and the Load screen shows the
existing slots only — no fixed slot count, so the player can make as many saves as they like.
Each cell shows the slot's thumbnail screenshot, its name, and its `saved_at` date. A screen that
overflows one page gains `Prev` / `Next` page buttons and a page counter (e.g. `3/7`). Arrow keys
and the mouse both move the selection; Enter or a click activates the cell.

The bare `overlay` statement opens this overlay mid-story and waits until the player closes it or
requests a load or rollback — the natural spot for a load menu entry:

```fbl
label start:
    menu:
        "Load Game":
            overlay
            jump start
```

The check the statement compiles to handles the rest: closing the overlay resumes the story here,
while picking a slot loads it and jumps to its checkpoint, and picking a rollback entry rewinds
(§4.15). The terminal backend renders the overlay as a text slot list — pick a slot to load from,
or back out without loading.

### 4.12a `main_menu`

`main_menu on` / `main_menu off` switch the renderer between two modes. In-game mode (the
default) is what the story runs in: Esc opens the save/load overlay (§4.12). Main-menu mode is
for menu screens: Esc asks before quitting instead — it opens a small dialog (`Quit the game?`
with `Yes` / `No`); `Yes` ends the run, `No` or Esc closes the dialog.

```fbl
label start:
    main_menu on
    scene title
    menu:
        "New Game":
            jump opening

label opening:
    main_menu off
    scene street at night with fade
```

The switch takes effect immediately and is part of the saved presentation.
Loading a checkpoint restores the saved mode.

### 4.12b `gallery`

The bare `gallery` statement opens the CG gallery and waits until the player is done with it.
Its entries are the game's top-level `image cg_...` definitions (§4.3a): each shows up as a
tile titled after its name (the `cg_` prefix dropped, underscores turned into spaces), locked
until the story unlocks it with `unlock("cg_...")` (§5) — locked tiles are inert placeholders
showing the title, with no artwork. Clicking an unlocked tile views the CG full-screen; a
click on the picture steps back to the tiles, Esc on the picture or on the tiles closes the
gallery and resumes the story. Tiles paginate when they overflow the screen.

```fbl
image cg_street = "assets/scenes/street.png"

label start:
    main_menu on
    scene title
    menu:
        "Gallery":
            jump cg_gallery

label cg_gallery:
    gallery
    jump start

label opening:
    main_menu off
    scene street at night with fade
    $ unlock("cg_street")
```

The terminal backend
renders the gallery as a text list — one line per CG, locked entries marked; there is no
picture to view in a terminal.

### 4.13 `while`

`while condition:` runs an indented body until the condition becomes false. `break` leaves the
innermost loop immediately; `continue` skips to the next iteration.

```fbl
label start:
    let trust = 0
    while trust < 3:
        narrator "Tick."
        let trust = trust + 1
    narrator "Done."
```

A `while` whose condition never changes runs forever — as in Ren'Py, the script must change
the condition or `break` out. `break` and `continue` outside a `while` are compile-time
errors. `jump` and `call` inside a loop body work as usual: `jump` ends the loop and moves
to the target label (§4.7).

### 4.14 Localization

A **translation table** maps original text to translated text. Tables are defined at the top
level with `table NAME:` and an indented body of `"original" = "translation"` lines; the name
is the language code (`ru`, `zh`, ...). Duplicate keys are a compile-time error.

```fbl
table ru:
    "Wake up." = "Проснись."
    "The end." = "Конец."

label start:
    language "ru"
    narrator "Wake up."
```

`language "NAME"` is a positional statement: from that point on, every `narrator`, character
line, and `menu` prompt is looked up in the active table; text without an entry passes through
unchanged. Speaker names are not translated in v0.1. `language` may appear anywhere inside a
label body and may be repeated to switch languages mid-story; `table` blocks, like `image` and
`transform` definitions, are only valid at the top level.

### 4.15 Rollback

**Rollback** rewinds the story to any utterance the player has already seen: variables, display
state, and text all return to that point, and the story continues from there. In the GPU backend
the Esc overlay gains a Rollback entry listing the story's utterances; picking one rewinds to it.
The terminal backend has no rollback; its overlay (§4.12) is a text list of save slots.

The runtime journals narration, dialogue, pauses and story menus. For
renderers with rollback it saves a snapshot at each of these waits. Older
snapshots spill to a temporary file after the in-memory snapshot budget
is reached. A storage failure can disable rollback for the session.

The rollback list keeps a recent window of up to 4096 waits and 4 MiB of
UTF-8 text including speakers. On overflow it drops the oldest half until
both limits fit, always retaining the latest wait. Loading resets the window.

Choosing an entry restores its state and presentation, discards the future
branch and waits for input again. A restored menu accepts a new choice.
The current music keeps playing. Ambient sound returns to the selected entry's
track or silence before the scene is redrawn. Achievements remain unlocked.

### 4.16 `screen`

A **screen** is a named, parameterized overlay of displayables. It can be shown above the
stage (`show screen`), removed (`hide screen`), or called as an interaction that presents
its buttons and returns a value (`call screen`).

#### Definition

A screen is declared at the top level of a file:

```fbl
screen badge():
    add "badge.png" xpos 40 ypos 40

screen routes(enabled, destination):
    if enabled:
        textbutton "Secret" xpos 80 ypos 250 action Return(destination)
    textbutton "Exit" xpos 80 ypos 310 action Return("exit")
```

Parameters follow the rules for label parameters (§4.1a): each parameter has a literal
default or is required; its type is inferred from the default or from the first argument a
call passes.

The body is a tree of screen elements:

- `add "path" [xpos N] [ypos N]` — an image.
- `text "content" [xpos N] [ypos N]` — a text label.
- `textbutton "label" [xpos N] [ypos N] action <action>` — a clickable label.
- `vbox:`, `hbox:`, `frame:` — containers; their elements are indented beneath them.
- `if <expr>:`, `elif <expr>:`, `else:` — conditionally shown elements.

`xpos`/`ypos` take pixel coordinates (default `0`) or a parameter name evaluated at call
time. Inside a screen body these element words are statement keywords; they keep their
lexical meaning elsewhere (§2.5). Conditions
and actions are evaluated each time the screen is shown or called, with the call arguments
bound to the parameters.

Actions:

- `Return()` / `Return(<expr>)` — end the call and store the value in `_return`; a bare
  `Return()` stores `null`.
- `Jump(<expr>)` / `Call(<expr>)` — transfer control to the label the expression evaluates
  to; the story does not continue after the call.

#### Statements

```fbl
show screen routes(true, "garden")
hide screen routes
call screen routes(true, "garden")
```

`show screen` places the screen above the stage, over the scene and characters but under
the dialogue window. Showing a screen that is already shown replaces it. `hide screen`
removes a shown screen by name. Several screens can be shown at once. A shown screen is
non-interactive in v0.1: its buttons render as labels, and their actions do not run.

`call screen` presents the screen's visible buttons and waits for a choice. It behaves like
a `menu` (§4.5): only buttons whose conditions hold are shown, numbered in order, and the
choice index is relative to the visible list. The available list is part of the menu's
durable state — stored in the save and rebuilt on load, so a loaded or rolled-back story
redisplays the same buttons without re-evaluating conditions. A button whose action is
`Return` stores its value in `_return` and the story continues after the call; `Jump` and
`Call` transfer control. A screen with no visible buttons is skipped silently, like an
empty menu (§4.5). Unlike a labeled menu, `call screen` does not repeat: after a control
transfer the story continues at the target label. Screen transitions (`with`) are not in
v0.1; a screen statement that carries one is rejected by the importer with a warning.

#### `_return`

`_return` is a built-in variable set by `call screen`: it holds the argument of the chosen
button's `Return` action, or `null` for a bare `Return()`. Before the first call it is
`null`. It is dynamic — one game may hold numbers, another strings (§5 allows a variable to
change type). Story code reads it in equality comparisons: `if _return == "exit":`.
Comparisons with a value of another type are `false`, not errors; ordering and arithmetic
on `_return` are errors.

## 5. Expressions

v0.1 expressions support:

- **Arithmetic:** `+`, `-`, `*`, `/`, `%` (on `int`/`float`; `+` also concatenates `string`).
- **Comparison:** `==`, `!=`, `<`, `<=`, `>`, `>=`.
- **Logical:** `and`, `or`, `not` (aliases: `&&`, `||`, `!`).
- **Variables and literals** (§2.4).
- **Parentheses** for grouping.
- **Function calls** to the engine API: `name(arg, ...)`, e.g. `unlock("x")`, `has_save("s1")`.
  The set of built-in functions is an extension point; v0.1 fixes the call syntax. The shipped
  built-ins are `unlock(name)` (records an achievement in `achievements.json` under the game
  directory — the building block of CG galleries, §4.12b), `is_unlocked(name)`, and
  `has_save(slot)` (§4.12).

Operator precedence (highest → lowest): `not`/`!`, then `*` `/` `%`, then `+` `-`, then
comparisons, then `and`/`&&`, then `or`/`||`. Parentheses override.

**Types:** `int`, `float`, `bool`, `string`, `null`. An `int`/`float` mix promotes to `float`.
`string + string` concatenates; `+` on mismatched types is a compile-time error.

The type `null` has exactly one value, `null`. It compares equal only to itself.
Equality and inequality with any other type are valid. Ordering and arithmetic
with `null` are errors. A variable initialized with `null` keeps that type.

**Truthiness**: in boolean positions — `if`/`elif` conditions, `while`
conditions, and the operands of `and`, `or`, and `not` — any value is accepted. `false`, `0`,
`0.0`, and `""` are falsy; everything else, including `null`, is truthy. A `string` is tested for non-emptiness
and a number for non-zero, so `if text:` tests that `text` is not empty and `not text` its
negation. An expression whose type cannot be inferred passes through unchanged and the Rust
compiler judges it.

## 6. Transitions

The `with <transition>` clause plays a transition when the scene changes or a character
appears or leaves. Standard transition names in v0.1: `fade`, `dissolve`, `wipe`, `slide`,
`none`. A transition may carry a parenthesized argument list — `Dissolve(0.1)` — which is
kept as one opaque string and passed to the renderer unchanged; an unknown name (including
game-specific ones from imported Ren'Py scripts) switches instantly. Rendering is a
`fabellum-runtime` concern; the spec fixes the names and the clause.

## 7. Compilation model (overview)

The compiler lowers the script to a graph and generates native Rust.
`Story` contains typed fields, the current block and offset, and an explicit
stack of call frames. Synchronous transition functions execute expressions
and control flow. They return an `Action` to a shared driver that presents
the scene, handles input and storage, and supplies the next `Event`.
The driver also validates events against the pending action.

Presentation sequences use bounded tables of actions. Branches, calls and
loops are compiled Rust control flow. The runtime yields after 1,024
internal transitions to allow cancellation. The terminal and graphics
entry points use the same generated story and different renderers.

## 8. Ren'Py compatibility (design note)

Fabellum aims to make porting from Ren'Py easy. The syntax borrows Ren'Py's most recognizable
constructions so that `.rpy` → `.fbl` is mostly mechanical:

| Ren'Py (`.rpy`)       | Fabellum (`.fbl`)          | Notes                                   |
| --------------------- | -------------------------- | --------------------------------------- |
| `label start:`        | `label start:`             | identical                               |
| `scene bg at dusk`    | `scene bg at dusk`         | identical                               |
| `show mei happy`      | `show mei happy`           | identical                               |
| `mei "text"`          | `mei "text"`               | identical                               |
| `"text"` (narration)  | `narrator "text"`          | Fabellum makes narration explicit       |
| `menu:` + choices     | `menu:` + choices          | identical structure                     |
| `play music "song"`   | `music "song"`             | looping background music                |
| `play ambient "rain" fadein 2` | `ambient "rain" fadein 2` | both looping channels support fades |
| `play music theme`      | `music theme`              | a non-literal name is computed (§4.11); a name nothing introduces is declared as a phantom `let theme = ""` |
| `stop music`          | `music stop`               | stops the music                         |
| `play sound "click"`  | `sound "click"`            | one-shot sound effect                   |
| `stop sound fadeout 1` | `sound stop fadeout 1` | stop all effects, optionally fading out |
| `voice "hello"`       | `voice "hello"`            | one-shot voice line                     |
| `$ trust += 1`        | `trust += 1` / `$ trust += 1` | `$` kept as sugar                    |
| `default x = 0`       | `let x = 0`                | top-level initialization (§4.9)       |
| `define MAX = 3`      | `let MAX = 3`              | `Character(...)` definitions are skipped — character names are implicit |
| `image bg x = "..."`  | `image x = "..."`          | `bg`/`cg` stripped; definitions hoisted to the top (§4.3a) |
| `image splash-glitch2 = "..."` | `image splash_glitch2 = "..."` | hyphens are not identifier characters (§2.3); declarations and every reference map `-` to `_`, so lookup keys keep matching |
| `transform x:` block  | `transform x:`             | static properties only (xalign, yalign, xpos, xanchor, ypos, yanchor, zoom, rotate, alpha); a line packing several properties is expanded to one per line; hoisted (§4.3b) |
| `style x:` block      | — (skipped)                | Ren'Py style classes don't map to Fabellum's positional `style` (§4.3c) |
| `show mei at x`       | `show mei at x`            | user-defined transforms map; built-in placements hoist a static block; parameterized calls (`Move(1, 2)`) pass through as opaque strings (§4.3b, §6) |
| `jump label`          | `jump label`               | identical                               |
| `call label` / `return` | `call label` / `return`  | identical                               |
| `if cond:`            | `if cond:`                 | identical                               |
| `while cond:`         | `while cond:`              | identical (§4.13)                       |
| `break` / `continue`  | `break` / `continue`       | identical                               |
| `pass`                | `pass`                     | identical; a no-op so blocks are never empty (§4.10) |
| `pause` / `pause 2.5` | `pause` / `pause 2.5`      | identical; `hard` dropped with a warning |
| `translate <lang> strings:` | `table <lang>:`      | `old`/`new` pairs become table entries; tables hoisted to the top (§4.14) |
| `language <name>`     | `language "<name>"`        | activates a table; dynamic expressions skipped with a warning (§4.14) |

A fractional comparison such as `if ratio > 0.5:` does not declare `ratio`
as a float. If no declaration or assignment introduces the name, the importer
warns and supplies `let ratio = 0` (int). The comparison promotes the value
to float for that expression only. If a later `$ ratio = 0.75` introduces
the name, it maps to `let ratio = 0.75` (float) at that point. Earlier
reads see the initial float value `0.0` until the assignment runs.

Choice conditions recognize `True`, `False` and grouped expressions.
If a condition cannot be translated, the importer warns at the source line
and keeps the choice hidden with `if false`. Review these warnings before
publishing the story.

For audio paths, the importer accepts string literals, variables, parentheses
and concatenation with `+`. Music and ambient already loop, so an explicit
`loop` needs no extra command. A lookup or conditional path that cannot be
translated skips the entire playback command with a warning. A quoted key
inside a lookup is never used as the file name.

The importer joins adjacent `extend` lines to the preceding speech or narration
at the same indentation. This produces a single line with one advance. A detached
`extend` is skipped with a warning. In dialogue, menu strings and translations,
`[[` and `{{` produce literal brackets, and `\N{SPACE}` produces a space.
Unsupported Unicode names, text tags and interpolation are preserved literally
with warnings.

During project import, scripts under `tl/` contribute only top-level translation
blocks with `old`/`new` pairs. Other statements produce warnings and cannot
introduce labels, variables or executable code. Tables merge in file path order.
A repeated key keeps its first position and takes the last translation.

Known gaps (not in v0.1, by design):

- Ren'Py's arbitrary **`python` blocks** have no `.fbl` equivalent — `.fbl` is minimal and typed,
  not a Python superset. Complex logic belongs in the engine API or (later) host integration.
- Ren'Py is **dynamically typed**; `.fbl` is typed (inferred). Importing may require annotations
  or accepting inference.
- Ren'Py **label-translation blocks** (`translate <lang> <label>:` with statement bodies) are
  skipped with a warning: a Fabellum `table` needs the original strings, which such a block drops.
- `init` blocks are not in v0.1. Ren'Py **style classes** (screen-element configuration with
  inheritance) are not mapped either — Fabellum has a positional textbox `style` statement
  instead (§4.3c). `transform` definitions are in v0.1 as static placements (§4.3b);
  animated properties (tweens) are not.

The `.rpy` importer (`fabellum import`) applies the mapping above; everything it cannot represent
is reported as a warning (skipped) or an error (with a line number).

## 9. Out of scope for v0.1

Deferred to later versions: animated transform properties (tweens), `init` blocks, and
arbitrary code blocks. Fully custom windows (Ren'Py-style screens) are in v0.1 (§4.16);
screen transitions and interactive shown screens are deferred.
The CG gallery is in v0.1 (§4.12b); scripts can still assemble custom unlockables from
`unlock` / `is_unlocked` (§5).
Textbox styling is in v0.1 (§4.3c). The core in §4–§6 is what v0.1 guarantees.

## 10. Example

A complete minimal story (also shipped as `examples/hello.fbl`):

```fbl
label start:
    scene room with fade
    narrator "You wake up in a quiet room."
    show mei neutral
    mei "You're awake."
    menu:
        "Ask her name.":
            jump ask
        "Stay silent.":
            jump silent

label ask:
    narrator "She smiles but says nothing."
    jump end

label silent:
    narrator "The silence grows heavy."
    jump end

label end:
    narrator "To be continued..."
```