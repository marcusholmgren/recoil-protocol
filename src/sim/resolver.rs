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
        let valid = raw_target != m.pos
            && m.pos.distance(raw_target) == 1
            && board.in_bounds(raw_target)
            && matches!(
                board.get_tile(raw_target),
                Some(TileType::Floor | TileType::Pit)
            );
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
    let mut path = Vec::new();
    let mut cursor = start;

    loop {
        cursor = cursor.neighbor(dir);
        if !board.in_bounds(cursor) {
            break;
        }
        path.push(cursor);

        if let Some(target_idx) = find_alive_at(mechs, cursor) {
            let target_id = mechs[target_idx].id;
            events.push(SimEvent::BeamFired {
                shooter: shooter_id,
                mech_type: MechType::RailStrider,
                path,
            });
            apply_damage(&mut mechs[target_idx], 2, false, events);
            push_mech(board, mechs, target_id, dir, 1, events, fuel_queue);
            // Recoil pushes shooter 1 hex opposite
            push_mech(
                board,
                mechs,
                shooter_id,
                dir.opposite(),
                1,
                events,
                fuel_queue,
            );
            return;
        }

        match board.get_tile(cursor) {
            Some(TileType::Wall | TileType::CrackedWall) => {
                events.push(SimEvent::BeamFired {
                    shooter: shooter_id,
                    mech_type: MechType::RailStrider,
                    path,
                });
                degrade_wall(board, cursor, false, events);
                push_mech(
                    board,
                    mechs,
                    shooter_id,
                    dir.opposite(),
                    1,
                    events,
                    fuel_queue,
                );
                return;
            }
            Some(TileType::FuelCell) => {
                events.push(SimEvent::BeamFired {
                    shooter: shooter_id,
                    mech_type: MechType::RailStrider,
                    path,
                });
                fuel_queue.push_back(cursor);
                push_mech(
                    board,
                    mechs,
                    shooter_id,
                    dir.opposite(),
                    1,
                    events,
                    fuel_queue,
                );
                return;
            }
            _ => {}
        }
    }

    events.push(SimEvent::BeamFired {
        shooter: shooter_id,
        mech_type: MechType::RailStrider,
        path,
    });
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
    let mut path = Vec::new();
    let mut cursor = start;

    for _ in 0..2 {
        cursor = cursor.neighbor(dir);
        if !board.in_bounds(cursor) {
            break;
        }
        path.push(cursor);

        if let Some(target_idx) = find_alive_at(mechs, cursor) {
            let target_id = mechs[target_idx].id;
            events.push(SimEvent::BeamFired {
                shooter: shooter_id,
                mech_type: MechType::Breacher,
                path,
            });
            apply_damage(&mut mechs[target_idx], 2, false, events);
            push_mech(board, mechs, target_id, dir, 2, events, fuel_queue);
            return;
        }

        match board.get_tile(cursor) {
            Some(TileType::Wall | TileType::CrackedWall) => {
                events.push(SimEvent::BeamFired {
                    shooter: shooter_id,
                    mech_type: MechType::Breacher,
                    path,
                });
                degrade_wall(board, cursor, true, events);
                return;
            }
            Some(TileType::FuelCell) => {
                events.push(SimEvent::BeamFired {
                    shooter: shooter_id,
                    mech_type: MechType::Breacher,
                    path,
                });
                fuel_queue.push_back(cursor);
                return;
            }
            _ => {}
        }
    }

    events.push(SimEvent::BeamFired {
        shooter: shooter_id,
        mech_type: MechType::Breacher,
        path,
    });
}

fn resolve_prism(
    board: &mut HexBoard,
    mechs: &mut [Mech],
    shooter_id: MechId,
    start: Hex,
    initial_dir: HexDir,
    events: &mut Vec<SimEvent>,
    fuel_queue: &mut VecDeque<Hex>,
) {
    let mut path = Vec::new();
    let mut cursor = start;
    let mut dir = initial_dir;
    let mut reflected = false;

    for _ in 0..16 {
        let next = cursor.neighbor(dir);
        if !board.in_bounds(next) {
            break;
        }

        match board.get_tile(next) {
            Some(TileType::Wall | TileType::CrackedWall) => {
                if reflected {
                    path.push(next);
                    break;
                }
                reflected = true;
                dir = dir.reflect_clockwise();
                continue;
            }
            Some(TileType::FuelCell) => {
                path.push(next);
                fuel_queue.push_back(next);
                break;
            }
            _ => {}
        }

        cursor = next;
        path.push(cursor);

        if let Some(target_idx) = find_alive_at(mechs, cursor) {
            apply_damage(&mut mechs[target_idx], 1, false, events);
        }
    }

    events.push(SimEvent::BeamFired {
        shooter: shooter_id,
        mech_type: MechType::Prism,
        path,
    });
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
}
