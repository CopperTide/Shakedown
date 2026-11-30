# Shakedown — instructions for agents working in this repo

Shakedown records multi-agent runs against a world made of integrations, saves the world at every
step, and reruns from any step. The protocol between shaked and an integration or benchmark is
`docs/protocol.md`; the concepts (restore modes, teams, forking) are in `docs/concepts.md`.
Setup, the checks to run before a pull request, and how to write an integration or a benchmark are
in `CONTRIBUTING.md`. The rules below are the same as its "Code rules".

## Layout and boundaries
- `core/` is shaked and the primitives. It contains no code for a particular system.
- `integrations/<name>/` and `benchmarks/<name>/` are isolated packages, like drivers. They use only
  the kits (`kits/rust`, `kits/python`) and never a `core/` crate; `core/` never depends on them.
  `core/crates/parts/tests/isolation.rs` checks this.

## Code quality
- Keep modules focused on one responsibility. Put implementation in leaf modules and keep public
  import paths stable with re-exports when splitting a module.
- Keep functions focused and short. `clippy.toml` sets the `too_many_lines` threshold to 30. It is
  advisory, not a reason to split coherent code: extract helpers around meaningful
  responsibilities. Never add `#[allow(clippy::too_many_lines)]` or raise the threshold to make
  a change pass.
- DRY: share repeated logic in one place, without speculative abstractions.
- Prefer borrowing to deep clones, named structs to ambiguous tuples, and pattern matching to
  check-then-unwrap. Use `expect` with the invariant spelled out when a panic is required.
- Python packages follow the same rules: short functions, one responsibility per module, no
  copy-pasted logic.
- Run `cargo fmt`, the relevant tests, and `cargo clippy --all-targets` for every changed crate
  (the full list of checks is in `CONTRIBUTING.md`, "Make a change").
- Docs and READMEs say only what was verified, and on what; keep it separate from what is designed
  or assumed.

## Tests
- Tests never call a real model. Tests that need Docker services or hardware not always present
  are `#[ignore]`d with the prefix `live_` (Rust) or marked `live` (Python).
- Tests drop every database, container and folder they create, even when an assertion fails.
  `core/scripts/leakcheck.sh` checks this for the core's tests.
- Never start shaked while tests run: its startup cleanup drops databases the tests make.
- Both Cargo workspaces share `core/target` (set in `.cargo/config.toml`), where shaked finds the
  package programs; never add another target directory.

## Web UI
- **Follow `ui/DESIGN.md`**: its tokens (five text sizes, the 4px spacing scale, 4px and 8px corners),
  one primary button per screen, tabs for views, cards only for things you open, Lucide icons for
  status. ESLint rejects one-off sizes.
- **Minimum text.** Every screen shows only what is strictly needed: titles, short labels, core
  numbers and buttons. No instructional copy, no sentences where a number or a word will do.
  Explanation goes on the title or label itself through `Hint` (`ui/src/components/ui/hint.tsx`,
  hover on desktop, tap on a phone), with no ⓘ unless there is nothing to hover; long detail goes
  in a collapsed `<details>`. A screen should be obvious without reading.
- **One status vocabulary** (`ui/src/lib/status.ts`): ○ Queued, ● Running, ✓ Done, ■ Stopped,
  ✗ Failed, for runs, forks and experiments alike, with a reason of at most four words and the full
  error on hover. A run is worded and scored by its result run (`docs/concepts.md`, "Result runs").
- The look (no Inter, no pure white or black, warm greys, copper the only accent, serif titles),
  the tokens and the components are in `ui/docs/ui.md`. No UI code for one particular world.
