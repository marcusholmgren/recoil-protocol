//! Top-level game flow.

use bevy::prelude::*;

use crate::sim::{HexBoard, Mech, mech::starting_mechs};

/// `MainMenu` → `PlanningP1` → `HandoffToP2` → `PlanningP2` → `Resolving`,
/// then back to `PlanningP1` or on to `GameOver`.
///
/// TODO(milestone 4): add the transitions and the per-turn resources.
#[derive(States, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[expect(
    dead_code,
    reason = "TODO(milestone 4): only the default state is entered so far"
)]
pub enum GameState {
    #[default]
    MainMenu,
    PlanningP1,
    /// Privacy screen that hides Player 1's orders.
    HandoffToP2,
    PlanningP2,
    /// Input is locked while the resolved turn plays back.
    Resolving,
    GameOver,
}

/// The match in progress. Views read it; only turn resolution may change it.
#[derive(Resource)]
pub struct Match {
    pub board: HexBoard,
    pub mechs: Vec<Mech>,
}

impl Default for Match {
    fn default() -> Self {
        Self {
            board: HexBoard::default_map(),
            mechs: starting_mechs(),
        }
    }
}
