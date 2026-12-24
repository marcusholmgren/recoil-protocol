//! Privacy screen shown between the two planning phases.

use bevy::{prelude::*, ui_widgets::Activate};

use super::{MUTED_COLOR, TEXT_COLOR, button, full_screen, label};
use crate::state::GameState;

pub struct HandoffPlugin;

impl Plugin for HandoffPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::HandoffToP2), spawn_handoff);
    }
}

fn spawn_handoff(mut commands: Commands) {
    commands
        .spawn((
            DespawnOnExit(GameState::HandoffToP2),
            // Opaque, so nothing on the board shows through.
            full_screen(Color::srgb(0.04, 0.05, 0.08)),
        ))
        .with_children(|screen| {
            screen.spawn(label("Pass to Player 2", 36.0, TEXT_COLOR));
            screen.spawn(label("Player 1's orders are locked in", 16.0, MUTED_COLOR));
            screen.spawn(button("Player 2 Ready")).observe(
                |_: On<Activate>, mut next: ResMut<NextState<GameState>>| {
                    next.set(GameState::PlanningP2);
                },
            );
        });
}
