//! Turns board clicks into orders for the active player.

use bevy::prelude::*;

use crate::{
    render::{HoveredHex, Picking},
    sim::{ActionOrder, Hex, HexBoard, Mech, MechOrder, Team, TurnOrders, resolver::is_valid_move},
    state::{
        ActivePlanMut, ActiveSelection, GameState, Match, PlannedOrdersP1, PlannedOrdersP2,
        TurnNumber, is_planning,
    },
};

pub struct PlanningPlugin;

impl Plugin for PlanningPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TurnNumber>()
            .init_resource::<PlannedOrdersP1>()
            .init_resource::<PlannedOrdersP2>()
            .init_resource::<ActiveSelection>()
            .add_systems(
                Update,
                handle_board_clicks.after(Picking).run_if(is_planning),
            )
            // The next player must not see what the previous one had selected.
            .add_systems(OnExit(GameState::PlanningP1), clear_selection)
            .add_systems(OnExit(GameState::PlanningP2), clear_selection)
            .add_systems(OnEnter(GameState::Resolving), log_unresolved_turn);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Click {
    /// Left click: select a mech or order a move.
    Select,
    /// Right click or Shift + left click: aim the selected mech.
    Aim,
}

fn handle_board_clicks(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    hovered: Res<HoveredHex>,
    current_match: Res<Match>,
    mut selection: ResMut<ActiveSelection>,
    mut plan: ActivePlanMut,
) {
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let click = if buttons.just_pressed(MouseButton::Right) {
        Click::Aim
    } else if buttons.just_pressed(MouseButton::Left) {
        if shift { Click::Aim } else { Click::Select }
    } else {
        return;
    };

    if let Some(hex) = hovered.0
        && let Some((team, orders)) = plan.get_mut()
    {
        apply_click(click, hex, team, &current_match, &mut selection, orders);
    }
}

/// - Select on an own mech selects it. On the mech already selected, it cancels its move.
/// - Select on a reachable hex orders a move there.
/// - Aim along an axial line from where the mech will stand orders a shot that way.
/// - Aim at the hex where the mech will stand cancels its move, or its shot if it is not moving.
fn apply_click(
    click: Click,
    hex: Hex,
    team: Team,
    current_match: &Match,
    selection: &mut ActiveSelection,
    orders: &mut TurnOrders,
) {
    let selected = selection.mech_id.and_then(|id| current_match.mech(id));
    let order = selected.map_or(MechOrder::hold(), |mech| orders.get(mech.id));

    match click {
        Click::Select => {
            if let Some(mech) = current_match.living_mechs(team).find(|m| m.pos == hex) {
                if selection.mech_id == Some(mech.id) {
                    orders.set(
                        mech.id,
                        MechOrder {
                            move_to: None,
                            ..order
                        },
                    );
                } else {
                    selection.mech_id = Some(mech.id);
                }
            } else if let Some(mech) = selected
                && can_order_move(current_match, mech, hex)
            {
                orders.set(
                    mech.id,
                    MechOrder {
                        move_to: Some(hex),
                        ..order
                    },
                );
            }
        }
        Click::Aim => {
            let Some(mech) = selected else {
                return;
            };
            let origin = order.move_to.unwrap_or(mech.pos);
            let new_order = if let Some(dir) = origin.direction_to(hex) {
                MechOrder {
                    action: ActionOrder::Fire(dir),
                    ..order
                }
            } else if hex != origin {
                return;
            } else if order.move_to.is_some() {
                MechOrder {
                    move_to: None,
                    ..order
                }
            } else {
                MechOrder::hold()
            };
            orders.set(mech.id, new_order);
        }
    }
}

/// Whether clicking `hex` would order `mech` to move there. Hexes held by an own mech are
/// excluded, because clicking those selects that mech instead.
pub fn can_order_move(current_match: &Match, mech: &Mech, hex: Hex) -> bool {
    let board: &HexBoard = &current_match.board;
    is_valid_move(board, mech.pos, hex)
        && !current_match
            .living_mechs(mech.team)
            .any(|own| own.pos == hex)
}

fn clear_selection(mut selection: ResMut<ActiveSelection>) {
    selection.mech_id = None;
}

/// TODO(milestone 5): resolve and animate the turn, clear both plans, advance `TurnNumber`,
/// then go to `PlanningP1` or `GameOver`.
fn log_unresolved_turn(turn: Res<TurnNumber>) {
    info!(
        "turn {} is ready to resolve (not implemented until milestone 5)",
        turn.0
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{HexDir, MechId};

    /// Cyan's Rail-Strider starts at (-4, 0), its Breacher at (-3, -1).
    const RAIL_STRIDER: MechId = MechId(0);
    const BREACHER: MechId = MechId(1);

    #[derive(Default)]
    struct Planner {
        game: Match,
        selection: ActiveSelection,
        orders: TurnOrders,
    }

    impl Planner {
        fn click(&mut self, click: Click, q: i32, r: i32) {
            let hex = Hex::new(q, r);
            apply_click(
                click,
                hex,
                Team::Cyan,
                &self.game,
                &mut self.selection,
                &mut self.orders,
            );
        }
    }

    #[test]
    fn only_own_living_mechs_can_be_selected() {
        let mut planner = Planner::default();
        planner.click(Click::Select, 4, 0);
        assert_eq!(planner.selection.mech_id, None, "Amber's mech");

        planner.game.mechs[0].hp = 0;
        planner.click(Click::Select, -4, 0);
        assert_eq!(planner.selection.mech_id, None, "destroyed mech");

        planner.click(Click::Select, -3, -1);
        assert_eq!(planner.selection.mech_id, Some(BREACHER));
    }

    #[test]
    fn a_move_is_queued_for_adjacent_hexes_and_cancelled_on_the_mech() {
        let mut planner = Planner::default();
        planner.click(Click::Select, -4, 0);

        planner.click(Click::Select, -2, 0);
        assert_eq!(
            planner.orders.get(RAIL_STRIDER),
            MechOrder::hold(),
            "too far"
        );

        planner.click(Click::Select, -3, 0);
        let destination = Hex::new(-3, 0);
        assert_eq!(
            planner.orders.get(RAIL_STRIDER),
            MechOrder::move_to(destination)
        );

        planner.click(Click::Select, -4, 0);
        assert_eq!(planner.orders.get(RAIL_STRIDER), MechOrder::hold());
    }

    #[test]
    fn shots_are_aimed_from_the_planned_position() {
        let mut planner = Planner::default();
        planner.click(Click::Select, -4, 0);
        planner.click(Click::Select, -3, 0);

        // On a line from (-3, 0), but not from the current position (-4, 0).
        planner.click(Click::Aim, -3, 3);
        let expected = MechOrder::move_and_fire(Hex::new(-3, 0), HexDir::SouthEast);
        assert_eq!(planner.orders.get(RAIL_STRIDER), expected);

        planner.click(Click::Aim, 0, 1);
        assert_eq!(planner.orders.get(RAIL_STRIDER), expected, "off every line");
    }

    #[test]
    fn aiming_at_the_mech_itself_cancels_the_move_and_then_the_shot() {
        let mut planner = Planner::default();
        planner.click(Click::Select, -4, 0);
        planner.click(Click::Select, -3, 0);
        planner.click(Click::Aim, 0, 0);

        planner.click(Click::Aim, -3, 0);
        assert_eq!(
            planner.orders.get(RAIL_STRIDER),
            MechOrder::fire(HexDir::East)
        );
        planner.click(Click::Aim, -4, 0);
        assert_eq!(planner.orders.get(RAIL_STRIDER), MechOrder::hold());
    }
}
