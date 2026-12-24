//! Recoil Protocol: a two-player, pass-and-play tactical mech game.
//!
//! See `docs/game-design.md` for the rules and `docs/adr/001-core-architecture.md`
//! for why `sim` is kept separate from `render` and `ui`.

mod render;
#[expect(
    dead_code,
    unused_imports,
    reason = "TODO(milestone 4): the app does not queue or resolve orders yet"
)]
mod sim;
mod state;
mod ui;

use bevy::prelude::*;

use crate::{
    render::RenderPlugin,
    sim::SimPlugin,
    state::{GameState, Match},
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
        .init_resource::<Match>()
        .add_plugins((SimPlugin, RenderPlugin, UiPlugin))
        .run()
}
