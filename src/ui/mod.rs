//! Menus and HUD, built with `bevy_ui`.

mod handoff;
mod hud;
mod menu;

use bevy::{picking::hover::Hovered, prelude::*, ui_widgets::Button};

const TEXT_COLOR: Color = Color::srgb(0.88, 0.91, 0.96);
const MUTED_COLOR: Color = Color::srgb(0.58, 0.63, 0.72);
const BUTTON_COLOR: Color = Color::srgb(0.16, 0.24, 0.38);
const BUTTON_HOVER_COLOR: Color = Color::srgb(0.24, 0.36, 0.56);

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((menu::MenuPlugin, handoff::HandoffPlugin, hud::HudPlugin))
            .add_systems(Update, highlight_hovered_buttons);
    }
}

fn label(text: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

/// A button that triggers [`Activate`](bevy::ui_widgets::Activate) when clicked.
fn button(text: &str) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        Node {
            padding: UiRect::axes(px(18), px(8)),
            flex_shrink: 0.0,
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        BackgroundColor(BUTTON_COLOR),
        children![label(text, 16.0, TEXT_COLOR)],
    )
}

/// Covers the whole window with a centered column.
fn full_screen(background: Color) -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            row_gap: px(20),
            ..default()
        },
        BackgroundColor(background),
    )
}

type ButtonHoverChanged = (Changed<Hovered>, With<Button>);

fn highlight_hovered_buttons(
    mut buttons: Query<(&Hovered, &mut BackgroundColor), ButtonHoverChanged>,
) {
    for (hovered, mut background) in &mut buttons {
        background.0 = if hovered.get() {
            BUTTON_HOVER_COLOR
        } else {
            BUTTON_COLOR
        };
    }
}
