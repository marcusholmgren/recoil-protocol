//! Headless, deterministic game simulation.
//!
//! The submodules are plain Rust. Only [`SimPlugin`] touches Bevy, and only
//! `bevy::app`: nothing here may depend on rendering, windowing or input.

pub mod ai;
pub mod board;
pub mod hex;
pub mod mech;
pub mod orders;
pub mod resolver;

pub use board::{HexBoard, TileType};
pub use hex::{Hex, HexDir};
pub use mech::{Mech, MechId, MechType, Team};
pub use orders::{ActionOrder, MechOrder, TurnOrders};
pub use resolver::{MatchOutcome, SimEvent, resolve_turn};

use bevy::app::{App, Plugin};

/// Registers nothing: the simulation has no systems of its own. `render::animator` calls
/// [`resolve_turn`] when a turn is played.
pub struct SimPlugin;

impl Plugin for SimPlugin {
    fn build(&self, _app: &mut App) {}
}
