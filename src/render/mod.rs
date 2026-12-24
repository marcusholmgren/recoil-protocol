//! 2D presentation and pointer picking. Only the animator changes the match, by resolving
//! the turn it is about to play back.

mod animator;
mod board_view;
mod mech_view;
mod preview;

use bevy::{
    camera::ScalingMode,
    picking::{hover::HoverMap, pointer::PointerId},
    prelude::*,
    window::PrimaryWindow,
};

use crate::state::{GameState, Match};
pub use board_view::HoveredHex;
use board_view::{HEX_RADIUS, world_to_hex};
pub use mech_view::team_color;

/// World area that is always visible, whatever the window's shape: the board plus
/// room for the HUD bars above and below it.
const VIEW_SIZE: Vec2 = Vec2::new(17.5 * HEX_RADIUS, 18.0 * HEX_RADIUS);

/// Updates [`HoveredHex`]. Run after this to read a fresh value.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Picking;

/// What the board and mech views display. The same as [`Match`], except during
/// `GameState::Resolving`, where it catches up as the turn plays back.
#[derive(Resource, Default)]
pub struct ShownMatch(pub Match);

/// Updates the views after [`ShownMatch`] changes.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
struct ViewSync;

pub struct RenderPlugin;

impl Plugin for RenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            board_view::BoardViewPlugin,
            mech_view::MechViewPlugin,
            preview::PreviewPlugin,
            animator::AnimatorPlugin,
        ))
        .init_resource::<ShownMatch>()
        .add_systems(Startup, spawn_camera)
        // Also covers a rematch, which replaces the whole match.
        .add_systems(OnEnter(GameState::PlanningP1), show_current_match)
        .add_systems(OnEnter(GameState::PlanningP2), show_current_match)
        .add_systems(Update, update_hovered_hex.in_set(Picking));
    }
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::AutoMin {
                min_width: VIEW_SIZE.x,
                min_height: VIEW_SIZE.y,
            },
            ..OrthographicProjection::default_2d()
        }),
    ));
}

fn show_current_match(current_match: Res<Match>, mut shown: ResMut<ShownMatch>) {
    shown.0 = current_match.clone();
}

/// Tracks the board hex under the cursor, or `None` when it is off the board or over the UI.
fn update_hovered_hex(
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    camera: Option<Single<(&Camera, &GlobalTransform), With<Camera2d>>>,
    current_match: Res<Match>,
    hover_map: Res<HoverMap>,
    ui_nodes: Query<(), With<Node>>,
    mut hovered: ResMut<HoveredHex>,
) {
    let over_ui = hover_map
        .get(&PointerId::Mouse)
        .is_some_and(|hits| hits.keys().any(|&entity| ui_nodes.contains(entity)));

    let hex = window
        .zip(camera)
        .and_then(|(window, camera)| {
            let (camera, transform) = *camera;
            let cursor = window.cursor_position()?;
            camera.viewport_to_world_2d(transform, cursor).ok()
        })
        .map(|world| world_to_hex(world, HEX_RADIUS))
        .filter(|hex| !over_ui && current_match.board.in_bounds(*hex));

    hovered.set_if_neq(HoveredHex(hex));
}
