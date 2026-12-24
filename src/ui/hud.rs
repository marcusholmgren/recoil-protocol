//! In-match HUD: a bar above the board, one below it, and details of the hovered hex.

use bevy::{picking::hover::Hovered, prelude::*, ui_widgets::Activate};

use super::{MUTED_COLOR, TEXT_COLOR, button, label};
use crate::{
    render::{HoveredHex, Picking, ShownMatch, team_color},
    sim::{MechOrder, Team},
    state::{
        ActivePlan, ActivePlanMut, ActiveSelection, GameState, Match, TurnNumber, is_planning,
        start_new_match,
    },
};

const BAR_HEIGHT: f32 = 48.0;
const MARGIN: f32 = 12.0;
const PANEL_COLOR: Color = Color::srgba(0.07, 0.09, 0.14, 0.95);
const NO_SELECTION: &str = "Select a mech";
const NEW_MATCH: &str = "New Match";
const CONFIRM_NEW_MATCH: &str = "Really restart?";

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::PlanningP1), spawn_planning_hud)
            .add_systems(OnEnter(GameState::PlanningP2), spawn_planning_hud)
            .add_systems(OnEnter(GameState::Resolving), spawn_resolving_hud)
            .add_systems(
                Update,
                (
                    update_tooltip.after(Picking),
                    (
                        update_selected_mech.run_if(resource_changed::<ActiveSelection>),
                        update_clear_button,
                        disarm_new_match_button,
                    )
                        .run_if(is_planning),
                ),
            );
    }
}

/// Text describing the selected mech.
#[derive(Component)]
struct SelectedMechText;

/// Shown only while the selected mech has orders.
#[derive(Component)]
struct ClearButton;

/// Restarting throws the match away, so it takes two clicks.
#[derive(Component, Default)]
struct NewMatchButton {
    armed: bool,
}

/// Panel describing the hovered hex.
#[derive(Component)]
struct Tooltip;

#[derive(Component)]
struct TooltipTile;

#[derive(Component)]
struct TooltipMech;

fn bar() -> Node {
    Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        height: px(BAR_HEIGHT),
        padding: UiRect::horizontal(px(MARGIN)),
        column_gap: px(MARGIN),
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        ..default()
    }
}

fn spawn_planning_hud(mut commands: Commands, state: Res<State<GameState>>, turn: Res<TurnNumber>) {
    let state = *state.get();
    let (Some(team), Some(next_state)) = (state.planning_team(), after_confirm(state)) else {
        return;
    };

    commands
        .spawn((
            DespawnOnExit(state),
            Node {
                top: px(0),
                ..bar()
            },
            BackgroundColor(PANEL_COLOR),
        ))
        .with_children(|bar| {
            bar.spawn(label(format!("Turn {}", turn.0), 16.0, TEXT_COLOR));
            let status = format!("{} is planning", team.name());
            bar.spawn(label(status, 16.0, team_color(team)));
            bar.spawn((NewMatchButton::default(), button(NEW_MATCH)))
                .observe(click_new_match);
        });
    commands
        .spawn((
            DespawnOnExit(state),
            Node {
                bottom: px(0),
                ..bar()
            },
            BackgroundColor(PANEL_COLOR),
        ))
        .with_children(|bar| {
            bar.spawn((SelectedMechText, label(NO_SELECTION, 14.0, MUTED_COLOR)));
            bar.spawn(Node {
                column_gap: px(MARGIN),
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|buttons| {
                buttons
                    .spawn((ClearButton, Visibility::Hidden, button("Clear")))
                    .observe(clear_selected_orders);
                buttons.spawn(button("Confirm Orders")).observe(
                    move |_: On<Activate>, mut next: ResMut<NextState<GameState>>| {
                        next.set(next_state);
                    },
                );
            });
        });
    spawn_tooltip(&mut commands, state);
}

fn spawn_resolving_hud(mut commands: Commands, turn: Res<TurnNumber>) {
    commands.spawn((
        DespawnOnExit(GameState::Resolving),
        Node {
            top: px(0),
            ..bar()
        },
        BackgroundColor(PANEL_COLOR),
        children![
            label(format!("Turn {}", turn.0), 16.0, TEXT_COLOR),
            label("Resolving orders", 16.0, MUTED_COLOR),
        ],
    ));
    spawn_tooltip(&mut commands, GameState::Resolving);
}

/// Sits in the corner that the hexagonal board leaves mostly empty. In narrow windows it can still
/// reach a hex, so it ignores the pointer; otherwise it would block the hover that shows it.
fn spawn_tooltip(commands: &mut Commands, state: GameState) {
    commands.spawn((
        DespawnOnExit(state),
        Tooltip,
        Pickable::IGNORE,
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            top: px(BAR_HEIGHT + MARGIN),
            left: px(MARGIN),
            padding: UiRect::axes(px(10), px(6)),
            flex_direction: FlexDirection::Column,
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        BackgroundColor(PANEL_COLOR),
        children![
            (TooltipTile, Pickable::IGNORE, label("", 13.0, TEXT_COLOR)),
            (TooltipMech, Pickable::IGNORE, label("", 13.0, TEXT_COLOR)),
        ],
    ));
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

fn update_clear_button(
    selection: Res<ActiveSelection>,
    plan: ActivePlan,
    mut buttons: Query<&mut Visibility, With<ClearButton>>,
) {
    let has_orders = selection
        .mech_id
        .zip(plan.get())
        .is_some_and(|(id, (_, orders))| orders.get(id) != MechOrder::hold());
    for mut visibility in &mut buttons {
        visibility.set_if_neq(shown_if(has_orders));
    }
}

fn clear_selected_orders(
    _: On<Activate>,
    selection: Res<ActiveSelection>,
    mut plan: ActivePlanMut,
) {
    if let Some(id) = selection.mech_id
        && let Some((_, orders)) = plan.get_mut()
    {
        orders.set(id, MechOrder::hold());
    }
}

fn click_new_match(
    click: On<Activate>,
    mut commands: Commands,
    mut next: ResMut<NextState<GameState>>,
    mut buttons: Query<(&mut NewMatchButton, &Children)>,
    mut texts: Query<&mut Text>,
) {
    let Ok((mut button, children)) = buttons.get_mut(click.entity) else {
        return;
    };
    if button.armed {
        start_new_match(&mut commands, &mut next);
    } else {
        button.armed = true;
        set_child_text(children, &mut texts, CONFIRM_NEW_MATCH);
    }
}

/// Moving the pointer away cancels the restart.
fn disarm_new_match_button(
    mut buttons: Query<(&mut NewMatchButton, &Hovered, &Children), Changed<Hovered>>,
    mut texts: Query<&mut Text>,
) {
    for (mut button, hovered, children) in &mut buttons {
        if button.armed && !hovered.get() {
            button.armed = false;
            set_child_text(children, &mut texts, NEW_MATCH);
        }
    }
}

fn set_child_text(children: &Children, texts: &mut Query<&mut Text>, value: &str) {
    for &child in children {
        if let Ok(mut text) = texts.get_mut(child) {
            text.0 = value.to_string();
        }
    }
}

/// Reads the shown match, so it never gives away a turn that is still playing back.
fn update_tooltip(
    hovered: Res<HoveredHex>,
    shown: Res<ShownMatch>,
    mut panels: Query<&mut Visibility, With<Tooltip>>,
    mut tiles: Query<&mut Text, (With<TooltipTile>, Without<TooltipMech>)>,
    mut mechs: Query<(&mut Text, &mut TextColor), With<TooltipMech>>,
) {
    let game = &shown.0;
    let hex_and_tile = hovered
        .0
        .and_then(|hex| Some((hex, game.board.get_tile(hex)?)));
    for mut visibility in &mut panels {
        visibility.set_if_neq(shown_if(hex_and_tile.is_some()));
    }
    let Some((hex, tile)) = hex_and_tile else {
        return;
    };

    let tile_text = format!("{} ({}, {})", tile.name(), hex.q, hex.r);
    for mut text in &mut tiles {
        text.set_if_neq(Text::new(&tile_text));
    }

    let mech = [Team::Cyan, Team::Amber]
        .into_iter()
        .flat_map(|team| game.living_mechs(team))
        .find(|mech| mech.pos == hex);
    let mech_text = mech.map_or(String::new(), |mech| {
        format!(
            "{} {}  HP {}/{}",
            mech.team.name(),
            mech.mech_type.name(),
            mech.hp,
            mech.max_hp
        )
    });
    for (mut text, mut color) in &mut mechs {
        text.set_if_neq(Text::new(&mech_text));
        if let Some(mech) = mech {
            color.set_if_neq(TextColor(team_color(mech.team)));
        }
    }
}

fn shown_if(condition: bool) -> Visibility {
    if condition {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}
