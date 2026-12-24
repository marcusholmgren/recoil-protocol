//! Turns mouse and touch input into the hovered hex and taps on the board.

use bevy::{
    input::touch::TouchPhase,
    picking::{hover::HoverMap, pointer::PointerId},
    prelude::*,
    window::PrimaryWindow,
};

use super::{
    Picking,
    board_view::{HEX_RADIUS, world_to_hex},
};
use crate::{sim::Hex, state::Match};

/// How far a finger or the mouse may stray, in logical pixels, before a press is a drag
/// instead of a tap.
const TAP_SLOP: f32 = 16.0;

/// The board hex under the cursor or finger. After a tap on a touchscreen it stays on the
/// tapped hex.
#[derive(Resource, Debug, Default, PartialEq, Eq)]
pub struct HoveredHex(pub Option<Hex>);

/// The board hex tapped or left-clicked this frame.
#[derive(Resource, Debug, Default, PartialEq, Eq)]
pub struct TappedHex(pub Option<Hex>);

pub struct PointerPlugin;

impl Plugin for PointerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HoveredHex>()
            .init_resource::<TappedHex>()
            .add_systems(Update, track_pointers.in_set(Picking));
    }
}

#[derive(Debug, Clone, Copy)]
struct Press {
    pointer: PointerId,
    start: Vec2,
    /// Cleared for good once the press can no longer become a tap.
    is_tap: bool,
}

/// Tells taps from drags, multi-finger gestures, and presses that start on the UI.
#[derive(Debug, Default)]
struct TapDetector {
    press: Option<Press>,
}

impl TapDetector {
    fn press(&mut self, pointer: PointerId, position: Vec2, over_ui: bool) {
        match &mut self.press {
            Some(press) if press.pointer != pointer => press.is_tap = false,
            press => {
                *press = Some(Press {
                    pointer,
                    start: position,
                    is_tap: !over_ui,
                });
            }
        }
    }

    fn moved(&mut self, pointer: PointerId, position: Vec2) {
        if let Some(press) = &mut self.press
            && press.pointer == pointer
            && press.start.distance(position) > TAP_SLOP
        {
            press.is_tap = false;
        }
    }

    /// Where the tap began, if this release completes one. That is where the player aimed;
    /// fingers tend to roll a little as they lift.
    fn release(&mut self, pointer: PointerId, position: Vec2) -> Option<Vec2> {
        self.moved(pointer, position);
        let press = self.press.take_if(|press| press.pointer == pointer)?;
        press.is_tap.then_some(press.start)
    }

    /// Forgets a press whose release never arrived, for example because the window lost focus.
    fn retain(&mut self, is_down: impl FnOnce(PointerId) -> bool) {
        self.press.take_if(|press| !is_down(press.pointer));
    }
}

/// The window position being pointed at, or `None` when that is off the window or over the UI.
#[derive(Default)]
struct Pointing {
    position: Option<Vec2>,
    /// Touch leaves the mouse cursor where it was, so the cursor only counts once it is used.
    by_touch: bool,
}

#[expect(clippy::too_many_arguments, reason = "reads every input device")]
fn track_pointers(
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    camera: Option<Single<(&Camera, &GlobalTransform), With<Camera2d>>>,
    current_match: Res<Match>,
    hover_map: Res<HoverMap>,
    ui_nodes: Query<(), With<Node>>,
    buttons: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    mut cursor_moves: MessageReader<CursorMoved>,
    mut touch_inputs: MessageReader<TouchInput>,
    mut detector: Local<TapDetector>,
    mut pointing: Local<Pointing>,
    mut hovered: ResMut<HoveredHex>,
    mut tapped: ResMut<TappedHex>,
) {
    let over_ui = |pointer| {
        hover_map
            .get(&pointer)
            .is_some_and(|hits| hits.keys().any(|&entity| ui_nodes.contains(entity)))
    };
    let mut tap = None;

    for touch in touch_inputs.read() {
        let pointer = PointerId::Touch(touch.id);
        let visible = (!over_ui(pointer)).then_some(touch.position);
        pointing.by_touch = true;
        match touch.phase {
            TouchPhase::Started => {
                detector.press(pointer, touch.position, over_ui(pointer));
                pointing.position = visible;
            }
            TouchPhase::Moved => {
                detector.moved(pointer, touch.position);
                pointing.position = visible;
            }
            // Only a tap leaves a hex highlighted, so an abandoned drag does not look like one.
            TouchPhase::Ended => {
                tap = detector.release(pointer, touch.position).or(tap);
                pointing.position = tap;
            }
            TouchPhase::Canceled => pointing.position = None,
        }
    }

    let mouse_used = cursor_moves.read().count() > 0 || buttons.get_just_pressed().len() > 0;
    if mouse_used {
        pointing.by_touch = false;
    }
    let cursor = window.and_then(|window| window.cursor_position());
    if !pointing.by_touch {
        pointing.position = cursor.filter(|_| !over_ui(PointerId::Mouse));
    }
    if let Some(cursor) = cursor {
        if buttons.just_pressed(MouseButton::Left) {
            detector.press(PointerId::Mouse, cursor, over_ui(PointerId::Mouse));
        }
        detector.moved(PointerId::Mouse, cursor);
        if buttons.just_released(MouseButton::Left) {
            tap = detector.release(PointerId::Mouse, cursor).or(tap);
        }
    }

    detector.retain(|pointer| match pointer {
        PointerId::Touch(id) => touches.get_pressed(id).is_some(),
        _ => buttons.pressed(MouseButton::Left),
    });

    let hex_at = |position: Vec2| {
        let (camera, transform) = **camera.as_ref()?;
        let world = camera.viewport_to_world_2d(transform, position).ok()?;
        let hex = world_to_hex(world, HEX_RADIUS);
        current_match.board.in_bounds(hex).then_some(hex)
    };
    hovered.set_if_neq(HoveredHex(pointing.position.and_then(hex_at)));
    tapped.set_if_neq(TappedHex(tap.and_then(hex_at)));
}

#[cfg(test)]
mod tests {
    use super::*;

    const FINGER: PointerId = PointerId::Touch(1);
    const START: Vec2 = Vec2::new(100.0, 100.0);

    fn pressed(over_ui: bool) -> TapDetector {
        let mut detector = TapDetector::default();
        detector.press(FINGER, START, over_ui);
        detector
    }

    #[test]
    fn a_tap_counts_where_it_began_even_if_the_finger_rolls() {
        let release = START + Vec2::X * (TAP_SLOP - 1.0);
        assert_eq!(pressed(false).release(FINGER, release), Some(START));
    }

    #[test]
    fn a_drag_is_not_a_tap_even_if_it_returns() {
        let away = START + Vec2::Y * (TAP_SLOP + 1.0);
        assert_eq!(pressed(false).release(FINGER, away), None);

        let mut detector = pressed(false);
        detector.moved(FINGER, away);
        assert_eq!(detector.release(FINGER, START), None);
    }

    #[test]
    fn presses_that_start_on_the_ui_do_not_reach_the_board() {
        assert_eq!(pressed(true).release(FINGER, START), None);
    }

    #[test]
    fn a_second_finger_cancels_the_tap() {
        let second = PointerId::Touch(2);
        let mut detector = pressed(false);
        detector.press(second, START, false);
        assert_eq!(detector.release(second, START), None);
        assert_eq!(detector.release(FINGER, START), None);

        detector.press(second, START, false);
        assert_eq!(detector.release(second, START), Some(START), "next tap");
    }

    #[test]
    fn a_press_that_was_never_released_does_not_block_the_next() {
        let mut detector = pressed(false);
        detector.retain(|_| false);
        detector.press(PointerId::Mouse, START, false);
        assert_eq!(detector.release(PointerId::Mouse, START), Some(START));
    }
}
