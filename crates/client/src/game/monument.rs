//! Origin monument: the unique structure marking a player's original spawn
//! point. Its shape derives from its seed (hence from the player): no two players
//! share the same monument.

use std::collections::HashMap;

use bevy::prelude::*;
use factory_shared::ids::PlayerId;
use factory_shared::protocol::Monument;
use factory_shared::rng::Rng;

use super::{Bob, Pulse, Spin};
use crate::AppState;
use crate::net::GameWorld;
use crate::palette;

/// Monument root marker.
#[derive(Component)]
pub struct MonumentRoot {
    pub owner: PlayerId,
    pub name: String,
}

#[derive(Resource, Default)]
pub struct SpawnedMonuments(pub HashMap<PlayerId, Entity>);

pub struct MonumentPlugin;

impl Plugin for MonumentPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SpawnedMonuments>()
            .add_systems(OnEnter(AppState::InGame), |mut s: ResMut<SpawnedMonuments>| s.0.clear())
            .add_systems(Update, sync_monuments.run_if(in_state(AppState::InGame)));
    }
}

fn sync_monuments(
    mut commands: Commands,
    world: Res<GameWorld>,
    mut spawned: ResMut<SpawnedMonuments>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !world.is_changed() {
        return;
    }
    for (owner, m) in &world.monuments {
        if spawned.0.contains_key(owner) {
            continue;
        }
        let e = spawn_monument(&mut commands, &mut meshes, &mut materials, m);
        commands.entity(e).insert(DespawnOnExit(AppState::InGame));
        spawned.0.insert(*owner, e);
    }
}

/// Central crystal shape.
#[derive(Clone, Copy, Debug)]
enum Core {
    Icosa,
    Octa,
    Cube,
    Tetra,
}

/// Builds the monument and returns its root entity.
pub fn spawn_monument(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    m: &Monument,
) -> Entity {
    let mut rng = Rng::new(m.seed);
    let hue = m.owner.hue();
    let hue2 = (hue + rng.range_f32(40.0, 160.0) * if rng.chance(0.5) { 1.0 } else { -1.0 }).rem_euclid(360.0);

    let sides = rng.range_u32(3, 8);
    let tiers = rng.range_u32(2, 4);
    let pillar_count = if rng.chance(0.25) { sides * 2 } else { sides };
    // 0 uniform, 1 spiral, 2 alternating.
    let pillar_style = rng.range_u32(0, 2);
    let core = match rng.range_u32(0, 3) {
        0 => Core::Icosa,
        1 => Core::Octa,
        2 => Core::Cube,
        _ => Core::Tetra,
    };
    let ring_count = rng.range_u32(1, 3);
    let twist = std::f32::consts::PI / sides as f32;

    let body = materials.add(palette::body_material(hue));
    let body2 = materials.add(palette::body_material(hue2));
    let neon = materials.add(palette::neon_material(hue, 6.0));
    let neon2 = materials.add(palette::neon_material(hue2, 5.0));
    let core_mat = materials.add(palette::neon_material(hue, 9.0));
    let beam_mat = materials.add(palette::transparent_neon(hue, 1.4, 0.25));

    let root = commands
        .spawn((
            MonumentRoot { owner: m.owner, name: m.owner_name.clone() },
            Transform::from_xyz(m.pos[0], 0.0, m.pos[1]),
            Visibility::default(),
        ))
        .id();
    let mut children = Vec::new();

    // Base: stacked shrinking prisms with alternating rotation.
    let mut y = 0.0;
    let mut radius = rng.range_f32(5.5, 7.0);
    for i in 0..tiers {
        let h = rng.range_f32(0.5, 1.1);
        let mesh = meshes.add(Cylinder::new(radius, h).mesh().resolution(sides));
        let mat = if i % 2 == 0 { body.clone() } else { body2.clone() };
        children.push(
            commands
                .spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(mat),
                    Transform::from_xyz(0.0, y + h / 2.0, 0.0).with_rotation(Quat::from_rotation_y(twist * i as f32)),
                ))
                .id(),
        );
        // Neon trim on the top edge.
        let edge = meshes
            .add(Torus::new(radius - 0.08, radius + 0.08).mesh().minor_resolution(4).major_resolution(sides as usize));
        children.push(
            commands
                .spawn((
                    Mesh3d(edge),
                    MeshMaterial3d(if i % 2 == 0 { neon.clone() } else { neon2.clone() }),
                    Transform::from_xyz(0.0, y + h, 0.0)
                        .with_rotation(Quat::from_rotation_y(twist * i as f32 + std::f32::consts::PI / sides as f32)),
                ))
                .id(),
        );
        y += h;
        radius *= rng.range_f32(0.62, 0.8);
    }
    let top = y;

    // Pillars around the base.
    let pillar_r = rng.range_f32(0.25, 0.45);
    let ring_radius = rng.range_f32(4.2, 6.0);
    let base_h = rng.range_f32(2.5, 5.0);
    let pillar_mesh_sides = rng.range_u32(3, 6);
    for i in 0..pillar_count {
        let a = i as f32 / pillar_count as f32 * std::f32::consts::TAU + twist;
        let h = match pillar_style {
            0 => base_h,
            1 => base_h * (0.5 + i as f32 / pillar_count as f32),
            _ => {
                if i % 2 == 0 {
                    base_h
                } else {
                    base_h * 0.55
                }
            }
        };
        let (x, z) = (a.cos() * ring_radius, a.sin() * ring_radius);
        let mesh = meshes.add(Cylinder::new(pillar_r, h).mesh().resolution(pillar_mesh_sides));
        children.push(
            commands.spawn((Mesh3d(mesh), MeshMaterial3d(body2.clone()), Transform::from_xyz(x, h / 2.0, z))).id(),
        );
        let cap = meshes.add(Cuboid::from_length(pillar_r * 1.7));
        children.push(
            commands
                .spawn((
                    Mesh3d(cap),
                    MeshMaterial3d(neon2.clone()),
                    Transform::from_xyz(x, h + 0.35, z).with_rotation(Quat::from_rotation_y(a)),
                    Bob { base: h + 0.35, amplitude: 0.12, speed: 1.6, phase: i as f32 * 0.7 },
                    Spin { axis: Vec3::Y, speed: 0.8 },
                ))
                .id(),
        );
    }

    // Floating crystal in the center.
    let core_size = rng.range_f32(1.2, 1.9);
    let core_mesh = match core {
        Core::Icosa => meshes.add(Sphere::new(core_size).mesh().ico(0).unwrap_or_else(|_| octahedron(core_size))),
        Core::Octa => meshes.add(octahedron(core_size)),
        Core::Cube => meshes.add(Cuboid::from_length(core_size * 1.3)),
        Core::Tetra => meshes.add(Tetrahedron::default().mesh().build().scaled_by(Vec3::splat(core_size * 1.6))),
    };
    let core_y = top + 3.2;
    children.push(
        commands
            .spawn((
                Mesh3d(core_mesh),
                MeshMaterial3d(core_mat),
                Transform::from_xyz(0.0, core_y, 0.0).with_rotation(Quat::from_rotation_x(0.4)),
                Bob { base: core_y, amplitude: 0.35, speed: 1.1, phase: 0.0 },
                Spin { axis: Vec3::new(0.2, 1.0, 0.1).normalize(), speed: 0.9 },
            ))
            .id(),
    );

    // Rings orbiting the crystal.
    for i in 0..ring_count {
        let r = core_size + 1.0 + i as f32 * 0.7;
        let mesh = meshes.add(Torus::new(r - 0.06, r + 0.06).mesh().minor_resolution(6).major_resolution(48));
        let tilt = rng.range_f32(0.3, 1.3);
        let axis =
            Quat::from_rotation_y(rng.range_f32(0.0, std::f32::consts::TAU)) * Vec3::new(tilt.sin(), tilt.cos(), 0.0);
        children.push(
            commands
                .spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(if i % 2 == 0 { neon.clone() } else { neon2.clone() }),
                    Transform::from_xyz(0.0, core_y, 0.0).with_rotation(Quat::from_rotation_arc(Vec3::Y, axis)),
                    Spin {
                        axis: axis.normalize(),
                        speed: rng.range_f32(0.4, 1.2) * if i % 2 == 0 { 1.0 } else { -1.0 },
                    },
                ))
                .id(),
        );
    }

    // Glowing circle on the ground.
    let ground_r = ring_radius + 2.2;
    children.push(
        commands
            .spawn((
                Mesh3d(
                    meshes.add(
                        Torus::new(ground_r - 0.07, ground_r + 0.07).mesh().minor_resolution(4).major_resolution(64),
                    ),
                ),
                MeshMaterial3d(neon.clone()),
                Transform::from_xyz(0.0, 0.03, 0.0),
                Pulse { base: Vec3::ONE, amount: 0.02, speed: 1.5 },
            ))
            .id(),
    );

    // Vertical beam, visible from afar to find one's origin.
    let beam_h = 90.0;
    children.push(
        commands
            .spawn((
                Mesh3d(meshes.add(Cylinder::new(0.35, beam_h).mesh().resolution(sides))),
                MeshMaterial3d(beam_mat),
                Transform::from_xyz(0.0, core_y + beam_h / 2.0, 0.0),
            ))
            .id(),
    );

    commands.entity(root).add_children(&children);
    root
}

/// Octahedron (square-based double pyramid).
pub fn octahedron(size: f32) -> Mesh {
    let top = Cone { radius: size, height: size }.mesh().resolution(4).build().translated_by(Vec3::Y * size / 2.0);
    let bottom = Cone { radius: size, height: size }
        .mesh()
        .resolution(4)
        .build()
        .rotated_by(Quat::from_rotation_x(std::f32::consts::PI))
        .translated_by(Vec3::NEG_Y * size / 2.0);
    let mut m = top;
    m.merge(&bottom).ok();
    m
}
