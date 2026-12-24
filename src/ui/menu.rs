//! Main menu and game-over overlays.

use bevy::{prelude::*, ui_widgets::Activate};

use super::{MUTED_COLOR, TEXT_COLOR, button, full_screen, label};
use crate::{
    render::team_color,
    sim::MatchOutcome,
    state::{GameState, MatchResult, reset_match},
};

/// Lets the board show through.
const BACKDROP: Color = Color::srgba(0.04, 0.05, 0.08, 0.85);

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::MainMenu), spawn_menu)
            .add_systems(OnEnter(GameState::GameOver), spawn_game_over);
    }
}

fn spawn_menu(mut commands: Commands) {
    commands
        .spawn((DespawnOnExit(GameState::MainMenu), full_screen(BACKDROP)))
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

fn spawn_game_over(mut commands: Commands, result: Option<Res<MatchResult>>) {
    let (title, color) = match result.as_deref() {
        Some(MatchResult(MatchOutcome::Winner(team))) => {
            (format!("{} Wins!", team.name()), team_color(*team))
        }
        _ => ("Draw!".to_string(), TEXT_COLOR),
    };
    commands
        .spawn((DespawnOnExit(GameState::GameOver), full_screen(BACKDROP)))
        .with_children(|menu| {
            menu.spawn(label(title, 44.0, color));
            menu.spawn(button("Play Again")).observe(
                |_: On<Activate>,
                 mut commands: Commands,
                 mut next: ResMut<NextState<GameState>>| {
                    reset_match(&mut commands);
                    next.set(GameState::PlanningP1);
                },
            );
        });
}
