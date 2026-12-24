//! Previews the active player's orders with gizmos.

use bevy::prelude::*;

use super::{
    Picking,
    board_view::{HEX_RADIUS, draw_hex_outline, hex_to_world},
    mech_view::team_color,
    pointer::HoveredHex,
};
use crate::{
    planning::{can_order_move, tap_direction},
    sim::{
        ActionOrder, Hex, HexDir, Mech, MechType,
        resolver::{project_moves, trace_beam},
    },
    state::{ActivePlan, ActiveSelection, Match, PlanningActionMode, is_planning},
};

const SELECTED_COLOR: Color = Color::srgb(0.35, 1.0, 0.55);
const BEAM_COLOR: Color = Color::srgb(1.0, 0.30, 0.55);
const RECOIL_COLOR: Color = Color::srgb(1.0, 0.95, 0.30);
/// Opacity of what a tap on the hovered hex would order.
const HOVER_ALPHA: f32 = 0.4;

pub struct PreviewPlugin;

impl Plugin for PreviewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                draw_selection,
                draw_aim_lines,
                draw_queued_orders,
                draw_hovered_order,
            )
                .after(Picking)
                .run_if(is_planning),
        );
    }
}

/// Outlines the selected mech and, in Move mode, rings the hexes it can move to.
fn draw_selection(
    current_match: Res<Match>,
    selection: Res<ActiveSelection>,
    mode: Res<PlanningActionMode>,
    mut gizmos: Gizmos,
) {
    let Some(mech) = selection.mech_id.and_then(|id| current_match.mech(id)) else {
        return;
    };
    draw_hex_outline(&mut gizmos, mech.pos, HEX_RADIUS - 4.0, SELECTED_COLOR);
    if *mode != PlanningActionMode::Move {
        return;
    }
    for hex in mech.pos.neighbors() {
        if can_order_move(&current_match, mech, hex) {
            let ring = SELECTED_COLOR.with_alpha(0.6);
            gizmos.circle_2d(world(hex), HEX_RADIUS * 0.55, ring);
        }
    }
}

/// In Aim mode, marks every hex that can be tapped to fire: an arrow for each direction, then
/// dots out to the edge of the board.
fn draw_aim_lines(
    current_match: Res<Match>,
    selection: Res<ActiveSelection>,
    mode: Res<PlanningActionMode>,
    plan: ActivePlan,
    mut gizmos: Gizmos,
) {
    if *mode != PlanningActionMode::Aim {
        return;
    }
    let Some((_, orders)) = plan.get() else {
        return;
    };
    let Some(mech) = selection.mech_id.and_then(|id| current_match.mech(id)) else {
        return;
    };
    let projected = project_moves(&current_match.board, &current_match.mechs, orders);
    // A mech that walks into a pit never gets to fire.
    if !projected.iter().any(|m| m.id == mech.id && m.is_alive()) {
        return;
    }

    let order = orders.get(mech.id);
    let origin = order.move_to.unwrap_or(mech.pos);
    for dir in HexDir::ALL {
        // The queued shot is drawn on this line instead.
        if order.action == ActionOrder::Fire(dir) {
            continue;
        }
        let line = std::iter::successors(Some(origin.neighbor(dir)), |hex| Some(hex.neighbor(dir)))
            .take_while(|&hex| current_match.board.in_bounds(hex))
            .filter(|&hex| tap_direction(&current_match, mech, origin, hex).is_some());
        for hex in line {
            if hex == origin.neighbor(dir) {
                let along = world(hex) - world(origin);
                let (tail, tip) = (world(origin) + along * 0.55, world(origin) + along * 1.15);
                gizmos
                    .arrow_2d(tail, tip, BEAM_COLOR)
                    .with_tip_length(HEX_RADIUS * 0.35);
            } else {
                gizmos.circle_2d(world(hex), HEX_RADIUS * 0.12, BEAM_COLOR);
            }
        }
    }
}

fn draw_queued_orders(current_match: Res<Match>, plan: ActivePlan, mut gizmos: Gizmos) {
    let Some((team, orders)) = plan.get() else {
        return;
    };
    let projected = project_moves(&current_match.board, &current_match.mechs, orders);

    for mech in current_match.living_mechs(team) {
        let order = orders.get(mech.id);
        if let Some(to) = order.move_to {
            draw_move(&mut gizmos, mech.pos, to, team_color(team));
        }
        // A mech that walks into a pit never gets to fire.
        if let ActionOrder::Fire(dir) = order.action
            && let Some(shooter) = projected.iter().find(|m| m.id == mech.id && m.is_alive())
        {
            draw_shot(&mut gizmos, &current_match, &projected, shooter, dir, 1.0);
        }
    }
}

/// Shows what a tap on the hovered hex would order. Holding Shift aims, as it does for clicks.
fn draw_hovered_order(
    current_match: Res<Match>,
    selection: Res<ActiveSelection>,
    mode: Res<PlanningActionMode>,
    keys: Res<ButtonInput<KeyCode>>,
    hovered: Res<HoveredHex>,
    plan: ActivePlan,
    mut gizmos: Gizmos,
) {
    let Some((team, orders)) = plan.get() else {
        return;
    };
    let Some(mech) = selection.mech_id.and_then(|id| current_match.mech(id)) else {
        return;
    };
    let Some(hex) = hovered.0 else {
        return;
    };
    let order = orders.get(mech.id);

    let aiming = *mode == PlanningActionMode::Aim
        || keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    if !aiming {
        if order.move_to != Some(hex) && can_order_move(&current_match, mech, hex) {
            let color = team_color(team).with_alpha(HOVER_ALPHA);
            draw_move(&mut gizmos, mech.pos, hex, color);
        }
        return;
    }

    let projected = project_moves(&current_match.board, &current_match.mechs, orders);
    if let Some(shooter) = projected.iter().find(|m| m.id == mech.id && m.is_alive())
        && let Some(dir) = tap_direction(&current_match, mech, shooter.pos, hex)
        && order.action != ActionOrder::Fire(dir)
    {
        draw_shot(
            &mut gizmos,
            &current_match,
            &projected,
            shooter,
            dir,
            HOVER_ALPHA,
        );
    }
}

fn draw_move(gizmos: &mut Gizmos, from: Hex, to: Hex, color: Color) {
    gizmos.line_2d(world(from), world(to), color);
    gizmos.circle_2d(world(to), HEX_RADIUS * 0.3, color);
}

fn draw_shot(
    gizmos: &mut Gizmos,
    current_match: &Match,
    mechs: &[Mech],
    shooter: &Mech,
    dir: HexDir,
    alpha: f32,
) {
    let start = shooter.pos;
    let path = trace_beam(&current_match.board, mechs, shooter.mech_type, start, dir);
    let points = beam_points(start, dir, &path);
    let beam = BEAM_COLOR.with_alpha(alpha);
    if let Some(&end) = points.last() {
        gizmos.circle_2d(end, HEX_RADIUS * 0.15, beam);
    }
    gizmos.linestrip_2d(points, beam);

    if shooter.mech_type == MechType::RailStrider {
        let behind = start.neighbor(dir.opposite());
        gizmos
            .arrow_2d(world(start), world(behind), RECOIL_COLOR.with_alpha(alpha))
            .with_tip_length(HEX_RADIUS * 0.3);
    }
}

/// The line to draw for a traced beam. Where the beam turns, it first touches the wall's edge.
pub fn beam_points(start: Hex, dir: HexDir, path: &[Hex]) -> Vec<Vec2> {
    let mut points = vec![world(start)];
    let mut previous = start;
    let mut dir = dir;
    for &hex in path {
        let straight_ahead = previous.neighbor(dir);
        if hex != straight_ahead {
            points.push(world(previous).midpoint(world(straight_ahead)));
            dir = previous.direction_to(hex).unwrap_or(dir);
        }
        points.push(world(hex));
        previous = hex;
    }
    points
}

fn world(hex: Hex) -> Vec2 {
    hex_to_world(hex, HEX_RADIUS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reflected_beam_touches_the_wall_before_turning() {
        // East along one hex, then southeast because (2, 0) is a wall.
        let path = [Hex::new(1, 0), Hex::new(1, 1)];
        let points = beam_points(Hex::ZERO, HexDir::East, &path);

        let wall_edge = world(Hex::new(1, 0)).midpoint(world(Hex::new(2, 0)));
        assert_eq!(
            points,
            [world(Hex::ZERO), world(path[0]), wall_edge, world(path[1])]
        );
    }
}
