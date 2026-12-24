//! Main menu and game-over overlays.

use bevy::{prelude::*, ui_widgets::Activate};

use super::{MUTED_COLOR, TEXT_COLOR, button, full_screen, label};
use crate::state::GameState;

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        // TODO(milestone 5): show the result and offer a rematch in `GameState::GameOver`.
        app.add_systems(OnEnter(GameState::MainMenu), spawn_menu);
    }
}

fn spawn_menu(mut commands: Commands) {
    commands
        .spawn((
            DespawnOnExit(GameState::MainMenu),
            full_screen(Color::srgba(0.04, 0.05, 0.08, 0.85)),
        ))
        .with_children(|menu| {
            menu.spawn(label("Recoil Protocol", 44.0, TEXT_COLOR));
            menu.spawn(label("Two players, one screen", 16.0, MUTED_COLOR));
            menu.spawn(button("Start Match")).observe(
                |_: On<Activate>, mut next: ResMut<NextState<GameState>>| {
                    next.set(GameState::PlanningP1);
                },
            );
        });
}
