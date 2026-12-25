//! The board and its terrain.

use std::collections::BTreeMap;

use crate::sim::hex::Hex;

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

    /// Standard symmetrical starter map for Recoil Protocol.
    pub fn default_map() -> Self {
        let mut board = Self::new_arena(4);

        for wall in [
            Hex::new(0, 0),
            Hex::new(-2, 1),
            Hex::new(2, -1),
            Hex::new(-1, -2),
            Hex::new(1, 2),
        ] {
            board.set_tile(wall, TileType::Wall);
        }

        for pit in [
            Hex::new(-3, 2),
            Hex::new(3, -2),
            Hex::new(0, -3),
            Hex::new(0, 3),
        ] {
            board.set_tile(pit, TileType::Pit);
        }

        for cell in [
            Hex::new(-1, 0),
            Hex::new(1, 0),
            Hex::new(0, -1),
            Hex::new(0, 1),
        ] {
            board.set_tile(cell, TileType::FuelCell);
        }

        board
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
