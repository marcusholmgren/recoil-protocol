//! Top-level game flow and the state of the current turn.

use bevy::{ecs::system::SystemParam, prelude::*};

use crate::sim::{HexBoard, MatchOutcome, Mech, MechId, Team, TurnOrders, mech::starting_mechs};

/// `MainMenu` → `PlanningP1` → `HandoffToP2` → `PlanningP2` → `Resolving`,
/// then back to `PlanningP1` or on to `GameOver`.
#[derive(States, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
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

impl GameState {
    /// The team giving orders, or `None` outside the planning phases.
    pub fn planning_team(self) -> Option<Team> {
        match self {
            Self::PlanningP1 => Some(Team::Cyan),
            Self::PlanningP2 => Some(Team::Amber),
            _ => None,
        }
    }
}

/// Run condition for everything that belongs to a planning phase.
pub fn is_planning(state: Res<State<GameState>>) -> bool {
    state.planning_team().is_some()
}

/// The match in progress. Views read it; only turn resolution may change it.
#[derive(Resource, Debug, Clone)]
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

impl Match {
    pub fn mech(&self, id: MechId) -> Option<&Mech> {
        self.mechs.iter().find(|mech| mech.id == id)
    }

    pub fn living_mechs(&self, team: Team) -> impl Iterator<Item = &Mech> {
        self.mechs
            .iter()
            .filter(move |mech| mech.team == team && mech.is_alive())
    }
}

/// How the match ended. Present once `GameState::GameOver` is reached.
#[derive(Resource, Debug)]
pub struct MatchResult(pub MatchOutcome);

/// Puts everything back to the start of turn 1 and lets Player 1 plan.
pub fn start_new_match(commands: &mut Commands, next: &mut NextState<GameState>) {
    commands.insert_resource(Match::default());
    commands.insert_resource(TurnNumber::default());
    commands.insert_resource(PlannedOrdersP1::default());
    commands.insert_resource(PlannedOrdersP2::default());
    commands.insert_resource(ActiveSelection::default());
    commands.remove_resource::<MatchResult>();
    // Unlike `set_if_different`, this also restarts the phase when Player 1 is already planning.
    next.set(GameState::PlanningP1);
}

/// Counts from 1.
#[derive(Resource, Debug)]
pub struct TurnNumber(pub u32);

impl Default for TurnNumber {
    fn default() -> Self {
        Self(1)
    }
}

#[derive(Resource, Debug, Default)]
pub struct PlannedOrdersP1(pub TurnOrders);

#[derive(Resource, Debug, Default)]
pub struct PlannedOrdersP2(pub TurnOrders);

/// The mech the active player is giving orders to.
#[derive(Resource, Debug, Default, PartialEq, Eq)]
pub struct ActiveSelection {
    pub mech_id: Option<MechId>,
}

/// Read access to the active player's orders, and never to the opponent's.
#[derive(SystemParam)]
pub struct ActivePlan<'w> {
    state: Res<'w, State<GameState>>,
    p1: Res<'w, PlannedOrdersP1>,
    p2: Res<'w, PlannedOrdersP2>,
}

impl ActivePlan<'_> {
    pub fn get(&self) -> Option<(Team, &TurnOrders)> {
        let team = self.state.planning_team()?;
        let orders = match team {
            Team::Cyan => &self.p1.0,
            Team::Amber => &self.p2.0,
        };
        Some((team, orders))
    }
}

/// Write access to the active player's orders, and never to the opponent's.
#[derive(SystemParam)]
pub struct ActivePlanMut<'w> {
    state: Res<'w, State<GameState>>,
    p1: ResMut<'w, PlannedOrdersP1>,
    p2: ResMut<'w, PlannedOrdersP2>,
}

impl ActivePlanMut<'_> {
    pub fn get_mut(&mut self) -> Option<(Team, &mut TurnOrders)> {
        let team = self.state.planning_team()?;
        let orders = match team {
            Team::Cyan => &mut self.p1.0,
            Team::Amber => &mut self.p2.0,
        };
        Some((team, orders))
    }
}
