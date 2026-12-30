//! Deterministic computer opponent.
//!
//! Tries out orders on copies of the match with [`resolve_turn`], so it always plays by the
//! real rules. It improves one mech's order at a time instead of trying every combination,
//! which keeps a turn to a few hundred simulations.

use std::collections::{BTreeMap, BTreeSet};

use crate::sim::board::{HexBoard, TileType};
use crate::sim::hex::{Hex, HexDir};
use crate::sim::mech::{Mech, Team};
use crate::sim::orders::{ActionOrder, MechOrder, TurnOrders};
use crate::sim::resolver::{MatchOutcome, is_valid_move, resolve_turn};

/// Rounds of improving every mech's order. Later rounds let mechs react to each other's plans.
const MAX_ROUNDS: usize = 3;

const WIN: i32 = 100_000;
const KILL: i32 = 300;
const DAMAGE: i32 = 100;
/// Losing a mech or HP weighs slightly more than taking it, so even trades are declined.
const LOSS: i32 = 360;
const DAMAGE_TAKEN: i32 = 120;
/// Position only decides between plans that are otherwise equal.
const DISTANCE_TO_CENTER: i32 = 2;
const DISTANCE_TO_ENEMY: i32 = 3;
/// Distance assumed when pits cut a mech off from every enemy.
const UNREACHABLE: u32 = 30;

/// Orders for every living mech of `ai_team`.
///
/// Plans are secret, so the AI cannot see the opponent's orders. It plans as if they hold still.
pub fn generate_ai_orders(board: &HexBoard, mechs: &[Mech], ai_team: Team) -> TurnOrders {
    let own: Vec<&Mech> = living(mechs, ai_team).collect();

    // Mechs without an order hold, which covers the opponent's.
    let mut orders = TurnOrders::default();
    for mech in &own {
        orders.set(mech.id, MechOrder::hold());
    }

    let mut approaches = Approaches::default();
    let mut best_score = score(board, mechs, ai_team, &orders, &mut approaches);
    for _ in 0..MAX_ROUNDS {
        let mut improved = false;
        for mech in &own {
            let mut best_order = orders.get(mech.id);
            for candidate in candidates(board, mech) {
                orders.set(mech.id, candidate);
                let candidate_score = score(board, mechs, ai_team, &orders, &mut approaches);
                // Ties keep the earlier candidate, which is the simpler one.
                if candidate_score > best_score {
                    best_score = candidate_score;
                    best_order = candidate;
                    improved = true;
                }
            }
            orders.set(mech.id, best_order);
        }
        if !improved {
            break;
        }
    }
    orders
}

/// Every order the mech could be given, simplest first. At most 49.
fn candidates(board: &HexBoard, mech: &Mech) -> Vec<MechOrder> {
    let moves: Vec<Hex> = mech
        .pos
        .neighbors()
        .into_iter()
        .filter(|&to| is_valid_move(board, mech.pos, to))
        .collect();

    let mut orders = vec![MechOrder::hold()];
    orders.extend(moves.iter().map(|&to| MechOrder {
        move_to: Some(to),
        action: ActionOrder::None,
    }));
    for move_to in std::iter::once(None).chain(moves.into_iter().map(Some)) {
        orders.extend(HexDir::ALL.map(|dir| MechOrder {
            move_to,
            action: ActionOrder::Fire(dir),
        }));
    }
    orders
}

/// How good the match looks for `ai_team` after a turn with these orders.
fn score(
    board: &HexBoard,
    mechs: &[Mech],
    ai_team: Team,
    orders: &TurnOrders,
    approaches: &mut Approaches,
) -> i32 {
    let mut board_after = board.clone();
    let mut mechs_after = mechs.to_vec();
    let (_, outcome) = resolve_turn(&mut board_after, &mut mechs_after, orders);

    let mut total = match outcome {
        MatchOutcome::Winner(team) if team == ai_team => WIN,
        MatchOutcome::Winner(_) => -WIN,
        // A draw is worse than playing on, but better than losing.
        MatchOutcome::Draw => -WIN / 2,
        MatchOutcome::Ongoing => 0,
    };

    for (before, after) in mechs.iter().zip(&mechs_after) {
        let damage = before.hp - after.hp;
        let died = i32::from(before.is_alive() && !after.is_alive());
        total += if before.team == ai_team {
            -(damage * DAMAGE_TAKEN + died * LOSS)
        } else {
            damage * DAMAGE + died * KILL
        };
    }

    let enemies: Vec<Hex> = mechs_after
        .iter()
        .filter(|m| m.team != ai_team && m.is_alive())
        .map(|m| m.pos)
        .collect();
    let approach = approaches.get(board_after, enemies);
    for mech in living(&mechs_after, ai_team) {
        let to_center = mech.pos.distance(Hex::ZERO);
        let to_enemy = approach.get(&mech.pos).copied().unwrap_or(UNREACHABLE);
        total -= to_center as i32 * DISTANCE_TO_CENTER;
        total -= to_enemy as i32 * DISTANCE_TO_ENEMY;
    }
    total
}

/// Results of [`distances_to`], which would otherwise take up most of the AI's time. Many
/// candidates leave the same board and enemy positions behind.
#[derive(Default)]
struct Approaches {
    known: Vec<(HexBoard, Vec<Hex>, BTreeMap<Hex, u32>)>,
}

impl Approaches {
    fn get(&mut self, board: HexBoard, enemies: Vec<Hex>) -> &BTreeMap<Hex, u32> {
        let index = self
            .known
            .iter()
            .position(|(b, e, _)| *e == enemies && *b == board)
            .unwrap_or_else(|| {
                let distances = distances_to(&board, &enemies);
                self.known.push((board, enemies, distances));
                self.known.len() - 1
            });
        &self.known[index].2
    }
}

/// Steps from each hex to the nearest of `targets`, going around pits.
///
/// Walls and fuel cells count as several steps. That makes it worthwhile to walk around them
/// or shoot them away; with straight-line distance, mechs would wait behind a wall forever.
fn distances_to(board: &HexBoard, targets: &[Hex]) -> BTreeMap<Hex, u32> {
    let mut distances = BTreeMap::new();
    let mut queue: BTreeSet<(u32, Hex)> = targets.iter().map(|&hex| (0, hex)).collect();

    // Dijkstra: the first time a hex leaves the queue, its distance is final.
    while let Some((distance, hex)) = queue.pop_first() {
        if distances.contains_key(&hex) {
            continue;
        }
        distances.insert(hex, distance);

        let steps = match board.get_tile(hex) {
            Some(TileType::Floor) => 1,
            Some(TileType::CrackedWall) => 2,
            Some(TileType::Wall | TileType::FuelCell) => 3,
            Some(TileType::Pit) | None => continue,
        };
        for neighbor in hex.neighbors() {
            if board.in_bounds(neighbor) && !distances.contains_key(&neighbor) {
                queue.insert((distance + steps, neighbor));
            }
        }
    }
    distances
}

fn living(mechs: &[Mech], team: Team) -> impl Iterator<Item = &Mech> {
    mechs.iter().filter(move |m| m.team == team && m.is_alive())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::board::ARENA_RADIUS;
    use crate::sim::mech::{MechId, MechType, starting_mechs};

    fn mech(id: u32, team: Team, mech_type: MechType, q: i32, r: i32) -> Mech {
        Mech::new(MechId(id), team, mech_type, Hex::new(q, r), HexDir::East)
    }

    /// Amber's orders if Cyan does nothing, and the mechs after that turn.
    fn play_amber(board: &HexBoard, mechs: &[Mech]) -> (TurnOrders, Vec<Mech>) {
        let orders = generate_ai_orders(board, mechs, Team::Amber);
        let mut after = mechs.to_vec();
        resolve_turn(&mut board.clone(), &mut after, &orders);
        (orders, after)
    }

    #[test]
    fn orders_are_valid_and_only_for_living_own_mechs() {
        let board = HexBoard::default_map();
        let mut mechs = starting_mechs();
        mechs[4].hp = 0;

        let orders = generate_ai_orders(&board, &mechs, Team::Amber);

        let ordered: Vec<MechId> = orders.orders.keys().copied().collect();
        assert_eq!(ordered, [MechId(3), MechId(5)]);
        for mech in [&mechs[3], &mechs[5]] {
            if let Some(to) = orders.get(mech.id).move_to {
                assert!(is_valid_move(&board, mech.pos, to));
            }
        }
    }

    #[test]
    fn identical_input_gives_identical_orders() {
        let board = HexBoard::default_map();
        let mechs = starting_mechs();

        let first = generate_ai_orders(&board, &mechs, Team::Amber);
        for _ in 0..5 {
            let again = generate_ai_orders(&board, &mechs, Team::Amber);
            assert_eq!(again.orders, first.orders);
        }
    }

    #[test]
    fn takes_a_damaging_shot() {
        let board = HexBoard::new_arena(4);
        let mechs = [
            mech(1, Team::Cyan, MechType::Breacher, -2, 0),
            mech(2, Team::Amber, MechType::RailStrider, 2, 0),
        ];
        let (_, after) = play_amber(&board, &mechs);
        assert!(after[0].hp < mechs[0].hp);
        assert_eq!(after[1].hp, mechs[1].hp);
    }

    #[test]
    fn prefers_knocking_an_enemy_into_a_pit_over_plain_damage() {
        let mut board = HexBoard::new_arena(4);
        board.set_tile(Hex::new(-2, 0), TileType::Pit);
        // The Breacher can shoot either mech, but only the second one stands by the pit.
        let mechs = [
            mech(1, Team::Cyan, MechType::Breacher, 1, 1),
            mech(2, Team::Cyan, MechType::Breacher, -1, 0),
            mech(3, Team::Amber, MechType::Breacher, 1, 0),
        ];
        let (_, after) = play_amber(&board, &mechs);
        assert!(!after[1].is_alive());
    }

    #[test]
    fn sets_off_a_fuel_cell_next_to_an_enemy() {
        let mut board = HexBoard::new_arena(4);
        board.set_tile(Hex::new(0, 0), TileType::FuelCell);
        // A wall shields the enemy from direct shots along the row.
        board.set_tile(Hex::new(-2, 0), TileType::Wall);
        let mechs = [
            mech(1, Team::Cyan, MechType::Breacher, -1, 0),
            mech(2, Team::Amber, MechType::RailStrider, 3, 0),
        ];
        let (_, after) = play_amber(&board, &mechs);
        assert!(after[0].hp < mechs[0].hp);
    }

    #[test]
    fn avoids_hitting_its_own_side() {
        let board = HexBoard::new_arena(4);
        // Shooting straight at the enemy would hit the Amber mech in between.
        let mechs = [
            mech(1, Team::Cyan, MechType::Breacher, -4, 0),
            mech(2, Team::Amber, MechType::Prism, 0, 0),
            mech(3, Team::Amber, MechType::RailStrider, 3, 0),
        ];
        let (_, after) = play_amber(&board, &mechs);
        assert_eq!((after[1].hp, after[2].hp), (mechs[1].hp, mechs[2].hp));
    }

    #[test]
    fn advances_when_there_is_nothing_to_shoot() {
        let mut board = HexBoard::new_arena(4);
        // Walled in, so no shot can reach the enemy this turn.
        for neighbor in Hex::new(-4, 0).neighbors() {
            board.set_tile(neighbor, TileType::Wall);
        }
        let mechs = [
            mech(1, Team::Cyan, MechType::Breacher, -4, 0),
            mech(2, Team::Amber, MechType::Breacher, 4, 0),
        ];
        let (_, after) = play_amber(&board, &mechs);
        assert!(after[1].pos.distance(Hex::ZERO) < 4);
        assert_eq!(after[1].hp, mechs[1].hp);
    }

    /// Whole matches against scrambled orders, which the AI cannot see.
    #[test]
    fn beats_an_opponent_who_plays_at_random() {
        let mut seed: u32 = 7;
        let mut random = |below: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as usize % below
        };

        let mut turns = Vec::new();
        for map in 0..10 {
            let mut board = HexBoard::generate_map(ARENA_RADIUS, map);
            let mut mechs = starting_mechs();
            let mut turn = 0;
            let outcome = loop {
                turn += 1;
                let mut orders = TurnOrders::default();
                for mech in living(&mechs, Team::Cyan) {
                    let options = candidates(&board, mech);
                    orders.set(mech.id, options[random(options.len())]);
                }
                let ai = generate_ai_orders(&board, &mechs, Team::Amber);
                orders.orders.extend(ai.orders);
                let (_, outcome) = resolve_turn(&mut board, &mut mechs, &orders);
                if outcome != MatchOutcome::Ongoing || turn == 60 {
                    break outcome;
                }
            };
            assert_eq!(
                outcome,
                MatchOutcome::Winner(Team::Amber),
                "map {map}, turn {turn}"
            );
            turns.push(turn);
        }
        println!("turns to win: {turns:?}");
    }

    /// Regression test: the AI used to wait behind walls when the opponent stood still.
    #[test]
    fn hunts_down_an_opponent_who_stops_moving() {
        let mut seed: u32 = 11;
        let mut random = |below: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as usize % below
        };

        for start in 0..20 {
            let mut board = HexBoard::generate_map(ARENA_RADIUS, start);
            let mut mechs = starting_mechs();
            // Cyan wanders for a while, more in later rounds, and then holds still.
            for turn in 0..60 {
                let mut orders = TurnOrders::default();
                for mech in living(&mechs, Team::Cyan).filter(|_| turn < start / 2) {
                    let to = mech.pos.neighbor(HexDir::ALL[random(6)]);
                    if board.get_tile(to) == Some(TileType::Floor) {
                        orders.set(mech.id, MechOrder::move_to(to));
                    }
                }
                let ai = generate_ai_orders(&board, &mechs, Team::Amber);
                orders.orders.extend(ai.orders);
                resolve_turn(&mut board, &mut mechs, &orders);
            }
            assert_eq!(living(&mechs, Team::Cyan).count(), 0, "start {start}");
        }
    }
}
