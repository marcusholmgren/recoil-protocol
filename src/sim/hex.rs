//! Axial hex coordinates.
//!
//! TODO(milestone 2): directions, neighbors, lines and line of sight.
use std::ops::{Add, Neg};

/// Axial hex coordinate (q, r) with implicit s = -q - r.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Hex {
    pub q: i32,
    pub r: i32,
}

impl Hex {
    pub const ZERO: Self = Self { q: 0, r: 0 };

    pub const fn new(q: i32, r: i32) -> Self {
        Self { q, r }
    }

    pub const fn s(self) -> i32 {
        -self.q - self.r
    }

    pub fn distance(self, other: Self) -> u32 {
        let dq = (self.q - other.q).abs();
        let dr = (self.r - other.r).abs();
        let ds = (self.s() - other.s()).abs();
        ((dq + dr + ds) / 2) as u32
    }

    pub fn neighbor(self, dir: HexDir) -> Self {
        self + dir.unit()
    }

    pub fn neighbors(self) -> [Self; 6] {
        HexDir::ALL.map(|d| self.neighbor(d))
    }

    /// Returns the unit direction if `target` lies on one of the 6 exact axial lines.
    pub fn direction_to(self, target: Self) -> Option<HexDir> {
        let dq = target.q - self.q;
        let dr = target.r - self.r;
        let ds = target.s() - self.s();

        if dq == 0 && dr == 0 {
            return None;
        }
        if dr == 0 {
            return Some(if dq > 0 { HexDir::East } else { HexDir::West });
        }
        if dq == 0 {
            return Some(if dr > 0 {
                HexDir::SouthEast
            } else {
                HexDir::NorthWest
            });
        }
        if ds == 0 {
            return Some(if dq > 0 {
                HexDir::NorthEast
            } else {
                HexDir::SouthWest
            });
        }
        None
    }
}

impl Add for Hex {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self::new(self.q + rhs.q, self.r + rhs.r)
    }
}

impl Neg for Hex {
    type Output = Self;

    fn neg(self) -> Self::Output {
        Self::new(-self.q, -self.r)
    }
}

/// The 6 axial directions in clockwise order (pointy-top hexes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HexDir {
    East = 0,
    NorthEast = 1,
    NorthWest = 2,
    West = 3,
    SouthWest = 4,
    SouthEast = 5,
}

impl HexDir {
    pub const ALL: [Self; 6] = [
        Self::East,
        Self::NorthEast,
        Self::NorthWest,
        Self::West,
        Self::SouthWest,
        Self::SouthEast,
    ];

    pub const fn unit(self) -> Hex {
        match self {
            Self::East => Hex::new(1, 0),
            Self::NorthEast => Hex::new(1, -1),
            Self::NorthWest => Hex::new(0, -1),
            Self::West => Hex::new(-1, 0),
            Self::SouthWest => Hex::new(-1, 1),
            Self::SouthEast => Hex::new(0, 1),
        }
    }

    pub const fn opposite(self) -> Self {
        match self {
            Self::East => Self::West,
            Self::NorthEast => Self::SouthWest,
            Self::NorthWest => Self::SouthEast,
            Self::West => Self::East,
            Self::SouthWest => Self::NorthEast,
            Self::SouthEast => Self::NorthWest,
        }
    }

    /// Deterministic 60-degree clockwise bounce used by Prism laser reflections on walls.
    pub const fn reflect_clockwise(self) -> Self {
        match self {
            Self::East => Self::SouthWest,
            Self::NorthEast => Self::West,
            Self::NorthWest => Self::SouthEast,
            Self::West => Self::NorthEast,
            Self::SouthWest => Self::East,
            Self::SouthEast => Self::NorthWest,
        }
    }
}
