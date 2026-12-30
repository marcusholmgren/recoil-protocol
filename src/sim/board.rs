//! The board and its terrain.

use std::collections::BTreeMap;

use crate::sim::{hex::Hex, mech::starting_mechs};

/// Radius of the arena that matches are played on.
pub const ARENA_RADIUS: i32 = 4;
/// Seed of [`HexBoard::default_map`].
pub const DEFAULT_SEED: u64 = 0;

/// How much terrain [`HexBoard::generate_map`] places. Tiles come in mirrored pairs, so an
/// odd count puts one tile in the center.
#[derive(Debug, Clone, Copy)]
struct MapGenConfig {
    walls: usize,
    pits: usize,
    fuel_cells: usize,
    /// Smallest distance between two pits. At 2, they never touch.
    pit_spacing: u32,
}

impl Default for MapGenConfig {
    fn default() -> Self {
        Self {
            // Odd, so a wall in the center blocks the row between the two Rail-Striders.
            walls: 5,
            pits: 4,
            fuel_cells: 4,
            pit_spacing: 2,
        }
    }
}

/// The starting hexes of both teams and everything next to them.
fn spawn_zone() -> Vec<Hex> {
    starting_mechs()
        .iter()
        .flat_map(|mech| mech.pos.neighbors().into_iter().chain([mech.pos]))
        .collect()
}

/// A tiny seeded random number generator. Even seeds in a row give unrelated sequences.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Fisher-Yates.
    fn shuffle<T>(&mut self, items: &mut [T]) {
        for last in (1..items.len()).rev() {
            // Reduced as `u64`, so 32-bit WASM gets the same result as native builds.
            let other = self.next() % (last as u64 + 1);
            items.swap(last, other as usize);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileType {
    Floor,
    Wall,
    CrackedWall,
    Pit,
    FuelCell,
}

impl TileType {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Floor => "Floor",
            Self::Wall => "Wall",
            Self::CrackedWall => "Cracked Wall",
            Self::Pit => "Pit",
            Self::FuelCell => "Fuel Cell",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HexBoard {
    pub radius: i32,
    tiles: BTreeMap<Hex, TileType>,
}

impl HexBoard {
    /// Creates a hexagonal arena of the given radius (radius 4 ≈ 9x9 span, 61 tiles).
    pub fn new_arena(radius: i32) -> Self {
        let mut tiles = BTreeMap::new();
        for q in -radius..=radius {
            let r1 = (-radius).max(-q - radius);
            let r2 = radius.min(-q + radius);
            for r in r1..=r2 {
                tiles.insert(Hex::new(q, r), TileType::Floor);
            }
        }
        Self { radius, tiles }
    }

    /// The map behind the main menu, and a fixed one for tests.
    pub fn default_map() -> Self {
        Self::generate_map(ARENA_RADIUS, DEFAULT_SEED)
    }

    /// Scatters pits, walls and fuel cells. The same radius and seed always give the same map.
    pub fn generate_map(radius: i32, seed: u64) -> Self {
        Self::generate(radius, seed, MapGenConfig::default(), &spawn_zone())
    }

    /// Terrain is mirrored through the center, like the squads, so neither side gets the better
    /// half. The rim and `reserved_hexes` stay floor. As the rim is one connected ring, and the
    /// squads start on it, terrain can never cut them off from each other.
    ///
    /// Places fewer tiles than `config` asks for if the arena is too small for them.
    fn generate(radius: i32, seed: u64, config: MapGenConfig, reserved_hexes: &[Hex]) -> Self {
        let mut board = Self::new_arena(radius);
        let is_free = |hex: Hex| {
            i64::from(hex.distance(Hex::ZERO)) < i64::from(radius)
                && !reserved_hexes.contains(&hex)
                && !reserved_hexes.contains(&-hex)
        };

        // One hex of each mirrored pair. The center is its own mirror image.
        let mut pairs: Vec<Hex> = board
            .tiles
            .keys()
            .copied()
            .filter(|&hex| hex > -hex && is_free(hex))
            .collect();
        SplitMix64(seed).shuffle(&mut pairs);
        let mut center_is_free = is_free(Hex::ZERO);

        // Pits go first because their spacing makes them the hardest to fit.
        for (tile, count) in [
            (TileType::Pit, config.pits),
            (TileType::Wall, config.walls),
            (TileType::FuelCell, config.fuel_cells),
        ] {
            // An odd tile out can only go in the center without breaking the symmetry.
            if count % 2 == 1 && center_is_free {
                center_is_free = false;
                board.set_tile(Hex::ZERO, tile);
            }
            let mut pairs_left = count / 2;
            pairs.retain(|&hex| {
                let fits = pairs_left > 0
                    && (tile != TileType::Pit || board.is_clear_of_pits(hex, config.pit_spacing));
                if fits {
                    pairs_left -= 1;
                    board.set_tile(hex, tile);
                    board.set_tile(-hex, tile);
                }
                !fits
            });
        }
        board
    }

    /// Whether pits at `hex` and its mirror image would be at least `spacing` away from each
    /// other and from every other pit.
    fn is_clear_of_pits(&self, hex: Hex, spacing: u32) -> bool {
        hex.distance(-hex) >= spacing
            && self
                .iter()
                .filter(|&(_, &tile)| tile == TileType::Pit)
                .all(|(&pit, _)| pit.distance(hex) >= spacing)
    }

    pub fn in_bounds(&self, hex: Hex) -> bool {
        self.tiles.contains_key(&hex)
    }

    pub fn get_tile(&self, hex: Hex) -> Option<TileType> {
        self.tiles.get(&hex).copied()
    }

    pub fn set_tile(&mut self, hex: Hex, tile: TileType) -> bool {
        if let Some(current) = self.tiles.get_mut(&hex) {
            *current = tile;
            true
        } else {
            false
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Hex, &TileType)> {
        self.tiles.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEEDS: std::ops::Range<u64> = 0..500;

    fn maps() -> impl Iterator<Item = (u64, HexBoard)> {
        SEEDS.map(|seed| (seed, HexBoard::generate_map(ARENA_RADIUS, seed)))
    }

    fn hexes_of(board: &HexBoard, wanted: TileType) -> Vec<Hex> {
        board
            .iter()
            .filter(|&(_, &tile)| tile == wanted)
            .map(|(&hex, _)| hex)
            .collect()
    }

    #[test]
    fn the_outer_rim_is_always_floor() {
        for radius in 0..=7 {
            for seed in SEEDS {
                let board = HexBoard::generate_map(radius, seed);
                for (&hex, &tile) in board.iter() {
                    if hex.distance(Hex::ZERO) == radius as u32 {
                        assert_eq!(tile, TileType::Floor, "{hex:?}, {radius}, seed {seed}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_seed_always_gives_the_same_map() {
        for (seed, board) in maps() {
            assert_eq!(board, HexBoard::generate_map(ARENA_RADIUS, seed));
        }
    }

    #[test]
    fn different_seeds_give_different_maps() {
        let mut distinct: Vec<HexBoard> = Vec::new();
        for (_, board) in maps().take(100) {
            if !distinct.contains(&board) {
                distinct.push(board);
            }
        }
        assert!(distinct.len() > 95, "only {} of 100", distinct.len());
    }

    /// Stricter than two open neighbors per mech: all of them are floor.
    #[test]
    fn spawns_and_their_neighbors_are_always_floor() {
        for (seed, board) in maps() {
            for mech in starting_mechs() {
                assert_eq!(board.get_tile(mech.pos), Some(TileType::Floor));
                let around = mech.pos.neighbors().map(|hex| board.get_tile(hex));
                let on_board = around.iter().flatten().count();
                let floor = around.iter().flatten().filter(|&&t| t == TileType::Floor);
                assert!(on_board >= 2);
                assert_eq!(floor.count(), on_board, "{:?}, seed {seed}", mech.pos);
            }
        }
    }

    #[test]
    fn pits_keep_their_distance() {
        let spacing = MapGenConfig::default().pit_spacing;
        for (seed, board) in maps() {
            let pits = hexes_of(&board, TileType::Pit);
            for (i, a) in pits.iter().enumerate() {
                for b in &pits[i + 1..] {
                    assert!(a.distance(*b) >= spacing, "{a:?}, {b:?}, seed {seed}");
                }
            }
        }
    }

    #[test]
    fn every_map_is_symmetrical_and_has_all_its_terrain() {
        let config = MapGenConfig::default();
        for (seed, board) in maps() {
            for (&hex, &tile) in board.iter() {
                assert_eq!(board.get_tile(-hex), Some(tile), "{hex:?}, seed {seed}");
            }
            for (tile, count) in [
                (TileType::Wall, config.walls),
                (TileType::Pit, config.pits),
                (TileType::FuelCell, config.fuel_cells),
            ] {
                assert_eq!(hexes_of(&board, tile).len(), count, "{tile:?}, seed {seed}");
            }
        }
    }
}
