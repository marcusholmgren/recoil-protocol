//! Draws the hex board and converts between hexes and world positions.

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::Picking;
use crate::{
    sim::{Hex, TileType},
    state::Match,
};

/// Distance from a hex's center to its corners, in world units.
pub const HEX_RADIUS: f32 = 40.0;
/// How far each tile is inset, so that neighbors read as separate tiles.
const TILE_INSET: f32 = 2.0;

const HOVER_COLOR: Color = Color::srgb(0.95, 0.98, 1.0);
const SELECTED_COLOR: Color = Color::srgb(0.35, 1.0, 0.55);

/// The board hex under the cursor.
#[derive(Resource, Debug, Default, PartialEq, Eq)]
pub struct HoveredHex(pub Option<Hex>);

/// The board hex that was last clicked.
#[derive(Resource, Debug, Default, PartialEq, Eq)]
pub struct SelectedHex(pub Option<Hex>);

pub struct BoardViewPlugin;

impl Plugin for BoardViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HoveredHex>()
            .init_resource::<SelectedHex>()
            .add_systems(Startup, spawn_tiles)
            .add_systems(
                Update,
                (
                    sync_tiles.run_if(resource_changed::<Match>),
                    draw_outlines.after(Picking),
                ),
            );
    }
}

/// Center of a pointy-top hex. `r` grows downward on screen, so south is `-y`.
pub fn hex_to_world(hex: Hex, radius: f32) -> Vec2 {
    let (q, r) = (hex.q as f32, hex.r as f32);
    Vec2::new(3f32.sqrt() * (q + r / 2.0), -1.5 * r) * radius
}

/// The hex containing a world position. Inverse of [`hex_to_world`].
pub fn world_to_hex(world: Vec2, radius: f32) -> Hex {
    let r = -world.y / (1.5 * radius);
    let q = world.x / (3f32.sqrt() * radius) - r / 2.0;
    let s = -q - r;

    // Rounding can break `q + r + s == 0`, so recompute the axis that moved furthest.
    let (rounded_q, rounded_r, rounded_s) = (q.round(), r.round(), s.round());
    let (dq, dr, ds) = (
        (rounded_q - q).abs(),
        (rounded_r - r).abs(),
        (rounded_s - s).abs(),
    );
    let (q, r) = if dq > dr && dq > ds {
        (-rounded_r - rounded_s, rounded_r)
    } else if dr > ds {
        (rounded_q, -rounded_q - rounded_s)
    } else {
        (rounded_q, rounded_r)
    };
    Hex::new(q as i32, r as i32)
}

/// Corners of a pointy-top hexagon centered on the origin.
fn hex_corners(radius: f32) -> [Vec2; 6] {
    std::array::from_fn(|i| Vec2::from_angle((i as f32 + 0.5) * TAU / 6.0) * radius)
}

/// Filled pointy-top hexagon. Bevy puts a regular polygon's first corner at the top.
fn hex_mesh(radius: f32) -> Mesh {
    RegularPolygon::new(radius, 6).into()
}

/// Each tile is a base hexagon with a smaller one on top. Both vary by [`TileType`].
struct TileStyle {
    base: Color,
    core: Color,
    core_scale: f32,
}

fn tile_style(tile: TileType) -> TileStyle {
    let (base, core, core_scale) = match tile {
        TileType::Floor => (
            Color::srgb(0.13, 0.16, 0.24),
            Color::srgb(0.10, 0.13, 0.20),
            0.9,
        ),
        TileType::Wall => (
            Color::srgb(0.36, 0.41, 0.52),
            Color::srgb(0.56, 0.62, 0.74),
            0.75,
        ),
        TileType::CrackedWall => (
            Color::srgb(0.30, 0.26, 0.28),
            Color::srgb(0.55, 0.44, 0.40),
            0.5,
        ),
        TileType::Pit => (
            Color::srgb(0.24, 0.09, 0.34),
            Color::srgb(0.01, 0.0, 0.02),
            0.85,
        ),
        TileType::FuelCell => (
            Color::srgb(0.38, 0.12, 0.08),
            Color::srgb(1.0, 0.36, 0.14),
            0.45,
        ),
    };
    TileStyle {
        base,
        core,
        core_scale,
    }
}

#[derive(Component)]
struct TileBase(Hex);

#[derive(Component)]
struct TileCore(Hex);

/// Spawns the tile entities. [`sync_tiles`] gives them their look.
fn spawn_tiles(
    mut commands: Commands,
    current_match: Res<Match>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let mesh = meshes.add(hex_mesh(HEX_RADIUS - TILE_INSET));

    for (&hex, _) in current_match.board.iter() {
        commands.spawn((
            TileBase(hex),
            Mesh2d(mesh.clone()),
            MeshMaterial2d(materials.add(Color::BLACK)),
            Transform::from_translation(hex_to_world(hex, HEX_RADIUS).extend(0.0)),
            children![(
                TileCore(hex),
                Mesh2d(mesh.clone()),
                MeshMaterial2d(materials.add(Color::BLACK)),
                Transform::from_xyz(0.0, 0.0, 0.1),
            )],
        ));
    }
}

fn sync_tiles(
    current_match: Res<Match>,
    bases: Query<(&TileBase, &MeshMaterial2d<ColorMaterial>)>,
    mut cores: Query<(&TileCore, &MeshMaterial2d<ColorMaterial>, &mut Transform)>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let style_at = |hex| current_match.board.get_tile(hex).map(tile_style);

    for (tile, material) in &bases {
        if let Some(style) = style_at(tile.0)
            && let Some(mut material) = materials.get_mut(&material.0)
        {
            material.color = style.base;
        }
    }
    for (tile, material, mut transform) in &mut cores {
        if let Some(style) = style_at(tile.0)
            && let Some(mut material) = materials.get_mut(&material.0)
        {
            material.color = style.core;
            transform.scale = Vec2::splat(style.core_scale).extend(1.0);
        }
    }
}

fn draw_outlines(hovered: Res<HoveredHex>, selected: Res<SelectedHex>, mut gizmos: Gizmos) {
    let mut outline = |hex: Hex, radius: f32, color: Color| {
        let center = hex_to_world(hex, HEX_RADIUS);
        let corners = hex_corners(radius).map(|corner| center + corner);
        gizmos.linestrip_2d(corners.into_iter().chain([corners[0]]), color);
    };

    // The selection sits inside the hover outline so both stay visible on one hex.
    if let Some(hex) = selected.0 {
        outline(hex, HEX_RADIUS - 4.0, SELECTED_COLOR);
    }
    if let Some(hex) = hovered.0 {
        outline(hex, HEX_RADIUS, HOVER_COLOR);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{HexBoard, HexDir};

    #[test]
    fn world_to_hex_inverts_hex_to_world_across_the_arena() {
        let board = HexBoard::default_map();
        assert_eq!(board.iter().count(), 61);

        for (&hex, _) in board.iter() {
            assert_eq!(world_to_hex(hex_to_world(hex, HEX_RADIUS), HEX_RADIUS), hex);
        }
    }

    #[test]
    fn points_near_every_corner_and_edge_belong_to_their_hex() {
        for (&hex, _) in HexBoard::default_map().iter() {
            let center = hex_to_world(hex, HEX_RADIUS);
            let corners = hex_corners(HEX_RADIUS * 0.99);
            for (i, corner) in corners.into_iter().enumerate() {
                let edge_middle = (corner + corners[(i + 1) % 6]) / 2.0;
                assert_eq!(world_to_hex(center + corner, HEX_RADIUS), hex);
                assert_eq!(world_to_hex(center + edge_middle, HEX_RADIUS), hex);
            }
        }
    }

    #[test]
    fn directions_point_where_their_names_say() {
        let offset = |dir: HexDir| hex_to_world(dir.unit(), 1.0);

        assert!(offset(HexDir::East).x > 0.0 && offset(HexDir::East).y == 0.0);
        assert!(offset(HexDir::NorthEast).cmpgt(Vec2::ZERO).all());
        assert!(offset(HexDir::SouthWest).cmplt(Vec2::ZERO).all());
    }

    #[test]
    fn positions_far_outside_the_arena_are_out_of_bounds() {
        let board = HexBoard::default_map();
        for world in [Vec2::splat(1e30), Vec2::splat(-1e30), Vec2::X * 400.0] {
            assert!(!board.in_bounds(world_to_hex(world, HEX_RADIUS)));
        }
    }
}
