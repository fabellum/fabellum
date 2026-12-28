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
consistent; **4 spaces** per level is the convention (tabs are accepted but discouraged).

```fbl
label start:
    scene study
    narrator "A quiet room."
```

### 2.3 Identifiers

Identifiers start with a letter or `_`, followed by letters, digits, or `_`. Label names,
character names, and variable names follow this rule.

### 2.4 Literals

- **Strings:** `"double"` or `'single'` quotes. Escape with `\` (`\n`, `\"`, `\\`).
- **Integers:** `0`, `42`, `-7`, `1_000` (underscores allowed as digit separators).
- **Floats:** `3.14`, `-0.5`, `1.0e3`.
- **Booleans:** `true`, `false`.
- **Null:** `null` (absence of a value).

### 2.5 Keywords

Reserved words: `label`, `scene`, `show`, `hide`, `image`, `transform`, `style`, `table`,
`language`, `narrator`, `music`, `sound`, `voice`, `menu`, `if`, `elif`, `else`, `jump`,
`call`, `return`, `pause`, `while`, `break`, `continue`, `pass`, `let`, `with`, `at`, `and`, `or`, `not`,
`true`, `false`, `null`, `save`, `load`, `preload`, `overlay`, `main_menu`, `gallery`.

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

Labels are registered project-wide regardless of nesting, and the statement flow is flat
(§3): falling through a label enters its body, and `jump` re-enters it at its head. A
nested label therefore compiles to two things:

- an **inline loop** at its position in the parent body. Falling through enters the
  loop; a `jump` to the nested label from inside it becomes `continue`, re-entering at
  the loop head; falling out of the body `break`s to the parent's continuation;
- a **hoisted top-level function** (plus its dispatch arm) that serves `call` and
  `jump` to the label from anywhere else in the project. Its body sees the same flat
  variable state as if it were written at the top level.

Because a nested label is a function boundary, `break` and `continue` cannot cross it:
analyze rejects a bare `break`/`continue` inside a nested label that is not enclosed by
a `while` or menu of its own (§4.13, §4.5).

Two divergences from Ren'Py's flat flow are accepted:

- a `save`/`load` checkpoint taken inside a nested loop and later restored jumps to the
  hoisted function, so exiting the label ends the story instead of continuing the parent;
- a `jump` to a nested label from outside its parent label, followed by falling out of
  the label, also ends the story (the parent's continuation is not on the stack).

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

Parameters become arguments of the label's generated function, and a `call` passes its
arguments positionally. A `jump` to a parameterized label carries no argument list: the
dispatch passes the defaults, and a default-less parameter a zero placeholder of its
inferred type (`""`, `0`, `false`) — the jumping caller is not on the stack to provide
values. The inline loop of a nested parameterized label resets its parameters at the loop
head, so a `jump` re-entry starts fresh (Ren'Py parity).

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
show <character> <expression> [at <transform>] [with <transition>]
hide <character> [with <transition>]
```

`show mei happy` displays character `mei` with expression `happy`; `hide mei` removes them.
`at center` places the sprite with the transform `center` (§4.3b); `with fade` plays a
transition while the sprite appears or leaves (§6). Sprites and expressions are
resolved by the runtime; the spec fixes the syntax.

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
transition keywords `at` and `with`, the expression operators, and the literals `true`,
`false`, and `null` are never names.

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

The caption is interface text, not story text: it is translated with the prompts but never
entered in the journal, and a rewind replay redraws it from the script rather than from a
recorded entry. A string followed by `:` opens a choice; a bare string is the caption.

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

Falling off the end of a `call`ed block acts as an implicit `return` (§4.10). In the generated
Rust, a `call`ed label becomes a function and `return` is an ordinary Rust `return`.

### 4.9 Variables: declaration and assignment

`let` declares a variable; its type is inferred from the initializer (an annotation is allowed).

```fbl
let trust = 0              # inferred: int
let name: string = "mei"   # annotated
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

What happens when control reaches the end of a block (a `label`, or a `menu` choice) without a
`jump`, `call`, or `return`:

- If the block was entered by a `call` (there is a recorded return point), this acts as an
  implicit **`return`** — the story resumes after the `call`.
- Otherwise (a top-level block reached by `jump` or the entry point), the current playthrough
  **ends**.

A `return` with no active `call` also ends the playthrough. This keeps flow explicit: use `jump`
to move between sections and `call`/`return` for reusable detours.

The `pass` statement does nothing. It exists so a block — typically a `menu` choice — can have a
body even when no action should follow; imported Ren'Py scripts use it for choices that end
immediately.

### 4.11 `music` / `sound` / `voice`

`music "track"` starts looping background music at `track`, a path relative to the game
directory (e.g. `assets/audio/theme.ogg`). Playing a new track replaces the current one;
repeating the track that is already playing does nothing. `music stop` stops the music.

`sound "path"` plays a one-shot sound effect at `path`.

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

`save "slot"` checkpoints the story at the current **label**: every `let` variable declared in
the project is captured together with the label's name and the current **display state** — the
playing music track, the backdrop (scene and variant), and the sprites on stage (with their
expressions). `load "slot"` restores a checkpoint: the variables are written back, the display
state is restored (music resumes, the backdrop and sprites are rebuilt), and execution resumes
at the **top of the saved label** (the rest of the current label is skipped).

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

Checkpoints live in `saves/<slot>.json` under the game directory; slot names are mapped to
safe filenames. Each checkpoint records a `saved_at` timestamp (Unix seconds, UTC) alongside the
variables and the display state. The GPU backend additionally captures the frame at save time and
stores it as a PNG thumbnail in `saves/<slot>.png`. A missing or corrupt slot warns on stderr and
lets the story continue — loading never crashes a playthrough.

Older saves still load: checkpoints written before display state existed restore an empty picture
(the next `scene` / `show` / `music` statement repaints), and checkpoints written before
timestamps and thumbnails existed simply carry neither.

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

The switch is a plain statement: it never suspends the story, so a rollback replay applies it
like any other state. Loading a checkpoint re-runs its label from the top, so a story that
starts mid-game should re-assert `main_menu off` in the label it can be loaded into. Renderers
without an overlay (terminal) ignore the switch.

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

Like the overlay (§4.12), the wait is skipped during a rewind replay. The terminal backend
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

The engine compiles stories to native code, so there is no instruction pointer to rewind. Instead
the runtime keeps a **journal**: every input statement the player saw — narration, character lines,
pauses, and menus — is recorded in order. Rolling back to an utterance truncates the journal at
that entry and replays the story silently from the start: story variables are reset to their
top-level values, and every statement up to the target re-runs with its renderer calls suppressed.
At the target the display is re-synced — the scene and sprites come back as they were — and play
resumes live.

A `menu` the replay passes through answers itself with the choice the player made the first time,
so the replay lands exactly on the target; the target menu asks again, and the new choice replaces
the old one in the journal. Persistent state survives rollback: achievements already unlocked stay
unlocked. Music is not rolled back in v0.1 — the soundtrack keeps playing across a rewind.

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

**Truthiness** (Ren'Py parity): in boolean positions — `if`/`elif` conditions, `while`
conditions, and the operands of `and`, `or`, and `not` — any value is accepted. `false`, `0`,
`0.0`, and `""` are falsy; everything else is truthy. A `string` is tested for non-emptiness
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

`.fbl` is **transpiled to Rust**. In broad strokes:

- Each `label` becomes a Rust function (or a `match` arm keyed on story position).
- `scene` / `show` / `hide` / dialogue / `narrator` / `pause` become calls into
  `fabellum-runtime`.
- Top-level `image` definitions (§4.3a) become `game.define_image(name, path)` calls at
  startup, before the first label runs.
- `menu` becomes code that presents the choices and branches (e.g. a `match` on the chosen index).
- `if` / `elif` / `else` become Rust `if` / `else`.
- Variables become typed Rust state (inferred types map to Rust types).
- `jump` becomes control flow to the target label.
- `call` / `return` become ordinary Rust function calls and `return` (a `call`ed label is a
  function; the Rust call stack is the return-point stack).

Illustrative — `.fbl`:

```fbl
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
```

generates Rust equivalent to (illustrative only — the spec guarantees semantics, not output shape):

```rust
use fabellum_runtime::prelude::*;

fn start(game: &mut Game) {
    game.scene("study").at("dusk").with("fade");
    game.narrator("The rain hadn't stopped for three days.");
    game.show("mei", "happy");
    game.say("mei", "You're late.");
    match game.menu(&["Open the letter.", "Ask about the noise."]) {
        0 => { game.trust += 1; game.jump("letter"); }
        _ => { game.jump("noise"); }
    }
}
```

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
| `stop music`          | `music stop`               | stops the music                         |
| `play sound "click"`  | `sound "click"`            | one-shot sound effect                   |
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

Deferred to later versions: animated transform properties (tweens), fully custom windows
(Ren'Py-style screens), `init` blocks, and arbitrary code blocks.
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