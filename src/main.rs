//! Recoil Protocol: a two-player, pass-and-play tactical mech game.
//!
//! See `docs/game-design.md` for the rules and `docs/adr/001-core-architecture.md`
//! for why `sim` is kept separate from `render` and `ui`.

mod planning;
mod render;
#[expect(dead_code, reason = "some simulation helpers are only used by tests")]
mod sim;
mod state;
mod ui;

use bevy::prelude::*;

use crate::{
    planning::PlanningPlugin,
    render::RenderPlugin,
    sim::SimPlugin,
    state::{GameState, Match, MatchSeed},
    ui::UiPlugin,
};

/// Matches the page background in `index.html`.
const BACKGROUND: Color = Color::srgb_u8(0x0a, 0x0c, 0x14);

fn main() -> AppExit {
    App::new()
        .insert_resource(ClearColor(BACKGROUND))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Recoil Protocol".into(),
                // The canvas settings only affect the web build.
                canvas: Some("#recoil-canvas".into()),
                fit_canvas_to_parent: true,
                ..default()
            }),
            ..default()
        }))
        .init_state::<GameState>()
        .init_resource::<MatchSeed>()
        .init_resource::<Match>()
        .add_plugins((SimPlugin, PlanningPlugin, RenderPlugin, UiPlugin))
        .run()
}
