//! In-match HUD: a bar above the board and one below it.

use bevy::{prelude::*, ui_widgets::Activate};

use super::{MUTED_COLOR, TEXT_COLOR, button, label};
use crate::{
    render::team_color,
    state::{ActiveSelection, GameState, Match, TurnNumber, is_planning},
};

const BAR_HEIGHT: f32 = 48.0;
const BAR_COLOR: Color = Color::srgba(0.07, 0.09, 0.14, 0.95);
const NO_SELECTION: &str = "Select a mech";

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::PlanningP1), spawn_planning_hud)
            .add_systems(OnEnter(GameState::PlanningP2), spawn_planning_hud)
            .add_systems(OnEnter(GameState::Resolving), spawn_resolving_hud)
            .add_systems(
                Update,
                update_selected_mech
                    .run_if(is_planning)
                    .run_if(resource_changed::<ActiveSelection>),
            );
    }
}

/// Text describing the selected mech.
#[derive(Component)]
struct SelectedMechText;

fn bar() -> Node {
    Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        height: px(BAR_HEIGHT),
        padding: UiRect::horizontal(px(12)),
        column_gap: px(12),
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        ..default()
    }
}

fn top_bar(state: GameState, turn: u32, status: String, color: Color) -> impl Bundle {
    (
        DespawnOnExit(state),
        Node {
            top: px(0),
            ..bar()
        },
        BackgroundColor(BAR_COLOR),
        children![
            label(format!("Turn {turn}"), 16.0, TEXT_COLOR),
            label(status, 16.0, color),
        ],
    )
}

fn spawn_planning_hud(mut commands: Commands, state: Res<State<GameState>>, turn: Res<TurnNumber>) {
    let state = *state.get();
    let (Some(team), Some(next_state)) = (state.planning_team(), after_confirm(state)) else {
        return;
    };

    commands.spawn(top_bar(
        state,
        turn.0,
        format!("{} is planning", team.name()),
        team_color(team),
    ));
    commands
        .spawn((
            DespawnOnExit(state),
            Node {
                bottom: px(0),
                ..bar()
            },
            BackgroundColor(BAR_COLOR),
        ))
        .with_children(|bar| {
            bar.spawn((SelectedMechText, label(NO_SELECTION, 14.0, MUTED_COLOR)));
            bar.spawn(button("Confirm Orders")).observe(
                move |_: On<Activate>, mut next: ResMut<NextState<GameState>>| {
                    next.set(next_state);
                },
            );
        });
}

fn spawn_resolving_hud(mut commands: Commands, turn: Res<TurnNumber>) {
    let status = "Resolving orders".to_string();
    commands.spawn(top_bar(GameState::Resolving, turn.0, status, MUTED_COLOR));
}

fn after_confirm(state: GameState) -> Option<GameState> {
    match state {
        GameState::PlanningP1 => Some(GameState::HandoffToP2),
        GameState::PlanningP2 => Some(GameState::Resolving),
        _ => None,
    }
}

fn update_selected_mech(
    selection: Res<ActiveSelection>,
    current_match: Res<Match>,
    mut texts: Query<&mut Text, With<SelectedMechText>>,
) {
    let description = selection
        .mech_id
        .and_then(|id| current_match.mech(id))
        .map_or(NO_SELECTION.to_string(), |mech| {
            format!(
                "{}  HP {}/{}  |  Left-click: move  |  Right-click: aim",
                mech.mech_type.name(),
                mech.hp,
                mech.max_hp
            )
        });
    for mut text in &mut texts {
        text.0.clone_from(&description);
    }
}
