//! Turns taps, clicks and hotkeys into orders for the active player.

use bevy::prelude::*;

use crate::{
    render::{HoveredHex, Picking, TappedHex},
    sim::{
        ActionOrder, Hex, HexBoard, HexDir, Mech, MechOrder, Team, TurnOrders,
        resolver::is_valid_move,
    },
    state::{
        ActivePlanMut, ActiveSelection, GameMode, GameState, Match, PlannedOrdersP1,
        PlannedOrdersP2, PlanningActionMode, TurnNumber, is_planning,
    },
};

pub struct PlanningPlugin;

impl Plugin for PlanningPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameMode>()
            .init_resource::<TurnNumber>()
            .init_resource::<PlannedOrdersP1>()
            .init_resource::<PlannedOrdersP2>()
            .init_resource::<ActiveSelection>()
            .init_resource::<PlanningActionMode>()
            .add_systems(
                Update,
                (handle_hotkeys, handle_board_clicks)
                    .chain()
                    .after(Picking)
                    .run_if(is_planning),
            )
            // The next player must not see what the previous one had selected.
            .add_systems(OnExit(GameState::PlanningP1), clear_selection)
            .add_systems(OnExit(GameState::PlanningP2), clear_selection);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Click {
    /// Tap or left click: select a mech, or give the order that the action mode calls for.
    Primary,
    /// Right click or Shift + left click: aim the selected mech, whatever the mode.
    Aim,
}

/// Optional shortcuts for the HUD's Move, Aim and Clear buttons.
fn handle_hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    selection: Res<ActiveSelection>,
    mut mode: ResMut<PlanningActionMode>,
    mut plan: ActivePlanMut,
) {
    // Leaves the browser's own shortcuts alone, such as Cmd+C and Ctrl+A.
    let modified = keys.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
        KeyCode::AltLeft,
        KeyCode::AltRight,
    ]);
    if modified || selection.mech_id.is_none() {
        return;
    }
    if keys.just_pressed(KeyCode::KeyM) {
        *mode = PlanningActionMode::Move;
    }
    if keys.just_pressed(KeyCode::KeyA) {
        *mode = PlanningActionMode::Aim;
    }
    if keys.just_pressed(KeyCode::KeyC) {
        clear_selected_orders(&selection, &mut mode, &mut plan);
    }
}

/// Makes the selected mech hold, ready to be given a new move.
pub fn clear_selected_orders(
    selection: &ActiveSelection,
    mode: &mut PlanningActionMode,
    plan: &mut ActivePlanMut,
) {
    if let Some(id) = selection.mech_id
        && let Some((_, orders)) = plan.get_mut()
    {
        orders.set(id, MechOrder::hold());
        *mode = PlanningActionMode::Move;
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "reads the input and writes the plan"
)]
fn handle_board_clicks(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    hovered: Res<HoveredHex>,
    tapped: Res<TappedHex>,
    current_match: Res<Match>,
    mut selection: ResMut<ActiveSelection>,
    mut mode: ResMut<PlanningActionMode>,
    mut plan: ActivePlanMut,
) {
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let (click, hex) = if buttons.just_pressed(MouseButton::Right) {
        (Click::Aim, hovered.0)
    } else if shift {
        (Click::Aim, tapped.0)
    } else {
        (Click::Primary, tapped.0)
    };

    if let Some(hex) = hex
        && let Some((team, orders)) = plan.get_mut()
    {
        apply_click(
            click,
            hex,
            team,
            &current_match,
            &mut selection,
            &mut mode,
            orders,
        );
    }
}

/// Primary click:
/// - On another own mech, selects it, ready to move or, if it has a move already, to aim.
/// - In Move mode, on a reachable hex, orders a move there and switches to Aim mode.
/// - In Move mode, on the selected mech, cancels its move.
/// - In Aim mode, along an axial line from where the mech will stand, orders a shot that way.
///
/// Aim click:
/// - Along an axial line, orders a shot that way.
/// - On the hex where the mech will stand, cancels its move, or its shot if it is not moving.
fn apply_click(
    click: Click,
    hex: Hex,
    team: Team,
    current_match: &Match,
    selection: &mut ActiveSelection,
    mode: &mut PlanningActionMode,
    orders: &mut TurnOrders,
) {
    if click == Click::Primary
        && let Some(mech) = current_match.living_mechs(team).find(|m| m.pos == hex)
        && selection.mech_id != Some(mech.id)
    {
        selection.mech_id = Some(mech.id);
        *mode = if orders.get(mech.id).move_to.is_some() {
            PlanningActionMode::Aim
        } else {
            PlanningActionMode::Move
        };
        return;
    }

    let Some(mech) = selection.mech_id.and_then(|id| current_match.mech(id)) else {
        return;
    };
    let mut order = orders.get(mech.id);
    let origin = order.move_to.unwrap_or(mech.pos);

    match (click, *mode) {
        (Click::Primary, PlanningActionMode::Move) => {
            if hex == mech.pos {
                order.move_to = None;
            } else if can_order_move(current_match, mech, hex) {
                order.move_to = Some(hex);
                *mode = PlanningActionMode::Aim;
            }
        }
        (Click::Primary, PlanningActionMode::Aim) => {
            if let Some(dir) = tap_direction(current_match, mech, origin, hex) {
                order.action = ActionOrder::Fire(dir);
            } else if hex == mech.pos {
                *mode = PlanningActionMode::Move;
            }
        }
        (Click::Aim, _) => {
            if let Some(dir) = origin.direction_to(hex) {
                order.action = ActionOrder::Fire(dir);
            } else if hex == origin {
                if order.move_to.is_some() {
                    order.move_to = None;
                    *mode = PlanningActionMode::Move;
                } else {
                    order.action = ActionOrder::None;
                }
            }
        }
    }
    orders.set(mech.id, order);
}

/// The direction that tapping `hex` in Aim mode orders `mech` to fire from `origin`. Hexes held
/// by another own mech are excluded, because tapping those selects that mech instead.
pub fn tap_direction(current_match: &Match, mech: &Mech, origin: Hex, hex: Hex) -> Option<HexDir> {
    let selects_other = current_match
        .living_mechs(mech.team)
        .any(|own| own.id != mech.id && own.pos == hex);
    origin.direction_to(hex).filter(|_| !selects_other)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::MechId;

    /// Cyan's Rail-Strider starts at (-4, 0), its Breacher at (-3, -1).
    const RAIL_STRIDER: MechId = MechId(0);
    const BREACHER: MechId = MechId(1);

    #[derive(Default)]
    struct Planner {
        game: Match,
        selection: ActiveSelection,
        mode: PlanningActionMode,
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
                &mut self.mode,
                &mut self.orders,
            );
        }
    }

    #[test]
    fn only_own_living_mechs_can_be_selected() {
        let mut planner = Planner::default();
        planner.click(Click::Primary, 4, 0);
        assert_eq!(planner.selection.mech_id, None, "Amber's mech");

        planner.game.mechs[0].hp = 0;
        planner.click(Click::Primary, -4, 0);
        assert_eq!(planner.selection.mech_id, None, "destroyed mech");

        planner.click(Click::Primary, -3, -1);
        assert_eq!(planner.selection.mech_id, Some(BREACHER));
    }

    #[test]
    fn a_move_is_queued_for_adjacent_hexes_and_cancelled_on_the_mech() {
        let mut planner = Planner::default();
        planner.click(Click::Primary, -4, 0);

        planner.click(Click::Primary, -2, 0);
        assert_eq!(
            planner.orders.get(RAIL_STRIDER),
            MechOrder::hold(),
            "too far"
        );

        planner.click(Click::Primary, -3, 0);
        let destination = Hex::new(-3, 0);
        assert_eq!(
            planner.orders.get(RAIL_STRIDER),
            MechOrder::move_to(destination)
        );

        planner.mode = PlanningActionMode::Move;
        planner.click(Click::Primary, -4, 0);
        assert_eq!(planner.orders.get(RAIL_STRIDER), MechOrder::hold());
    }

    #[test]
    fn shots_are_aimed_from_the_planned_position() {
        let mut planner = Planner::default();
        planner.click(Click::Primary, -4, 0);
        planner.click(Click::Primary, -3, 0);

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
        planner.click(Click::Primary, -4, 0);
        planner.click(Click::Primary, -3, 0);
        planner.click(Click::Aim, 0, 0);

        planner.click(Click::Aim, -3, 0);
        assert_eq!(
            planner.orders.get(RAIL_STRIDER),
            MechOrder::fire(HexDir::East)
        );
        planner.click(Click::Aim, -4, 0);
        assert_eq!(planner.orders.get(RAIL_STRIDER), MechOrder::hold());
    }

    #[test]
    fn a_full_order_takes_three_taps() {
        let mut planner = Planner::default();
        planner.click(Click::Primary, -4, 0);
        assert_eq!(planner.mode, PlanningActionMode::Move);
        planner.click(Click::Primary, -3, 0);
        assert_eq!(planner.mode, PlanningActionMode::Aim);
        planner.click(Click::Primary, 0, 0);

        let expected = MechOrder::move_and_fire(Hex::new(-3, 0), HexDir::East);
        assert_eq!(planner.orders.get(RAIL_STRIDER), expected);

        planner.click(Click::Primary, -3, 0);
        planner.click(Click::Primary, 0, 1);
        assert_eq!(
            planner.orders.get(RAIL_STRIDER),
            expected,
            "taps on the destination and off every line change nothing"
        );
    }

    #[test]
    fn selecting_a_mech_picks_the_mode_for_its_next_order() {
        let mut planner = Planner::default();
        planner.click(Click::Primary, -4, 0);
        planner.click(Click::Primary, -3, 0);

        planner.click(Click::Primary, -3, -1);
        assert_eq!(planner.selection.mech_id, Some(BREACHER));
        assert_eq!(planner.mode, PlanningActionMode::Move, "no move yet");

        planner.click(Click::Primary, -4, 0);
        assert_eq!(planner.selection.mech_id, Some(RAIL_STRIDER));
        assert_eq!(planner.mode, PlanningActionMode::Aim, "already moving");
    }

    /// Recoil makes shooting back at the hex just left a useful order.
    #[test]
    fn a_moving_mech_can_fire_at_the_hex_it_leaves() {
        let mut planner = Planner::default();
        planner.click(Click::Primary, -4, 0);
        planner.click(Click::Primary, -3, 0);
        planner.click(Click::Primary, -4, 0);
        assert_eq!(
            planner.orders.get(RAIL_STRIDER),
            MechOrder::move_and_fire(Hex::new(-3, 0), HexDir::West)
        );
    }
}
