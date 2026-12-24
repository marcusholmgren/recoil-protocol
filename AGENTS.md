# AGENTS.md — Recoil Protocol

## 1. Project Overview
**Recoil Protocol** is a 2D top-down, turn-based tactical arcade board game for 2 local players (Pass-and-Play) built in Rust with **Bevy** and compiled to **WebAssembly (WASM)** via `trunk`.

Players command a squad of 3 mechs on a 9×9 hexagonal grid with destructible walls, explosive fuel cells, and pits. Both players plan their moves secretly, and all orders resolve simultaneously in a deterministic simulation with knockback, recoil, laser reflections, and chain reactions.

## 2. Tech Stack & Hard Constraints
- **Language:** Rust (2021/2024 edition).
- **Engine:** Bevy `0.20`.
- **WASM Build Tool:** `trunk` (`trunk serve` for dev, `trunk build --release` for production).
- **NO External Physics Engine:** Do NOT add `avian2d`, `rapier2d`, or similar crates. All movement, collisions, knockback, and raycasting are deterministic and grid-based.
- **NO External Assets (MVP):** Do NOT load PNGs, SVGs, or audio files. Render everything procedurally using Bevy's `Mesh2d`, `ColorMaterial`, `Gizmos`, and `bevy_ui`.
- **WASM Compatibility:** Never use `std::thread`, blocking I/O, or native-only crates in shared code. Always verify `cargo check --target wasm32-unknown-unknown` passes.

## 3. Architecture & Directory Structure
Maintain a **strict separation** between pure simulation logic (`src/sim/`) and Bevy rendering/UI (`src/render/`, `src/ui/`).

```text
recoil-protocol/
├── Cargo.toml
├── Trunk.toml
├── index.html
├── AGENTS.md
├── scripts/
│   └── build-release.sh     # Release build without local paths in the WASM
├── docs/
│   ├── game-design.md
│   └── adr/
│       └── 001-core-architecture.md
└── src/
    ├── main.rs              # Bevy App setup, plugin registration, window/canvas config
    ├── state.rs             # Top-level GameState enum & turn resources
    ├── planning.rs          # Taps, clicks and hotkeys → queued orders, by Move/Aim mode
    ├── sim/                 # PURE RUST / HEADLESS SIMULATION (Zero rendering deps)
    │   ├── mod.rs
    │   ├── ai.rs            # Computer opponent: picks orders by simulating candidates
    │   ├── hex.rs           # Axial hex coordinates (q, r), distance, neighbors, line-of-sight
    │   ├── board.rs         # HexGrid, TileType (Floor, Wall, CrackedWall, Pit, FuelCell)
    │   ├── mech.rs          # MechType (RailStrider, Breacher, Prism), stats, HP, facing
    │   ├── orders.rs        # PlayerOrder, MoveOrder, ActionOrder, validation
    │   └── resolver.rs      # Deterministic turn resolution & TimelineEvent log
    ├── render/              # BEVY 2D PRESENTATION (Reads sim state, animates events)
    │   ├── mod.rs
    │   ├── board_view.rs    # Hex mesh generation, tile colors, hover highlights
    │   ├── mech_view.rs     # Procedural mech shapes, facing indicators, HP bars
    │   ├── pointer.rs       # Mouse and touch → hovered hex and board taps
    │   ├── preview.rs       # Gizmos for movement paths, laser sightlines, recoil arrows
    │   └── animator.rs      # Plays back TimelineEvents smoothly during Resolving state
    └── ui/                  # MINIMAL BEVY_UI HUD & SCREENS
        ├── mod.rs
        ├── menu.rs          # MainMenu & GameOver overlays
        ├── handoff.rs       # Pass-and-Play privacy screen ("Player 2 Ready")
        └── hud.rs           # Active player, turn counter, selected mech, Confirm button

```

## 4. Coding & Testing Standards

1. **Headless Testability First:** Everything in `src/sim/` MUST compile and pass unit tests via `cargo test` without initializing Bevy's window or render plugins.
2. **Event-Driven Animation:** `sim::resolver::resolve_turn()` must take the current board state + both players' orders, mutate the simulation state deterministically, and return a `Vec<SimEvent>` (e.g., `Moved`, `LaserFired`, `KnockedBack`, `WallCracked`, `Explosion`, `MechDestroyed`). The `render::animator` module consumes these events to animate the `Resolving` phase.
3. **Strict State Machine (`GameState`):**
* `MainMenu` → `PlanningP1` → `HandoffToP2` → `PlanningP2` → `Resolving` → (loop to `PlanningP1` or `GameOver`).
* Against the computer (`GameMode::VsAi`), `HandoffToP2` and the AI's planning phase are skipped; its orders are generated on entering `Resolving`.
* Input handlers must strictly run only in their matching state using `.run_if(in_state(...))`.


4. **Touch First:** Everything must be playable with single taps. Right-click, Shift, hover and hotkeys are only shortcuts, and buttons are at least 44×44 logical px. `Hovered` only follows the mouse, so never rely on it alone.
5. **No Panics in Gameplay:** Avoid `.unwrap()` on hex lookups or entity queries. Use `Option`/`Result` and handle out-of-bounds hexes gracefully.
6. **Small, Focused Commits:** Complete one milestone at a time. Do not jump ahead to polish before the current milestone's Definition of Done is verified.

## 5. Core Game Rules (Deterministic Resolution Order)

When `resolve_turn()` executes, process sub-phases in this exact order:

1. **Movement Phase:**
* All mechs attempt to move to their planned adjacent/target hexes simultaneously.
* **Collision rule:** If two mechs target the same hex, or try to swap hexes, both stay in place and take `1` bump damage.


2. **Action & Weapon Phase:**
* **Rail-Strider:** Fires a straight hex-line beam. Hits first solid obstacle/mech (`2` dmg), pushes target `1` hex away, and pushes **self `1` hex backward** (recoil).
* **Breacher:** Short-range (1–2 hexes). Destroys `Wall`/`CrackedWall` immediately. Pushes target mech `2` hexes away (`2` dmg).
* **Prism:** Fires a laser beam that reflects once off a `Wall` (angle of reflection on hex grid) or pierces through mechs (`1` dmg each, no knockback).


3. **Knockback & Collision Resolution:**
* If a mech is pushed into a `Wall` or `CrackedWall`: stops before the wall, takes `+1` collision damage, and the wall degrades (`Wall` → `CrackedWall` → `Floor`).
* If a mech is pushed into another mech: both take `+1` collision damage and stop.
* If a mech is pushed into a `Pit`: instant destruction (`MechDestroyed`).


4. **Chain Reactions (Fuel Cells):**
* Any `FuelCell` hit by a weapon or collision explodes: deals `2` damage and pushes all adjacent mechs `1` hex outward. Repeat until no new fuel cells trigger.


5. **Win Check:**
* If one player has 0 surviving mechs → other player wins. If both have 0 → Draw.



## 6. Step-by-Step Milestones

### Milestone 1: Project Skeleton & WASM Boot

* Initialize `Cargo.toml`, `Trunk.toml`, `index.html`, and minimal `src/main.rs`.
* Render a dark-themed 2D camera and a single test hexagon in the browser.
* **Definition of Done:** `cargo check --target wasm32-unknown-unknown` and `trunk build` succeed with zero errors.

### Milestone 2: Pure Simulation Core (`src/sim/`)

* Implement axial hex math (`hex.rs`), board setup (`board.rs`), mech definitions (`mech.rs`), orders (`orders.rs`), and deterministic resolution (`resolver.rs`).
* Write comprehensive unit tests covering:
* Simultaneous move collisions.
* Rail-Strider recoil into a wall behind it.
* Knockback into a pit (instant kill).
* Fuel cell chain reaction.


* **Definition of Done:** `cargo test` passes with at least 10 meaningful behavioral tests in `src/sim/`.

### Milestone 3: Board & Mech Rendering (`src/render/`)

* Render the 9×9 hex grid with distinct colors/shapes for `Floor`, `Wall`, `CrackedWall`, `Pit`, and `FuelCell`.
* Render the 3 distinct mech silhouettes per player (Team Cyan vs. Team Amber) with facing indicators and simple HP pips.
* Implement mouse picking (screen coordinates → world coordinates → axial `(q, r)` hex).
* **Definition of Done:** Clicking any hex logs the correct `(q, r)` coordinate and highlights the hovered hex accurately in WASM.

### Milestone 4: Planning Phase & Tactical Previews

* Implement `GameState` transitions (`MainMenu`, `PlanningP1`, `HandoffToP2`, `PlanningP2`, `Resolving`, `GameOver`).
* Allow the active player to select a mech, click a valid hex to queue movement, and click a target hex to queue an attack.
* Draw live `Gizmos` previews: movement line, laser/weapon trajectory, and recoil arrow.
* Implement the `HandoffToP2` privacy screen so Player 1's queued orders are hidden.
* **Definition of Done:** Full planning loop works for both players with clear visual previews and working "Confirm Orders" button.

### Milestone 5: Animated Resolution Phase

* Connect `sim::resolver::resolve_turn()` to `render::animator.rs`.
* Play back `SimEvent`s sequentially/smoothly over ~2–3 seconds (lerped movement, laser flashes, knockback slides, explosion rings).
* Transition automatically to `PlanningP1` (next turn) or `GameOver`.
* **Definition of Done:** A full match can be played from start to finish in the browser with readable animations and accurate state updates.

### Milestone 6: Polish & Release Readiness

* Add screen shake on explosions/recoil, hover tooltips for tile/mech types, and a "Reset / New Match" button.
* Optimize `Cargo.toml` release profile (`opt-level = "z"`, `lto = true`) for minimal WASM bundle size.
* **Definition of Done:** Clean, playable WASM build in `dist/` with zero console warnings/panics.

## 7. Verification Commands

Run these before marking any task complete:

```bash
# 1. Run all headless simulation tests
cargo test

# 2. Verify WASM compilation
cargo check --target wasm32-unknown-unknown

# 3. Verify formatting and lints
cargo clippy --all-targets

```

## 8. Release & Hosting

```bash
./scripts/build-release.sh   # writes dist/
```

* **Publish only what this script builds.** Rust embeds source paths such as `/home/<user>/.cargo/...` in the WASM. The script remaps them and fails if any are left in `dist/`; a plain `trunk build --release` does not. The paths cannot go in `.cargo/config.toml`, because it does not expand `$HOME`.
* **Serve `dist/*.wasm` compressed** (gzip or brotli) and as `application/wasm`: about 5.7 MB gzipped instead of 18.8 MB.
* **Never set `strip = true`** in `[profile.release]`: it makes `wasm-opt` fail. The `wasm-opt` version is pinned in `Trunk.toml`.
* **If Trunk times out downloading `wasm-opt`** (it allows 30 seconds for about 108 MB), download that version from the [Binaryen releases](https://github.com/WebAssembly/binaryen/releases) and put its `bin/` directory on `PATH`. Trunk uses it if the version matches.
