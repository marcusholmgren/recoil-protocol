//! 2D presentation and pointer picking. Reads the match and never changes it.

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

use crate::state::Match;
pub use board_view::HoveredHex;
use board_view::{HEX_RADIUS, world_to_hex};
pub use mech_view::team_color;

/// World area that is always visible, whatever the window's shape: the board plus
/// room for the HUD bars above and below it.
const VIEW_SIZE: Vec2 = Vec2::new(17.5 * HEX_RADIUS, 18.0 * HEX_RADIUS);

/// Updates [`HoveredHex`]. Run after this to read a fresh value.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Picking;

pub struct RenderPlugin;

impl Plugin for RenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            board_view::BoardViewPlugin,
            mech_view::MechViewPlugin,
            preview::PreviewPlugin,
            animator::AnimatorPlugin,
        ))
        .add_systems(Startup, spawn_camera)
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
