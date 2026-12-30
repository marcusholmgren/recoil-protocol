//! Mechs and their owners.

use crate::sim::hex::{Hex, HexDir};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MechId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Team {
    Cyan,  // Player 1
    Amber, // Player 2
}

impl Team {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Cyan => "Cyan",
            Self::Amber => "Amber",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MechType {
    /// Long-range line shot (2 dmg), pushes target 1 hex and self 1 hex backward.
    RailStrider,
    /// Short-range (1-2 hexes), breaks walls immediately, pushes target 2 hexes (2 dmg).
    Breacher,
    /// Piercing laser (1 dmg) that reflects once off a wall. No knockback.
    Prism,
}

impl MechType {
    pub const fn name(self) -> &'static str {
        match self {
            Self::RailStrider => "Rail-Strider",
            Self::Breacher => "Breacher",
            Self::Prism => "Prism",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mech {
    pub id: MechId,
    pub team: Team,
    pub mech_type: MechType,
    pub pos: Hex,
    pub facing: HexDir,
    pub hp: i32,
    pub max_hp: i32,
}

impl Mech {
    pub const fn new(
        id: MechId,
        team: Team,
        mech_type: MechType,
        pos: Hex,
        facing: HexDir,
    ) -> Self {
        let max_hp = match mech_type {
            MechType::RailStrider => 4,
            MechType::Breacher => 5,
            MechType::Prism => 3,
        };
        Self {
            id,
            team,
            mech_type,
            pos,
            facing,
            hp: max_hp,
            max_hp,
        }
    }

    pub const fn is_alive(&self) -> bool {
        self.hp > 0
    }
}

/// Starting line-up on every map. Map generation keeps these hexes and their neighbors clear:
/// Cyan on the west corner, Amber mirrored through the center.
pub fn starting_mechs() -> Vec<Mech> {
    let squad = [
        (MechType::RailStrider, Hex::new(-4, 0)),
        (MechType::Breacher, Hex::new(-3, -1)),
        (MechType::Prism, Hex::new(-4, 1)),
    ];
    let cyan = squad.map(|(kind, pos)| (Team::Cyan, kind, pos, HexDir::East));
    let amber = squad.map(|(kind, pos)| (Team::Amber, kind, -pos, HexDir::West));

    (0..)
        .zip(cyan.into_iter().chain(amber))
        .map(|(id, (team, kind, pos, facing))| Mech::new(MechId(id), team, kind, pos, facing))
        .collect()
}
