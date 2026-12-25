//! Deterministic turn resolution.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::sim::board::{HexBoard, TileType};
use crate::sim::hex::{Hex, HexDir};
use crate::sim::mech::{Mech, MechId, MechType, Team};
use crate::sim::orders::{ActionOrder, TurnOrders};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchOutcome {
    Ongoing,
    Winner(Team),
    Draw,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimEvent {
    Moved {
        mech: MechId,
        from: Hex,
        to: Hex,
    },
    MoveCollision {
        mech: MechId,
        target: Hex,
        damage: i32,
    },
    BeamFired {
        shooter: MechId,
        mech_type: MechType,
        path: Vec<Hex>,
    },
    Damaged {
        mech: MechId,
        amount: i32,
        hp_left: i32,
    },
    KnockedBack {
        mech: MechId,
        from: Hex,
        to: Hex,
    },
    WallDegraded {
        hex: Hex,
        new_tile: TileType,
    },
    FuelCellExploded {
        hex: Hex,
    },
    MechDestroyed {
        mech: MechId,
        at: Hex,
        fell_in_pit: bool,
    },
}

/// Hexes a Breacher shot reaches.
const BREACHER_RANGE: usize = 2;
/// Upper bound on Prism beam steps, so a reflected beam always ends.
const PRISM_MAX_STEPS: usize = 16;

/// Whether a mech at `from` may be ordered to move to `to`.
/// Occupied hexes are allowed: the occupant may leave, otherwise the mover bumps.
pub fn is_valid_move(board: &HexBoard, from: Hex, to: Hex) -> bool {
    from.distance(to) == 1 && matches!(board.get_tile(to), Some(TileType::Floor | TileType::Pit))
}

/// The mechs as they would stand after `orders` move them, if nothing gets in the way.
/// Lets the planner preview shots without knowing the opponent's orders.
pub fn project_moves(board: &HexBoard, mechs: &[Mech], orders: &TurnOrders) -> Vec<Mech> {
    let mut projected = mechs.to_vec();
    for mech in projected.iter_mut().filter(|m| m.is_alive()) {
        if let Some(to) = orders.get(mech.id).move_to
            && is_valid_move(board, mech.pos, to)
        {
            mech.pos = to;
            if board.get_tile(to) == Some(TileType::Pit) {
                mech.hp = 0;
            }
        }
    }
    projected
}

/// The hexes a shot passes through, excluding `start` and ending with whatever stops it.
/// Turn resolution and the planning preview both use this, so they always agree.
pub fn trace_beam(
    board: &HexBoard,
    mechs: &[Mech],
    mech_type: MechType,
    start: Hex,
    dir: HexDir,
) -> Vec<Hex> {
    match mech_type {
        MechType::RailStrider => trace_shot(board, mechs, start, dir, usize::MAX),
        MechType::Breacher => trace_shot(board, mechs, start, dir, BREACHER_RANGE),
        MechType::Prism => trace_prism(board, start, dir),
    }
}

/// A straight shot that stops at the first mech, wall or fuel cell.
fn trace_shot(board: &HexBoard, mechs: &[Mech], start: Hex, dir: HexDir, range: usize) -> Vec<Hex> {
    let mut path = Vec::new();
    let mut cursor = start;

    while path.len() < range {
        cursor = cursor.neighbor(dir);
        let Some(tile) = board.get_tile(cursor) else {
            break;
        };
        path.push(cursor);

        let passable = matches!(tile, TileType::Floor | TileType::Pit);
        if !passable || find_alive_at(mechs, cursor).is_some() {
            break;
        }
    }
    path
}

/// A laser that pierces mechs and reflects off the first wall it meets.
/// That wall is not part of the path: the beam turns in the hex before it.
fn trace_prism(board: &HexBoard, start: Hex, initial_dir: HexDir) -> Vec<Hex> {
    let mut path = Vec::new();
    let mut cursor = start;
    let mut dir = initial_dir;
    let mut reflected = false;

    for _ in 0..PRISM_MAX_STEPS {
        let next = cursor.neighbor(dir);
        match board.get_tile(next) {
            None => break,
            Some(TileType::Wall | TileType::CrackedWall) if !reflected => {
                reflected = true;
                dir = dir.reflect_clockwise();
            }
            Some(TileType::Wall | TileType::CrackedWall | TileType::FuelCell) => {
                path.push(next);
                break;
            }
            Some(TileType::Floor | TileType::Pit) => {
                path.push(next);
                cursor = next;
            }
        }
    }
    path
}

/// Resolves one full turn deterministically and returns the ordered event log for animation.
pub fn resolve_turn(
    board: &mut HexBoard,
    mechs: &mut [Mech],
    orders: &TurnOrders,
) -> (Vec<SimEvent>, MatchOutcome) {
    let mut events = Vec::new();
    let mut fuel_queue: VecDeque<Hex> = VecDeque::new();
    let mut exploded_cells: BTreeSet<Hex> = BTreeSet::new();

    // 1. Movement Phase (simultaneous with collision & swap blocking)
    resolve_movement(board, mechs, orders, &mut events);

    // 2. Action & Weapon Phase (deterministic MechId order)
    let mut order_ids: Vec<MechId> = mechs
        .iter()
        .filter(|m| m.is_alive())
        .map(|m| m.id)
        .collect();
    order_ids.sort();

    for shooter_id in order_ids {
        let Some(shooter_idx) = find_alive_idx(mechs, shooter_id) else {
            continue;
        };
        let action = orders.get(shooter_id).action;
        let ActionOrder::Fire(dir) = action else {
            continue;
        };

        mechs[shooter_idx].facing = dir;
        let mech_type = mechs[shooter_idx].mech_type;
        let start = mechs[shooter_idx].pos;

        match mech_type {
            MechType::RailStrider => {
                resolve_rail_strider(
                    board,
                    mechs,
                    shooter_id,
                    start,
                    dir,
                    &mut events,
                    &mut fuel_queue,
                );
            }
            MechType::Breacher => {
                resolve_breacher(
                    board,
                    mechs,
                    shooter_id,
                    start,
                    dir,
                    &mut events,
                    &mut fuel_queue,
                );
            }
            MechType::Prism => {
                resolve_prism(
                    board,
                    mechs,
                    shooter_id,
                    start,
                    dir,
                    &mut events,
                    &mut fuel_queue,
                );
            }
        }

        // 3. Process any fuel cell chain reactions triggered immediately
        process_fuel_chain(
            board,
            mechs,
            &mut fuel_queue,
            &mut exploded_cells,
            &mut events,
        );
    }

    let outcome = check_outcome(mechs);
    (events, outcome)
}

fn resolve_movement(
    board: &HexBoard,
    mechs: &mut [Mech],
    orders: &TurnOrders,
    events: &mut Vec<SimEvent>,
) {
    let mut desired: BTreeMap<MechId, Hex> = BTreeMap::new();
    let mut current: BTreeMap<MechId, Hex> = BTreeMap::new();

    for m in mechs.iter().filter(|m| m.is_alive()) {
        current.insert(m.id, m.pos);
        let raw_target = orders.get(m.id).move_to.unwrap_or(m.pos);
        let valid = is_valid_move(board, m.pos, raw_target);
        desired.insert(m.id, if valid { raw_target } else { m.pos });
    }

    let mut target_counts: BTreeMap<Hex, usize> = BTreeMap::new();
    for hex in desired.values() {
        *target_counts.entry(*hex).or_insert(0) += 1;
    }

    let mut bumped: BTreeSet<MechId> = BTreeSet::new();
    let ids: Vec<MechId> = current.keys().copied().collect();

    for id in &ids {
        let Some(&from) = current.get(id) else {
            continue;
        };
        let Some(&to) = desired.get(id) else {
            continue;
        };
        if from == to {
            continue;
        }
        // Same-hex collision
        if target_counts.get(&to).copied().unwrap_or(0) > 1 {
            bumped.insert(*id);
            continue;
        }
        // Swap collision (A -> B and B -> A)
        let swapped = ids.iter().any(|other| {
            other != id
                && current.get(other).copied() == Some(to)
                && desired.get(other).copied() == Some(from)
        });
        if swapped {
            bumped.insert(*id);
        }
    }

    // A bumped mech stays put, so whoever was following into its hex is bumped too, and so on
    // down the line. Mechs that never tried to move are covered by the same-hex check.
    loop {
        let blocked: Vec<MechId> = ids
            .iter()
            .copied()
            .filter(|id| !bumped.contains(id))
            .filter(|id| {
                bumped.iter().any(|other| {
                    let occupied = current.get(other);
                    occupied.is_some() && occupied == desired.get(id)
                })
            })
            .collect();
        if blocked.is_empty() {
            break;
        }
        bumped.extend(blocked);
    }

    for m in mechs.iter_mut().filter(|m| m.is_alive()) {
        let from = m.pos;
        let to = desired.get(&m.id).copied().unwrap_or(from);

        if bumped.contains(&m.id) {
            events.push(SimEvent::MoveCollision {
                mech: m.id,
                target: to,
                damage: 1,
            });
            apply_damage(m, 1, false, events);
        } else if to != from {
            m.pos = to;
            events.push(SimEvent::Moved {
                mech: m.id,
                from,
                to,
            });
            if board.get_tile(to) == Some(TileType::Pit) {
                destroy_in_pit(m, events);
            }
        }
    }
}

fn resolve_rail_strider(
    board: &mut HexBoard,
    mechs: &mut [Mech],
    shooter_id: MechId,
    start: Hex,
    dir: HexDir,
    events: &mut Vec<SimEvent>,
    fuel_queue: &mut VecDeque<Hex>,
) {
    let path = trace_beam(board, mechs, MechType::RailStrider, start, dir);
    let hit = path.last().copied();
    events.push(SimEvent::BeamFired {
        shooter: shooter_id,
        mech_type: MechType::RailStrider,
        path,
    });

    if let Some(hex) = hit {
        if let Some(target_idx) = find_alive_at(mechs, hex) {
            let target_id = mechs[target_idx].id;
            apply_damage(&mut mechs[target_idx], 2, false, events);
            push_mech(board, mechs, target_id, dir, 1, events, fuel_queue);
        } else if board.get_tile(hex) == Some(TileType::FuelCell) {
            fuel_queue.push_back(hex);
        } else {
            degrade_wall(board, hex, false, events);
        }
    }

    // Recoil pushes the shooter back whether or not the shot hit anything.
    push_mech(
        board,
        mechs,
        shooter_id,
        dir.opposite(),
        1,
        events,
        fuel_queue,
    );
}

fn resolve_breacher(
    board: &mut HexBoard,
    mechs: &mut [Mech],
    shooter_id: MechId,
    start: Hex,
    dir: HexDir,
    events: &mut Vec<SimEvent>,
    fuel_queue: &mut VecDeque<Hex>,
) {
    let path = trace_beam(board, mechs, MechType::Breacher, start, dir);
    let hit = path.last().copied();
    events.push(SimEvent::BeamFired {
        shooter: shooter_id,
        mech_type: MechType::Breacher,
        path,
    });

    if let Some(hex) = hit {
        if let Some(target_idx) = find_alive_at(mechs, hex) {
            let target_id = mechs[target_idx].id;
            apply_damage(&mut mechs[target_idx], 2, false, events);
            push_mech(board, mechs, target_id, dir, 2, events, fuel_queue);
        } else if board.get_tile(hex) == Some(TileType::FuelCell) {
            fuel_queue.push_back(hex);
        } else {
            degrade_wall(board, hex, true, events);
        }
    }
}

fn resolve_prism(
    board: &HexBoard,
    mechs: &mut [Mech],
    shooter_id: MechId,
    start: Hex,
    dir: HexDir,
    events: &mut Vec<SimEvent>,
    fuel_queue: &mut VecDeque<Hex>,
) {
    let path = trace_beam(board, mechs, MechType::Prism, start, dir);
    events.push(SimEvent::BeamFired {
        shooter: shooter_id,
        mech_type: MechType::Prism,
        path: path.clone(),
    });

    for hex in path {
        if board.get_tile(hex) == Some(TileType::FuelCell) {
            fuel_queue.push_back(hex);
        } else if let Some(target_idx) = find_alive_at(mechs, hex) {
            apply_damage(&mut mechs[target_idx], 1, false, events);
        }
    }
}

fn push_mech(
    board: &mut HexBoard,
    mechs: &mut [Mech],
    mech_id: MechId,
    dir: HexDir,
    steps: u32,
    events: &mut Vec<SimEvent>,
    fuel_queue: &mut VecDeque<Hex>,
) {
    for _ in 0..steps {
        let Some(idx) = find_alive_idx(mechs, mech_id) else {
            return;
        };
        let from = mechs[idx].pos;
        let to = from.neighbor(dir);

        if !board.in_bounds(to) {
            apply_damage(&mut mechs[idx], 1, false, events);
            return;
        }

        if let Some(other_idx) = find_alive_at(mechs, to) {
            apply_damage(&mut mechs[idx], 1, false, events);
            apply_damage(&mut mechs[other_idx], 1, false, events);
            return;
        }

        match board.get_tile(to) {
            Some(TileType::Wall | TileType::CrackedWall) => {
                degrade_wall(board, to, false, events);
                apply_damage(&mut mechs[idx], 1, false, events);
                return;
            }
            Some(TileType::FuelCell) => {
                fuel_queue.push_back(to);
                apply_damage(&mut mechs[idx], 1, false, events);
                return;
            }
            Some(TileType::Pit) => {
                mechs[idx].pos = to;
                events.push(SimEvent::KnockedBack {
                    mech: mech_id,
                    from,
                    to,
                });
                destroy_in_pit(&mut mechs[idx], events);
                return;
            }
            Some(TileType::Floor) => {
                mechs[idx].pos = to;
                events.push(SimEvent::KnockedBack {
                    mech: mech_id,
                    from,
                    to,
                });
            }
            None => return,
        }
    }
}

fn process_fuel_chain(
    board: &mut HexBoard,
    mechs: &mut [Mech],
    fuel_queue: &mut VecDeque<Hex>,
    exploded_cells: &mut BTreeSet<Hex>,
    events: &mut Vec<SimEvent>,
) {
    while let Some(cell_hex) = fuel_queue.pop_front() {
        if exploded_cells.contains(&cell_hex) {
            continue;
        }
        if board.get_tile(cell_hex) != Some(TileType::FuelCell) {
            continue;
        }

        exploded_cells.insert(cell_hex);
        board.set_tile(cell_hex, TileType::Floor);
        events.push(SimEvent::FuelCellExploded { hex: cell_hex });

        for dir in HexDir::ALL {
            let adj = cell_hex.neighbor(dir);
            if !board.in_bounds(adj) {
                continue;
            }

            if board.get_tile(adj) == Some(TileType::FuelCell) {
                fuel_queue.push_back(adj);
            } else if matches!(
                board.get_tile(adj),
                Some(TileType::Wall | TileType::CrackedWall)
            ) {
                degrade_wall(board, adj, false, events);
            }

            if let Some(mech_idx) = find_alive_at(mechs, adj) {
                let target_id = mechs[mech_idx].id;
                apply_damage(&mut mechs[mech_idx], 2, false, events);
                push_mech(board, mechs, target_id, dir, 1, events, fuel_queue);
            }
        }
    }
}

fn degrade_wall(board: &mut HexBoard, hex: Hex, instant: bool, events: &mut Vec<SimEvent>) {
    let Some(tile) = board.get_tile(hex) else {
        return;
    };
    let next = match (tile, instant) {
        (TileType::Wall, false) => TileType::CrackedWall,
        (TileType::Wall, true) | (TileType::CrackedWall, _) => TileType::Floor,
        _ => return,
    };
    board.set_tile(hex, next);
    events.push(SimEvent::WallDegraded {
        hex,
        new_tile: next,
    });
}

fn apply_damage(mech: &mut Mech, amount: i32, fell_in_pit: bool, events: &mut Vec<SimEvent>) {
    if !mech.is_alive() {
        return;
    }
    mech.hp = (mech.hp - amount).max(0);
    events.push(SimEvent::Damaged {
        mech: mech.id,
        amount,
        hp_left: mech.hp,
    });
    if mech.hp == 0 {
        events.push(SimEvent::MechDestroyed {
            mech: mech.id,
            at: mech.pos,
            fell_in_pit,
        });
    }
}

fn destroy_in_pit(mech: &mut Mech, events: &mut Vec<SimEvent>) {
    if !mech.is_alive() {
        return;
    }
    let dmg = mech.hp;
    apply_damage(mech, dmg, true, events);
}

fn find_alive_idx(mechs: &[Mech], id: MechId) -> Option<usize> {
    mechs.iter().position(|m| m.id == id && m.is_alive())
}

fn find_alive_at(mechs: &[Mech], hex: Hex) -> Option<usize> {
    mechs.iter().position(|m| m.pos == hex && m.is_alive())
}

fn check_outcome(mechs: &[Mech]) -> MatchOutcome {
    let cyan_alive = mechs.iter().any(|m| m.team == Team::Cyan && m.is_alive());
    let amber_alive = mechs.iter().any(|m| m.team == Team::Amber && m.is_alive());

    match (cyan_alive, amber_alive) {
        (true, true) => MatchOutcome::Ongoing,
        (true, false) => MatchOutcome::Winner(Team::Cyan),
        (false, true) => MatchOutcome::Winner(Team::Amber),
        (false, false) => MatchOutcome::Draw,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::orders::MechOrder;

    #[test]
    fn simultaneous_same_hex_move_causes_bump_damage() {
        let mut board = HexBoard::new_arena(3);
        let mut mechs = vec![
            Mech::new(
                MechId(1),
                Team::Cyan,
                MechType::Breacher,
                Hex::new(-1, 0),
                HexDir::East,
            ),
            Mech::new(
                MechId(2),
                Team::Amber,
                MechType::Breacher,
                Hex::new(1, 0),
                HexDir::West,
            ),
        ];
        let mut orders = TurnOrders::default();
        orders.set(MechId(1), MechOrder::move_to(Hex::ZERO));
        orders.set(MechId(2), MechOrder::move_to(Hex::ZERO));

        let (events, outcome) = resolve_turn(&mut board, &mut mechs, &orders);

        assert_eq!(outcome, MatchOutcome::Ongoing);
        assert_eq!(mechs[0].pos, Hex::new(-1, 0));
        assert_eq!(mechs[1].pos, Hex::new(1, 0));
        assert_eq!(mechs[0].hp, 4);
        assert_eq!(mechs[1].hp, 4);
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, SimEvent::MoveCollision { .. }))
                .count(),
            2
        );
    }

    #[test]
    fn rail_strider_recoil_hits_wall_behind_and_degrades_it() {
        let mut board = HexBoard::new_arena(3);
        board.set_tile(Hex::new(-1, 0), TileType::Wall);

        let mut mechs = vec![
            Mech::new(
                MechId(1),
                Team::Cyan,
                MechType::RailStrider,
                Hex::ZERO,
                HexDir::East,
            ),
            Mech::new(
                MechId(2),
                Team::Amber,
                MechType::Breacher,
                Hex::new(2, 0),
                HexDir::West,
            ),
        ];
        let mut orders = TurnOrders::default();
        orders.set(MechId(1), MechOrder::fire(HexDir::East));

        let (_events, outcome) = resolve_turn(&mut board, &mut mechs, &orders);

        assert_eq!(outcome, MatchOutcome::Ongoing);
        // Shooter recoiled into wall at (-1, 0): stays at ZERO, takes 1 dmg, wall cracks
        assert_eq!(mechs[0].pos, Hex::ZERO);
        assert_eq!(mechs[0].hp, mechs[0].max_hp - 1);
        assert_eq!(board.get_tile(Hex::new(-1, 0)), Some(TileType::CrackedWall));
        // Target took 2 dmg and was pushed east to (3, 0)
        assert_eq!(mechs[1].pos, Hex::new(3, 0));
        assert_eq!(mechs[1].hp, mechs[1].max_hp - 2);
    }

    #[test]
    fn knockback_into_pit_destroys_mech_instantly() {
        let mut board = HexBoard::new_arena(3);
        board.set_tile(Hex::new(2, 0), TileType::Pit);

        let mut mechs = vec![
            Mech::new(
                MechId(1),
                Team::Cyan,
                MechType::RailStrider,
                Hex::ZERO,
                HexDir::East,
            ),
            Mech::new(
                MechId(2),
                Team::Amber,
                MechType::Breacher,
                Hex::new(1, 0),
                HexDir::West,
            ),
        ];
        let mut orders = TurnOrders::default();
        orders.set(MechId(1), MechOrder::fire(HexDir::East));

        let (events, outcome) = resolve_turn(&mut board, &mut mechs, &orders);

        assert_eq!(mechs[1].hp, 0);
        assert!(!mechs[1].is_alive());
        assert_eq!(outcome, MatchOutcome::Winner(Team::Cyan));
        assert!(events.iter().any(|e| matches!(
            e,
            SimEvent::MechDestroyed {
                mech: MechId(2),
                fell_in_pit: true,
                ..
            }
        )));
    }

    #[test]
    fn fuel_cell_chain_reaction_triggers_adjacent_cell() {
        let mut board = HexBoard::new_arena(3);
        board.set_tile(Hex::new(1, 0), TileType::FuelCell);
        board.set_tile(Hex::new(2, 0), TileType::FuelCell);

        let mut mechs = vec![
            Mech::new(
                MechId(1),
                Team::Cyan,
                MechType::RailStrider,
                Hex::new(-1, 0),
                HexDir::East,
            ),
            Mech::new(
                MechId(2),
                Team::Amber,
                MechType::Prism,
                Hex::new(3, 0),
                HexDir::West,
            ),
        ];
        let mut orders = TurnOrders::default();
        orders.set(MechId(1), MechOrder::fire(HexDir::East));

        let (events, _outcome) = resolve_turn(&mut board, &mut mechs, &orders);

        // Both fuel cells should have exploded and become floor
        assert_eq!(board.get_tile(Hex::new(1, 0)), Some(TileType::Floor));
        assert_eq!(board.get_tile(Hex::new(2, 0)), Some(TileType::Floor));
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, SimEvent::FuelCellExploded { .. }))
                .count(),
            2
        );
        // Amber Prism at (3, 0) took 2 dmg from the adjacent second fuel cell (and hit arena edge)
        assert!(mechs[1].hp < mechs[1].max_hp);
    }

    fn mech(id: u32, team: Team, mech_type: MechType, pos: Hex) -> Mech {
        Mech::new(MechId(id), team, mech_type, pos, HexDir::East)
    }

    fn fire(id: u32, dir: HexDir) -> TurnOrders {
        let mut orders = TurnOrders::default();
        orders.set(MechId(id), MechOrder::fire(dir));
        orders
    }

    #[test]
    fn swapping_mechs_both_stay_and_take_bump_damage() {
        let mut board = HexBoard::new_arena(3);
        let (a, b) = (Hex::ZERO, Hex::new(1, 0));
        let mut mechs = vec![
            mech(1, Team::Cyan, MechType::Breacher, a),
            mech(2, Team::Amber, MechType::Breacher, b),
        ];
        let mut orders = TurnOrders::default();
        orders.set(MechId(1), MechOrder::move_to(b));
        orders.set(MechId(2), MechOrder::move_to(a));

        resolve_turn(&mut board, &mut mechs, &orders);

        assert_eq!((mechs[0].pos, mechs[1].pos), (a, b));
        assert_eq!((mechs[0].hp, mechs[1].hp), (4, 4));
    }

    #[test]
    fn prism_pierces_every_mech_in_line_without_knockback() {
        let mut board = HexBoard::new_arena(3);
        let (near, far) = (Hex::new(-1, 0), Hex::new(1, 0));
        let mut mechs = vec![
            mech(1, Team::Cyan, MechType::Prism, Hex::new(-3, 0)),
            mech(2, Team::Amber, MechType::Breacher, near),
            mech(3, Team::Amber, MechType::Breacher, far),
        ];

        let (events, _) = resolve_turn(&mut board, &mut mechs, &fire(1, HexDir::East));

        assert_eq!((mechs[1].hp, mechs[2].hp), (4, 4));
        assert_eq!((mechs[1].pos, mechs[2].pos), (near, far));
        // The shot must be animated before the damage it causes.
        assert!(matches!(events[0], SimEvent::BeamFired { .. }));
    }

    #[test]
    fn prism_reflects_once_off_a_wall_and_hits_around_the_corner() {
        let mut board = HexBoard::new_arena(3);
        board.set_tile(Hex::new(1, 0), TileType::Wall);
        // A second wall stops the reflected beam instead of bending it again.
        board.set_tile(Hex::new(0, 3), TileType::Wall);
        let mut mechs = vec![
            mech(1, Team::Cyan, MechType::Prism, Hex::new(-2, 0)),
            mech(2, Team::Amber, MechType::Breacher, Hex::new(0, 2)),
        ];

        let (events, _) = resolve_turn(&mut board, &mut mechs, &fire(1, HexDir::East));

        assert_eq!(mechs[1].hp, 4);
        assert_eq!(mechs[1].pos, Hex::new(0, 2));
        let expected = [(-1, 0), (0, 0), (0, 1), (0, 2), (0, 3)].map(|(q, r)| Hex::new(q, r));
        assert!(
            matches!(&events[0], SimEvent::BeamFired { path, .. } if path.as_slice() == expected)
        );
    }

    #[test]
    fn breacher_destroys_an_intact_wall_in_one_shot() {
        let mut board = HexBoard::new_arena(3);
        let wall = Hex::new(2, 0);
        board.set_tile(wall, TileType::Wall);
        let mut mechs = vec![mech(1, Team::Cyan, MechType::Breacher, Hex::ZERO)];

        resolve_turn(&mut board, &mut mechs, &fire(1, HexDir::East));

        assert_eq!(board.get_tile(wall), Some(TileType::Floor));
        assert_eq!(mechs[0].pos, Hex::ZERO);
    }

    #[test]
    fn breacher_knocks_a_mech_into_another_and_both_take_collision_damage() {
        let mut board = HexBoard::new_arena(3);
        let mut mechs = vec![
            mech(1, Team::Cyan, MechType::Breacher, Hex::new(-2, 0)),
            mech(2, Team::Amber, MechType::Breacher, Hex::new(-1, 0)),
            mech(3, Team::Amber, MechType::Breacher, Hex::new(1, 0)),
        ];

        resolve_turn(&mut board, &mut mechs, &fire(1, HexDir::East));

        // Pushed one hex, then stopped by the other mech: 2 weapon + 1 collision damage.
        assert_eq!((mechs[1].pos, mechs[1].hp), (Hex::ZERO, 2));
        assert_eq!((mechs[2].pos, mechs[2].hp), (Hex::new(1, 0), 4));
    }

    #[test]
    fn projected_moves_follow_valid_orders_only() {
        let mut board = HexBoard::new_arena(3);
        board.set_tile(Hex::new(0, 1), TileType::Pit);
        board.set_tile(Hex::new(2, 0), TileType::Wall);
        let mechs = [
            mech(1, Team::Cyan, MechType::Prism, Hex::new(-1, 0)),
            mech(2, Team::Cyan, MechType::Prism, Hex::ZERO),
            mech(3, Team::Cyan, MechType::Prism, Hex::new(1, 0)),
        ];
        let mut orders = TurnOrders::default();
        orders.set(MechId(1), MechOrder::move_to(Hex::new(-2, 0)));
        orders.set(MechId(2), MechOrder::move_to(Hex::new(0, 1)));
        orders.set(MechId(3), MechOrder::move_to(Hex::new(2, 0)));

        let projected = project_moves(&board, &mechs, &orders);

        assert_eq!(projected[0].pos, Hex::new(-2, 0));
        assert!(!projected[1].is_alive(), "moved into a pit");
        assert_eq!(projected[2].pos, Hex::new(1, 0), "walls block movement");
    }

    #[test]
    fn bumps_cascade_to_every_mech_following_a_blocked_one() {
        let mut board = HexBoard::new_arena(3);
        // 1 follows 2, which follows 3. 3 and 4 collide over (1, 0).
        let starts = [(-2, 0), (-1, 0), (0, 0), (2, 0)].map(|(q, r)| Hex::new(q, r));
        let mut mechs = vec![
            mech(1, Team::Cyan, MechType::Breacher, starts[0]),
            mech(2, Team::Cyan, MechType::Breacher, starts[1]),
            mech(3, Team::Cyan, MechType::Breacher, starts[2]),
            mech(4, Team::Amber, MechType::Breacher, starts[3]),
        ];
        let mut orders = TurnOrders::default();
        orders.set(MechId(1), MechOrder::move_to(starts[1]));
        orders.set(MechId(2), MechOrder::move_to(starts[2]));
        orders.set(MechId(3), MechOrder::move_to(Hex::new(1, 0)));
        orders.set(MechId(4), MechOrder::move_to(Hex::new(1, 0)));

        resolve_turn(&mut board, &mut mechs, &orders);

        for (mech, start) in mechs.iter().zip(starts) {
            assert_eq!((mech.pos, mech.hp), (start, 4));
        }
    }

    #[test]
    fn mechs_can_follow_each_other_when_the_way_is_clear() {
        let mut board = HexBoard::new_arena(3);
        let mut mechs = vec![
            mech(1, Team::Cyan, MechType::Breacher, Hex::new(-1, 0)),
            mech(2, Team::Cyan, MechType::Breacher, Hex::ZERO),
        ];
        let mut orders = TurnOrders::default();
        orders.set(MechId(1), MechOrder::move_to(Hex::ZERO));
        orders.set(MechId(2), MechOrder::move_to(Hex::new(1, 0)));

        resolve_turn(&mut board, &mut mechs, &orders);

        assert_eq!((mechs[0].pos, mechs[0].hp), (Hex::ZERO, 5));
        assert_eq!((mechs[1].pos, mechs[1].hp), (Hex::new(1, 0), 5));
    }

    #[test]
    fn destroying_the_last_mechs_of_both_teams_is_a_draw() {
        let mut board = HexBoard::new_arena(3);
        board.set_tile(Hex::ZERO, TileType::FuelCell);
        let mut mechs = vec![
            mech(1, Team::Cyan, MechType::Prism, Hex::new(-1, 0)),
            mech(2, Team::Amber, MechType::Prism, Hex::new(1, 0)),
        ];
        for mech in &mut mechs {
            mech.hp = 2;
        }

        let (_, outcome) = resolve_turn(&mut board, &mut mechs, &fire(1, HexDir::East));

        assert_eq!((mechs[0].hp, mechs[1].hp), (0, 0));
        assert_eq!(outcome, MatchOutcome::Draw);
    }

    #[test]
    fn knockback_into_a_fuel_cell_sets_it_off() {
        let mut board = HexBoard::new_arena(3);
        let cell = Hex::new(1, 0);
        board.set_tile(cell, TileType::FuelCell);
        let mut mechs = vec![
            mech(1, Team::Cyan, MechType::RailStrider, Hex::new(-2, 0)),
            mech(2, Team::Amber, MechType::Breacher, Hex::ZERO),
        ];
        mechs[1].hp = 10;

        resolve_turn(&mut board, &mut mechs, &fire(1, HexDir::East));

        assert_eq!(board.get_tile(cell), Some(TileType::Floor));
        // 2 weapon + 1 collision + 2 explosion damage, then blown back the way it came.
        assert_eq!((mechs[1].hp, mechs[1].pos), (5, Hex::new(-1, 0)));
    }

    #[test]
    fn knockback_against_the_arena_edge_hurts_and_stops() {
        let mut board = HexBoard::new_arena(3);
        let edge = Hex::new(3, 0);
        let mut mechs = vec![
            mech(1, Team::Cyan, MechType::Breacher, Hex::new(2, 0)),
            mech(2, Team::Amber, MechType::Breacher, edge),
        ];

        resolve_turn(&mut board, &mut mechs, &fire(1, HexDir::East));

        // Even a two-hex push hits the edge only once: 2 weapon + 1 collision damage.
        assert_eq!((mechs[1].hp, mechs[1].pos), (2, edge));
    }

    #[test]
    fn a_mech_destroyed_before_its_turn_does_not_fire() {
        let mut board = HexBoard::new_arena(3);
        let mut mechs = vec![
            mech(1, Team::Cyan, MechType::Breacher, Hex::ZERO),
            mech(2, Team::Amber, MechType::Breacher, Hex::new(1, 0)),
        ];
        mechs[1].hp = 2;
        let mut orders = fire(1, HexDir::East);
        orders.set(MechId(2), MechOrder::fire(HexDir::West));

        let (events, _) = resolve_turn(&mut board, &mut mechs, &orders);

        let shooters: Vec<MechId> = events
            .iter()
            .filter_map(|event| match event {
                SimEvent::BeamFired { shooter, .. } => Some(*shooter),
                _ => None,
            })
            .collect();
        assert_eq!(shooters, [MechId(1)]);
        assert_eq!(mechs[0].hp, mechs[0].max_hp);
    }

    /// Fires a Rail-Strider at (0, 0) east into the open, so that it recoils into (-1, 0).
    fn recoil_into(tile: TileType, others: Vec<Mech>) -> (HexBoard, Vec<Mech>) {
        let mut board = HexBoard::new_arena(3);
        board.set_tile(Hex::new(-1, 0), tile);
        let mut mechs = vec![mech(1, Team::Cyan, MechType::RailStrider, Hex::ZERO)];
        mechs.extend(others);
        resolve_turn(&mut board, &mut mechs, &fire(1, HexDir::East));
        (board, mechs)
    }

    #[test]
    fn recoil_into_a_pit_destroys_the_shooter() {
        let (_, mechs) = recoil_into(TileType::Pit, vec![]);
        assert_eq!((mechs[0].hp, mechs[0].pos), (0, Hex::new(-1, 0)));
    }

    #[test]
    fn recoil_into_a_fuel_cell_sets_it_off() {
        let (board, mechs) = recoil_into(TileType::FuelCell, vec![]);
        assert_eq!(board.get_tile(Hex::new(-1, 0)), Some(TileType::Floor));
        // 1 collision + 2 explosion damage, then blown forward.
        assert_eq!((mechs[0].hp, mechs[0].pos), (1, Hex::new(1, 0)));
    }

    #[test]
    fn recoil_into_a_mech_hurts_both() {
        let behind = Hex::new(-1, 0);
        let other = mech(2, Team::Cyan, MechType::Breacher, behind);
        let (_, mechs) = recoil_into(TileType::Floor, vec![other]);
        assert_eq!((mechs[0].hp, mechs[0].pos), (3, Hex::ZERO));
        assert_eq!((mechs[1].hp, mechs[1].pos), (4, behind));
    }

    #[test]
    fn three_mechs_can_trade_places_in_a_circle() {
        let mut board = HexBoard::new_arena(3);
        let corners = [(0, 0), (1, 0), (0, 1)].map(|(q, r)| Hex::new(q, r));
        let mut mechs: Vec<Mech> = (1..)
            .zip(corners)
            .map(|(id, pos)| mech(id, Team::Cyan, MechType::Breacher, pos))
            .collect();
        let mut orders = TurnOrders::default();
        orders.set(MechId(1), MechOrder::move_to(corners[1]));
        orders.set(MechId(2), MechOrder::move_to(corners[2]));
        orders.set(MechId(3), MechOrder::move_to(corners[0]));

        resolve_turn(&mut board, &mut mechs, &orders);

        let positions: Vec<Hex> = mechs.iter().map(|m| m.pos).collect();
        assert_eq!(positions, [corners[1], corners[2], corners[0]]);
        assert!(mechs.iter().all(|m| m.hp == m.max_hp));
    }

    #[test]
    fn bumping_a_mech_that_holds_only_hurts_the_mover() {
        let mut board = HexBoard::new_arena(3);
        let (from, to) = (Hex::ZERO, Hex::new(1, 0));
        let mut mechs = vec![
            mech(1, Team::Cyan, MechType::Breacher, from),
            mech(2, Team::Amber, MechType::Breacher, to),
        ];
        let mut orders = TurnOrders::default();
        orders.set(MechId(1), MechOrder::move_to(to));

        resolve_turn(&mut board, &mut mechs, &orders);

        assert_eq!((mechs[0].hp, mechs[0].pos), (4, from));
        assert_eq!((mechs[1].hp, mechs[1].pos), (5, to));
    }

    fn prism_path(board: &HexBoard, q: i32, r: i32) -> Vec<(i32, i32)> {
        trace_beam(board, &[], MechType::Prism, Hex::new(q, r), HexDir::East)
            .into_iter()
            .map(|hex| (hex.q, hex.r))
            .collect()
    }

    #[test]
    fn prism_reflects_off_a_cracked_wall_without_damaging_it() {
        let mut board = HexBoard::new_arena(3);
        let wall = Hex::new(1, 0);
        board.set_tile(wall, TileType::CrackedWall);
        assert_eq!(prism_path(&board, -1, 0), [(0, 0), (0, 1), (0, 2), (0, 3)]);

        let mut mechs = vec![mech(1, Team::Cyan, MechType::Prism, Hex::new(-1, 0))];
        resolve_turn(&mut board, &mut mechs, &fire(1, HexDir::East));
        assert_eq!(board.get_tile(wall), Some(TileType::CrackedWall));
    }

    #[test]
    fn a_reflected_prism_beam_sets_off_fuel_cells() {
        let mut board = HexBoard::new_arena(3);
        let cell = Hex::new(0, 2);
        board.set_tile(Hex::new(1, 0), TileType::Wall);
        board.set_tile(cell, TileType::FuelCell);
        assert_eq!(prism_path(&board, -1, 0), [(0, 0), (0, 1), (0, 2)]);

        let mut mechs = vec![mech(1, Team::Cyan, MechType::Prism, Hex::new(-1, 0))];
        resolve_turn(&mut board, &mut mechs, &fire(1, HexDir::East));
        assert_eq!(board.get_tile(cell), Some(TileType::Floor));
    }

    #[test]
    fn prism_does_not_reflect_off_the_arena_edge() {
        let board = HexBoard::new_arena(3);
        assert_eq!(prism_path(&board, 1, 0), [(2, 0), (3, 0)]);
    }
}
