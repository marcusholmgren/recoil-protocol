//! Top-level game flow and the state of the current turn.

use bevy::{ecs::system::SystemParam, prelude::*};

use crate::sim::{
    HexBoard, MatchOutcome, Mech, MechId, Team, TurnOrders,
    board::{ARENA_RADIUS, DEFAULT_SEED},
    mech::starting_mechs,
};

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

/// Who gives the orders. Chosen in the main menu and kept for rematches.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GameMode {
    /// Two players sharing the screen.
    #[default]
    PassAndPlay,
    /// One player; the computer controls this team.
    VsAi(Team),
}

impl GameMode {
    pub fn ai_team(self) -> Option<Team> {
        match self {
            Self::PassAndPlay => None,
            Self::VsAi(team) => Some(team),
        }
    }

    /// Where every turn starts.
    pub fn first_planning_state(self) -> GameState {
        match self {
            Self::VsAi(Team::Cyan) => GameState::PlanningP2,
            Self::PassAndPlay | Self::VsAi(Team::Amber) => GameState::PlanningP1,
        }
    }

    /// Where confirming orders in `state` leads, or `None` outside the planning phases.
    pub fn after_confirm(self, state: GameState) -> Option<GameState> {
        match (state, self) {
            (GameState::PlanningP1, Self::PassAndPlay) => Some(GameState::HandoffToP2),
            (GameState::PlanningP1 | GameState::PlanningP2, _) => Some(GameState::Resolving),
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
        Self::from_seed(MatchSeed::default())
    }
}

impl Match {
    pub fn from_seed(seed: MatchSeed) -> Self {
        Self {
            board: HexBoard::generate_map(ARENA_RADIUS, seed.0),
            mechs: starting_mechs(),
        }
    }

    pub fn mech(&self, id: MechId) -> Option<&Mech> {
        self.mechs.iter().find(|mech| mech.id == id)
    }

    pub fn living_mechs(&self, team: Team) -> impl Iterator<Item = &Mech> {
        self.mechs
            .iter()
            .filter(move |mech| mech.team == team && mech.is_alive())
    }
}

/// Decides the map of the match in progress. The same seed always gives the same map.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchSeed(pub u64);

impl Default for MatchSeed {
    fn default() -> Self {
        Self(DEFAULT_SEED)
    }
}

impl MatchSeed {
    /// A seed for a new map. The moment the player clicks is random enough, and unlike the
    /// system clock it also works in the browser.
    pub fn fresh(time: &Time<Real>) -> Self {
        Self(time.elapsed().as_nanos() as u64)
    }
}

/// How the match ended. Present once `GameState::GameOver` is reached.
#[derive(Resource, Debug)]
pub struct MatchResult(pub MatchOutcome);

/// Puts everything back to the start of turn 1 and begins planning.
pub fn start_new_match(
    commands: &mut Commands,
    next: &mut NextState<GameState>,
    mode: GameMode,
    seed: MatchSeed,
) {
    commands.insert_resource(mode);
    commands.insert_resource(seed);
    commands.insert_resource(Match::from_seed(seed));
    commands.insert_resource(TurnNumber::default());
    commands.insert_resource(PlannedOrdersP1::default());
    commands.insert_resource(PlannedOrdersP2::default());
    commands.insert_resource(ActiveSelection::default());
    commands.insert_resource(PlanningActionMode::default());
    commands.remove_resource::<MatchResult>();
    // Unlike `set_if_different`, this also restarts a planning phase that is already running.
    next.set(mode.first_planning_state());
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

/// What a tap on the board orders the selected mech to do.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PlanningActionMode {
    #[default]
    Move,
    Aim,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{HexDir, MechOrder};

    /// The states of one turn, from the first planning phase until the orders resolve.
    fn turn(mode: GameMode) -> Vec<GameState> {
        let mut states = vec![mode.first_planning_state()];
        while let Some(&last) = states.last()
            && last != GameState::Resolving
        {
            let next = match last {
                GameState::HandoffToP2 => Some(GameState::PlanningP2),
                state => mode.after_confirm(state),
            };
            states.extend(next);
            assert!(next.is_some() && states.len() < 10, "stuck in {last:?}");
        }
        states
    }

    #[test]
    fn both_players_plan_in_pass_and_play() {
        let expected = [
            GameState::PlanningP1,
            GameState::HandoffToP2,
            GameState::PlanningP2,
            GameState::Resolving,
        ];
        assert_eq!(turn(GameMode::PassAndPlay), expected);
    }

    #[test]
    fn a_new_match_forgets_the_previous_one() {
        let mut world = World::new();
        let mut finished = Match::default();
        finished.mechs.clear();
        let mut orders = TurnOrders::default();
        orders.set(MechId(0), MechOrder::fire(HexDir::East));
        world.insert_resource(finished);
        world.insert_resource(TurnNumber(7));
        world.insert_resource(PlannedOrdersP1(orders.clone()));
        world.insert_resource(PlannedOrdersP2(orders));
        world.insert_resource(ActiveSelection {
            mech_id: Some(MechId(0)),
        });
        world.insert_resource(PlanningActionMode::Aim);
        world.insert_resource(MatchResult(MatchOutcome::Draw));

        let mode = GameMode::VsAi(Team::Amber);
        let seed = MatchSeed(42);
        start_new_match(&mut world.commands(), &mut NextState::default(), mode, seed);
        world.flush();

        assert_eq!(*world.resource::<GameMode>(), mode);
        assert_eq!(*world.resource::<MatchSeed>(), seed);
        let expected_board = HexBoard::generate_map(ARENA_RADIUS, 42);
        assert_eq!(world.resource::<Match>().board, expected_board);
        assert_eq!(world.resource::<Match>().mechs, starting_mechs());
        assert_eq!(world.resource::<TurnNumber>().0, 1);
        assert!(world.resource::<PlannedOrdersP1>().0.orders.is_empty());
        assert!(world.resource::<PlannedOrdersP2>().0.orders.is_empty());
        assert_eq!(world.resource::<ActiveSelection>().mech_id, None);
        assert_eq!(
            *world.resource::<PlanningActionMode>(),
            PlanningActionMode::Move
        );
        assert!(!world.contains_resource::<MatchResult>());
    }

    #[test]
    fn only_the_human_plans_against_the_ai() {
        for ai_team in [Team::Cyan, Team::Amber] {
            let states = turn(GameMode::VsAi(ai_team));
            assert_eq!(states.len(), 2);
            assert!(
                states[0]
                    .planning_team()
                    .is_some_and(|team| team != ai_team)
            );
        }
    }
}
