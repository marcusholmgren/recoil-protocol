//! 2D presentation and pointer picking. Only the animator changes the match, by resolving
//! the turn it is about to play back.

mod animator;
mod board_view;
mod mech_view;
mod pointer;
mod preview;

use bevy::{camera::ScalingMode, prelude::*};

use crate::state::{GameState, Match};
use board_view::HEX_RADIUS;
pub use mech_view::team_color;
pub use pointer::{HoveredHex, TappedHex};

/// World area that is always visible, whatever the window's shape: the board plus
/// room for the HUD bars above and below it.
const VIEW_SIZE: Vec2 = Vec2::new(17.5 * HEX_RADIUS, 18.0 * HEX_RADIUS);

/// Updates [`HoveredHex`] and [`TappedHex`]. Run after this to read fresh values.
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
            pointer::PointerPlugin,
            preview::PreviewPlugin,
            animator::AnimatorPlugin,
        ))
        .init_resource::<ShownMatch>()
        .add_systems(Startup, spawn_camera)
        // Also covers a rematch, which replaces the whole match.
        .add_systems(OnEnter(GameState::PlanningP1), show_current_match)
        .add_systems(OnEnter(GameState::PlanningP2), show_current_match);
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
