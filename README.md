# Recoil Protocol

A fast, deterministic 2D tactical arcade board game built in Rust with **Bevy 0.20** and compiled to **WebAssembly** — playable right in your browser.

Command a squad of 3 mechs on a hexagonal arena, 9 hexes across, where **both sides' orders play out in the same turn**. Plan your moves in secret, account for weapon recoil, smash enemies into walls or pits, and trigger fuel cell chain reactions.

**Play live:** `https://marcusholmgren.github.io/recoil-protocol/`

---

## Game Modes

- **Versus Computer:** Play `Cyan` against a deterministic, blind AI opponent that plans without seeing your queued orders.
- **Two Players:** Pass-and-play with secret planning on the same screen with a privacy handoff overlay between Player 1 and Player 2.

---

## Rules at a Glance

Every match gets a new, randomly generated map. It is mirrored through the center so both sides have the same terrain, and the rim and the hexes around the starting positions are always open. **Same Map** on the game-over screen replays the last one.

Each turn has two phases: **Secret Planning** and **Resolution**.

1. **Movement:** All mechs move at the same time, up to one hex each. Moving into a pit destroys the mech. If two mechs target the same hex or try to swap places, both stay put and take `1` collision damage (cascading to any mech blocked behind them).
2. **Weapons & Recoil:** Weapons fire one at a time, in a fixed order: all of Cyan's mechs, then all of Amber's. A mech destroyed before its turn does not fire.
   - **Rail-Strider (4 HP):** Long-range line shot (`2` dmg). Pushes the target `1` hex away **and pushes itself `1` hex backward (recoil)**.
   - **Breacher (5 HP):** Short-range 1–2 hex blast (`2` dmg). Destroys intact walls instantly and pushes targets `2` hexes.
   - **Prism (3 HP):** Piercing laser (`1` dmg per mech hit, no knockback). **Reflects once** off a wall with a 60° clockwise bounce.
3. **Collisions & Hazards:**
   - Pushed into a **Wall / Cracked Wall:** Stops, takes `+1` collision damage, and the wall degrades (`Wall` → `CrackedWall` → `Floor`).
   - Pushed into another **Mech:** Both take `+1` damage and stop.
   - Pushed against the **edge of the arena:** Stops and takes `+1` damage.
   - Pushed into a **Pit:** Instant destruction.
   - **Fuel Cells:** Explode when shot or when a mech is pushed into them, dealing `2` damage to adjacent mechs, pushing them `1` hex outward and degrading adjacent walls — triggering chain reactions across adjacent cells.
4. **Victory:** Eliminate all 3 enemy mechs to win (or tie if both squads fall on the same turn).

---

## Controls

Everything works with single taps or left clicks, on touchscreens, trackpads and mice alike:

1. **Tap one of your mechs** to select it. The bar at the bottom shows its HP and orders.
2. **Tap a ringed hex** to move there. The game then switches from **Move** to **Aim**.
3. **Tap any marked hex** along the six lines to fire in that direction.
4. Tap your next mech, or **Confirm Orders** to end your planning.

Use the **Move** and **Aim** buttons to change an order or to fire without moving, and **Clear** to remove the mech's orders. Dragging never gives an order, so you can slide a finger over the board to inspect tiles and mechs.

| Optional shortcut | Input |
| :--- | :--- |
| Move / Aim / Clear | **M** / **A** / **C** |
| Aim in either mode | **Right-click** or **Shift + left-click** along a line |
| Cancel a move | **Right-click** the hex the mech is moving to |
| Cancel a shot | **Right-click** the mech when it has no move queued |
| Restart | Click **New Match** twice |

---

## Architecture

The codebase strictly separates deterministic game rules from rendering so the entire simulation can be tested headlessly with `cargo test`:

- `src/sim/` — Pure Rust simulation core (`hex`, `board`, `mech`, `orders`, `resolver`, `ai`). Zero Bevy rendering or physics engine dependencies.
- `src/render/` — Procedural 2D vector visuals (`Mesh2d`, `ColorMaterial`, `Gizmos`), mouse-to-hex picking, tactical previews, and event playback animations.
- `src/planning.rs`, `src/state.rs` — Turning clicks into orders, and the turn and game-mode state machine.
- `src/ui/` — Minimal `bevy_ui` screens (main menu, handoff privacy screen, HUD, hover tooltips, game over).
- `docs/` — Game design and Architecture Decision Records (in Swedish).

---

## Building Locally

### Prerequisites

- Rust stable toolchain with the WASM target:

  ```bash
  rustup target add wasm32-unknown-unknown
  ```

- [Trunk](https://trunkrs.dev/):

  ```bash
  cargo install --locked trunk
  ```

- On Linux, the development packages for udev and Wayland (needed by `cargo test`). On Debian and Ubuntu:

  ```bash
  sudo apt-get install pkg-config libudev-dev libwayland-dev
  ```

### Play and test

```bash
trunk serve    # then open http://localhost:8080
cargo test     # headless tests, no browser needed
```

The first build compiles all of Bevy and takes several minutes.

### Release build

```bash
./scripts/build-release.sh    # writes dist/
```

Use this script instead of `trunk build --release` for anything you publish: it keeps local paths, and with them your username, out of the WASM file. To host the game in a subfolder, set the path first:

```bash
TRUNK_BUILD_PUBLIC_URL=/recoil-protocol/ ./scripts/build-release.sh
```

Serve the `.wasm` file with gzip or brotli compression: that takes it from about 19 MB to 6 MB. See [AGENTS.md](AGENTS.md) for more on releases, including what to do if the `wasm-opt` download times out.

Every push to `main` is tested, built and deployed to GitHub Pages by [`deploy.yml`](.github/workflows/deploy.yml).

---

## License

[MIT](LICENSE)
