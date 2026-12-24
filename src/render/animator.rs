//! Plays back a turn's `SimEvent`s during `GameState::Resolving`.

use bevy::prelude::*;

pub struct AnimatorPlugin;

impl Plugin for AnimatorPlugin {
    fn build(&self, _app: &mut App) {
        // TODO(milestone 5): animate the events, then move to the next state.
    }
}
