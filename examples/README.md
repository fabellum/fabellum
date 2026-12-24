# Examples

Example Fabellum Script (`.fbl`) stories, matching the [spec](../spec/fbl-0.1.md):

- **`hello.fbl`** — the smallest complete story: one scene, one character, one choice.
- **`branching.fbl`** — variables, conditionals, and a choice: how a story branches.

- **`demo-vn/`** — a complete mini visual novel showcasing the full feature set:
  main menu, CG gallery backed by unlocks, save/load (auto-checkpoint plus the
  Esc overlay in graphics mode), scene transitions, character expressions,
  music and sound effects, and two endings. Run it with
  `fabellum run examples/demo-vn --graphics`.