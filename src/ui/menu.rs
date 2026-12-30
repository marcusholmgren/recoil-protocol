//! Main menu and game-over overlays.

use bevy::{prelude::*, ui_widgets::Activate};

use super::{MUTED_COLOR, TEXT_COLOR, button, full_screen, label};
use crate::{
    render::team_color,
    sim::{MatchOutcome, Team},
    state::{GameMode, GameState, MatchResult, MatchSeed, TurnNumber, start_new_match},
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
            menu.spawn(label("Choose an opponent", 16.0, MUTED_COLOR));
            for (text, mode) in [
                ("Two Players", GameMode::PassAndPlay),
                ("Versus Computer", GameMode::VsAi(Team::Amber)),
            ] {
                menu.spawn(button(text)).observe(
                    move |_: On<Activate>,
                          time: Res<Time<Real>>,
                          mut commands: Commands,
                          mut next: ResMut<NextState<GameState>>| {
                        start_new_match(&mut commands, &mut next, mode, MatchSeed::fresh(&time));
                    },
                );
            }
        });
}

fn spawn_game_over(
    mut commands: Commands,
    result: Option<Res<MatchResult>>,
    turn: Res<TurnNumber>,
) {
    let (title, color) = match result.as_deref() {
        Some(MatchResult(MatchOutcome::Winner(team))) => {
            (format!("{} Wins", team.name()), team_color(*team))
        }
        _ => ("Draw".to_string(), TEXT_COLOR),
    };
    let turns = if turn.0 == 1 { "turn" } else { "turns" };
    let summary = format!("After {} {turns}", turn.0);
    commands
        .spawn((DespawnOnExit(GameState::GameOver), full_screen(BACKDROP)))
        .with_children(|menu| {
            menu.spawn(label(title, 44.0, color));
            menu.spawn(label(summary, 16.0, MUTED_COLOR));
            menu.spawn(button("New Match")).observe(
                |_: On<Activate>,
                 mode: Res<GameMode>,
                 time: Res<Time<Real>>,
                 mut commands: Commands,
                 mut next: ResMut<NextState<GameState>>| {
                    start_new_match(&mut commands, &mut next, *mode, MatchSeed::fresh(&time));
                },
            );
            menu.spawn(button("Same Map")).observe(
                |_: On<Activate>,
                 mode: Res<GameMode>,
                 seed: Res<MatchSeed>,
                 mut commands: Commands,
                 mut next: ResMut<NextState<GameState>>| {
                    start_new_match(&mut commands, &mut next, *mode, *seed);
                },
            );
            menu.spawn(button("Main Menu")).observe(
                |_: On<Activate>, mut next: ResMut<NextState<GameState>>| {
                    next.set(GameState::MainMenu);
                },
            );
        });
}
