//! Orders queued during the planning phases.
//!
//! TODO(milestone 2): validate orders against the board and the mechs.

use std::collections::BTreeMap;

use crate::sim::hex::{Hex, HexDir};
use crate::sim::mech::MechId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionOrder {
    None,
    Fire(HexDir),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MechOrder {
    pub move_to: Option<Hex>,
    pub action: ActionOrder,
}

impl MechOrder {
    pub const fn hold() -> Self {
        Self {
            move_to: None,
            action: ActionOrder::None,
        }
    }

    pub const fn move_to(hex: Hex) -> Self {
        Self {
            move_to: Some(hex),
            action: ActionOrder::None,
        }
    }

    pub const fn fire(dir: HexDir) -> Self {
        Self {
            move_to: None,
            action: ActionOrder::Fire(dir),
        }
    }

    pub const fn move_and_fire(hex: Hex, dir: HexDir) -> Self {
        Self {
            move_to: Some(hex),
            action: ActionOrder::Fire(dir),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct TurnOrders {
    pub orders: BTreeMap<MechId, MechOrder>,
}

impl TurnOrders {
    pub fn set(&mut self, id: MechId, order: MechOrder) {
        self.orders.insert(id, order);
    }

    pub fn get(&self, id: MechId) -> MechOrder {
        self.orders
            .get(&id)
            .copied()
            .unwrap_or_else(MechOrder::hold)
    }
}
