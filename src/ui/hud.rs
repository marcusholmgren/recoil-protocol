//! In-match HUD: a bar above the board, one below it, and details of the hovered hex.

use bevy::{picking::hover::Hovered, prelude::*, ui_widgets::Activate};

use super::{ActiveButton, MUTED_COLOR, TEXT_COLOR, button, label};
use crate::{
    planning::clear_selected_orders,
    render::{HoveredHex, Picking, ShownMatch, team_color},
    sim::{ActionOrder, MechOrder, Team},
    state::{
        ActivePlan, ActivePlanMut, ActiveSelection, GameMode, GameState, Match, MatchSeed,
        PlanningActionMode, TurnNumber, is_planning, start_new_match,
    },
};

const BAR_HEIGHT: f32 = 56.0;
const MARGIN: f32 = 12.0;
const PANEL_COLOR: Color = Color::srgba(0.07, 0.09, 0.14, 0.95);
const NO_SELECTION: &str = "Select a mech";
const NEW_MATCH: &str = "New Match";
const CONFIRM_NEW_MATCH: &str = "Really restart?";
/// Seconds before an unanswered "Really restart?" goes away.
const RESTART_TIMEOUT: f32 = 3.0;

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
                        update_selected_mech,
                        update_action_buttons,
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

/// Holds the Move, Aim and Clear buttons. Shown only while a mech is selected.
#[derive(Component)]
struct ActionButtons;

/// Switches to this mode.
#[derive(Component)]
struct ModeButton(PlanningActionMode);

/// Restarting throws the match away, so it takes two clicks.
#[derive(Component, Default)]
struct NewMatchButton {
    /// Seconds left to confirm, once clicked.
    armed: Option<f32>,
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
        min_height: px(BAR_HEIGHT),
        padding: UiRect::axes(px(MARGIN), px(6)),
        column_gap: px(MARGIN),
        row_gap: px(6),
        // Narrow windows have room to spare above and below the board.
        flex_wrap: FlexWrap::Wrap,
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        ..default()
    }
}

fn spawn_planning_hud(
    mut commands: Commands,
    mode: Res<GameMode>,
    state: Res<State<GameState>>,
    turn: Res<TurnNumber>,
) {
    let state = *state.get();
    let (Some(team), Some(next_state)) = (state.planning_team(), mode.after_confirm(state)) else {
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
                row_gap: px(6),
                flex_wrap: FlexWrap::Wrap,
                ..default()
            })
            .with_children(|buttons| {
                buttons
                    .spawn((
                        ActionButtons,
                        Node {
                            display: Display::None,
                            column_gap: px(8),
                            ..default()
                        },
                    ))
                    .with_children(|actions| {
                        for (text, mode) in [
                            ("Move", PlanningActionMode::Move),
                            ("Aim", PlanningActionMode::Aim),
                        ] {
                            actions.spawn((ModeButton(mode), button(text))).observe(
                                move |_: On<Activate>, mut current: ResMut<PlanningActionMode>| {
                                    *current = mode;
                                },
                            );
                        }
                        actions.spawn(button("Clear")).observe(click_clear);
                    });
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

/// The selected mech's stats, then its orders or how to give one.
fn update_selected_mech(
    selection: Res<ActiveSelection>,
    mode: Res<PlanningActionMode>,
    current_match: Res<Match>,
    plan: ActivePlan,
    mut texts: Query<&mut Text, With<SelectedMechText>>,
) {
    let description = selection
        .mech_id
        .and_then(|id| current_match.mech(id))
        .zip(plan.get())
        .map_or(NO_SELECTION.to_string(), |(mech, (_, orders))| {
            format!(
                "{}  HP {}/{}\n{}",
                mech.mech_type.name(),
                mech.hp,
                mech.max_hp,
                describe_order(orders.get(mech.id), *mode)
            )
        });
    for mut text in &mut texts {
        text.set_if_neq(Text::new(&description));
    }
}

fn describe_order(order: MechOrder, mode: PlanningActionMode) -> String {
    match (order.move_to, order.action) {
        (Some(_), ActionOrder::Fire(dir)) => format!("Move, then fire {}", dir.name()),
        (Some(_), ActionOrder::None) => "Move, no shot".to_string(),
        (None, ActionOrder::Fire(dir)) => format!("Stay, fire {}", dir.name()),
        (None, ActionOrder::None) => match mode {
            PlanningActionMode::Move => "Tap a ring to move".to_string(),
            PlanningActionMode::Aim => "Tap a line to fire".to_string(),
        },
    }
}

fn update_action_buttons(
    selection: Res<ActiveSelection>,
    mode: Res<PlanningActionMode>,
    mut commands: Commands,
    mut groups: Query<&mut Node, With<ActionButtons>>,
    buttons: Query<(Entity, &ModeButton, Has<ActiveButton>)>,
) {
    let display = if selection.mech_id.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut groups {
        if node.display != display {
            node.display = display;
        }
    }
    for (entity, button, active) in &buttons {
        if button.0 == *mode && !active {
            commands.entity(entity).insert(ActiveButton);
        } else if button.0 != *mode && active {
            commands.entity(entity).remove::<ActiveButton>();
        }
    }
}

fn click_clear(
    _: On<Activate>,
    selection: Res<ActiveSelection>,
    mut mode: ResMut<PlanningActionMode>,
    mut plan: ActivePlanMut,
) {
    clear_selected_orders(&selection, &mut mode, &mut plan);
}

fn click_new_match(
    click: On<Activate>,
    mode: Res<GameMode>,
    time: Res<Time<Real>>,
    mut commands: Commands,
    mut next: ResMut<NextState<GameState>>,
    mut buttons: Query<(&mut NewMatchButton, &Children)>,
    mut texts: Query<&mut Text>,
) {
    let Ok((mut button, children)) = buttons.get_mut(click.entity) else {
        return;
    };
    if button.armed.is_some() {
        start_new_match(&mut commands, &mut next, *mode, MatchSeed::fresh(&time));
    } else {
        button.armed = Some(RESTART_TIMEOUT);
        set_child_text(children, &mut texts, CONFIRM_NEW_MATCH);
    }
}

/// Waiting, or moving the mouse away, cancels the restart. Touch has no "away".
fn disarm_new_match_button(
    time: Res<Time>,
    mut buttons: Query<(&mut NewMatchButton, Ref<Hovered>, &Children)>,
    mut texts: Query<&mut Text>,
) {
    for (mut button, hovered, children) in &mut buttons {
        let Some(seconds) = button.armed else {
            continue;
        };
        let left = seconds - time.delta_secs();
        let mouse_left = hovered.is_changed() && !hovered.get();
        if left <= 0.0 || mouse_left {
            button.armed = None;
            set_child_text(children, &mut texts, NEW_MATCH);
        } else {
            button.armed = Some(left);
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
