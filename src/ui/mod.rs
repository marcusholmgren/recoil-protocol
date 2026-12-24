//! Menus and HUD, built with `bevy_ui`.

mod handoff;
mod hud;
mod menu;

use bevy::prelude::*;

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((menu::MenuPlugin, handoff::HandoffPlugin, hud::HudPlugin));
    }
}
