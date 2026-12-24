//! Draws the mechs: silhouette, facing chevron and HP pips.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use super::board_view::{HEX_RADIUS, hex_to_world};
use crate::{
    sim::{HexDir, Mech, MechId, MechType, Team},
    state::Match,
};

const PIP_RADIUS: f32 = 2.6;
const PIP_SPACING: f32 = 7.0;
const PIP_HEIGHT: f32 = 25.0;
const PIP_FULL: Color = Color::srgb(0.45, 1.0, 0.55);
const PIP_EMPTY: Color = Color::srgb(0.30, 0.32, 0.38);
const CHEVRON_COLOR: Color = Color::WHITE;

/// Above the tiles.
const MECH_Z: f32 = 1.0;

pub struct MechViewPlugin;

impl Plugin for MechViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_mechs)
            .add_systems(Update, sync_mechs.run_if(resource_changed::<Match>));
    }
}

/// Root of one mech's entities. Never rotates, so the HP pips stay upright.
#[derive(Component)]
struct MechView(MechId);

/// The part that turns to face [`Mech::facing`].
#[derive(Component)]
struct MechHull(MechId);

#[derive(Component)]
struct HpPip {
    mech: MechId,
    index: i32,
}

fn team_color(team: Team) -> Color {
    match team {
        Team::Cyan => Color::srgb(0.10, 0.85, 0.95),
        Team::Amber => Color::srgb(1.0, 0.72, 0.10),
    }
}

/// Outline of a mech facing east, counterclockwise around the origin.
fn silhouette(mech_type: MechType) -> &'static [Vec2] {
    match mech_type {
        // Swept wings and a long barrel.
        MechType::RailStrider => {
            const {
                &[
                    Vec2::new(26.0, -3.0),
                    Vec2::new(26.0, 3.0),
                    Vec2::new(8.0, 4.0),
                    Vec2::new(4.0, 10.0),
                    Vec2::new(-14.0, 15.0),
                    Vec2::new(-9.0, 0.0),
                    Vec2::new(-14.0, -15.0),
                    Vec2::new(4.0, -10.0),
                    Vec2::new(8.0, -4.0),
                ]
            }
        }
        // Heavy block with a ram.
        MechType::Breacher => {
            const {
                &[
                    Vec2::new(19.0, -10.0),
                    Vec2::new(19.0, 10.0),
                    Vec2::new(11.0, 10.0),
                    Vec2::new(9.0, 16.0),
                    Vec2::new(-15.0, 16.0),
                    Vec2::new(-15.0, -16.0),
                    Vec2::new(9.0, -16.0),
                    Vec2::new(11.0, -10.0),
                ]
            }
        }
        MechType::Prism => {
            const {
                &[
                    Vec2::new(22.0, 0.0),
                    Vec2::new(-12.0, 18.0),
                    Vec2::new(-12.0, -18.0),
                ]
            }
        }
    }
}

/// Fills an outline with triangles that all meet at the origin.
/// Every point of the outline must be visible from the origin.
fn fan_mesh(outline: &[Vec2]) -> Mesh {
    let positions: Vec<[f32; 3]> = std::iter::once(Vec2::ZERO)
        .chain(outline.iter().copied())
        .map(|point| point.extend(0.0).to_array())
        .collect();
    let count = outline.len() as u32;
    let indices = (0..count)
        .flat_map(|i| [0, i + 1, (i + 1) % count + 1])
        .collect();

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_indices(Indices::U32(indices))
}

fn facing_rotation(facing: HexDir) -> Quat {
    Quat::from_rotation_z(hex_to_world(facing.unit(), 1.0).to_angle())
}

fn find_mech(current_match: &Match, id: MechId) -> Option<&Mech> {
    current_match.mechs.iter().find(|mech| mech.id == id)
}

/// Spawns the mech entities. [`sync_mechs`] places them and fills in their HP.
fn spawn_mechs(
    mut commands: Commands,
    current_match: Res<Match>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let chevron_mesh = meshes.add(Triangle2d::new(
        Vec2::new(33.0, 0.0),
        Vec2::new(28.0, 5.0),
        Vec2::new(28.0, -5.0),
    ));
    let chevron_material = materials.add(CHEVRON_COLOR);
    let pip_mesh = meshes.add(Circle::new(PIP_RADIUS));

    for mech in &current_match.mechs {
        commands
            .spawn((
                MechView(mech.id),
                Transform::from_xyz(0.0, 0.0, MECH_Z),
                Visibility::default(),
            ))
            .with_children(|root| {
                root.spawn((
                    MechHull(mech.id),
                    Mesh2d(meshes.add(fan_mesh(silhouette(mech.mech_type)))),
                    MeshMaterial2d(materials.add(team_color(mech.team))),
                    children![(
                        Mesh2d(chevron_mesh.clone()),
                        MeshMaterial2d(chevron_material.clone()),
                        Transform::from_xyz(0.0, 0.0, 0.1),
                    )],
                ));

                let first_x = -PIP_SPACING * (mech.max_hp - 1) as f32 / 2.0;
                for index in 0..mech.max_hp {
                    root.spawn((
                        HpPip {
                            mech: mech.id,
                            index,
                        },
                        Mesh2d(pip_mesh.clone()),
                        MeshMaterial2d(materials.add(PIP_FULL)),
                        Transform::from_xyz(first_x + PIP_SPACING * index as f32, PIP_HEIGHT, 0.2),
                    ));
                }
            });
    }
}

/// Destroyed mechs are hidden.
fn sync_mechs(
    current_match: Res<Match>,
    mut roots: Query<(&MechView, &mut Transform, &mut Visibility), Without<MechHull>>,
    mut hulls: Query<(&MechHull, &mut Transform)>,
    pips: Query<(&HpPip, &MeshMaterial2d<ColorMaterial>)>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    for (view, mut transform, mut visibility) in &mut roots {
        let mech = find_mech(&current_match, view.0).filter(|mech| mech.is_alive());
        *visibility = if mech.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if let Some(mech) = mech {
            transform.translation = hex_to_world(mech.pos, HEX_RADIUS).extend(MECH_Z);
        }
    }
    for (hull, mut transform) in &mut hulls {
        if let Some(mech) = find_mech(&current_match, hull.0) {
            transform.rotation = facing_rotation(mech.facing);
        }
    }
    for (pip, material) in &pips {
        if let Some(mech) = find_mech(&current_match, pip.mech)
            && let Some(mut material) = materials.get_mut(&material.0)
        {
            material.color = if pip.index < mech.hp {
                PIP_FULL
            } else {
                PIP_EMPTY
            };
        }
    }
}
