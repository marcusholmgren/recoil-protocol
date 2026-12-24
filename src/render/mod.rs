//! 2D presentation and pointer picking. Reads the match and never changes it.

mod animator;
mod board_view;
mod mech_view;
mod preview;

use bevy::{camera::ScalingMode, prelude::*, window::PrimaryWindow};

use crate::state::Match;
use board_view::{HEX_RADIUS, HoveredHex, SelectedHex, world_to_hex};

/// World area that is always visible, whatever the window's shape: the board plus a margin.
const VIEW_SIZE: Vec2 = Vec2::new(17.5 * HEX_RADIUS, 16.0 * HEX_RADIUS);

/// Systems that update [`HoveredHex`] and [`SelectedHex`]. Run after this to read fresh values.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
struct Picking;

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
        // TODO(milestone 4): only accept clicks in `PlanningP1` and `PlanningP2`.
        .add_systems(
            Update,
            (update_hovered_hex, select_clicked_hex)
                .chain()
                .in_set(Picking),
        );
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

/// Tracks the board hex under the cursor, or `None` when it is off the board.
fn update_hovered_hex(
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    camera: Option<Single<(&Camera, &GlobalTransform), With<Camera2d>>>,
    current_match: Res<Match>,
    mut hovered: ResMut<HoveredHex>,
) {
    let hex = window
        .zip(camera)
        .and_then(|(window, camera)| {
            let (camera, transform) = *camera;
            let cursor = window.cursor_position()?;
            camera.viewport_to_world_2d(transform, cursor).ok()
        })
        .map(|world| world_to_hex(world, HEX_RADIUS))
        .filter(|hex| current_match.board.in_bounds(*hex));

    hovered.set_if_neq(HoveredHex(hex));
}

/// Selects the hovered hex on left click. Clicking off the board clears the selection.
fn select_clicked_hex(
    buttons: Res<ButtonInput<MouseButton>>,
    hovered: Res<HoveredHex>,
    mut selected: ResMut<SelectedHex>,
) {
    if !buttons.just_pressed(MouseButton::Left) {
        return;
    }
    selected.0 = hovered.0;
    if let Some(hex) = selected.0 {
        info!("selected hex ({}, {})", hex.q, hex.r);
    }
}
