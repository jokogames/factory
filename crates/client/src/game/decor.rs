//! Procedural scenery (chunks around the player) and neon ground grid.

use std::collections::HashMap;

use bevy::prelude::*;
use factory_shared::worldgen::{self, CHUNK_SIZE, FeatureKind};

use super::player::LocalPlayer;
use super::{Bob, Spin};
use crate::AppState;
use crate::net::GameWorld;
use crate::palette;

const VIEW_CHUNKS: i32 = 3;
const GRID_STEP: f32 = 8.0;
const GRID_HALF: f32 = 88.0;

#[derive(Resource, Default)]
struct DecorState {
    loaded: HashMap<(i32, i32), Entity>,
    meshes: Option<DecorMeshes>,
    materials: HashMap<u16, (Handle<StandardMaterial>, Handle<StandardMaterial>)>,
}

#[derive(Clone)]
struct DecorMeshes {
    crystal: Handle<Mesh>,
    block: Handle<Mesh>,
    ring: Handle<Mesh>,
    shard: Handle<Mesh>,
}

#[derive(Component)]
struct Ground;

pub struct DecorPlugin;

impl Plugin for DecorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DecorState>()
            .add_systems(OnEnter(AppState::InGame), setup_ground)
            .add_systems(OnExit(AppState::InGame), |mut s: ResMut<DecorState>| s.loaded.clear())
            .add_systems(Update, (stream_chunks, follow_ground, draw_grid).run_if(in_state(AppState::InGame)));
    }
}

fn setup_ground(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut state: ResMut<DecorState>,
) {
    commands.spawn((
        Ground,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(600.0, 600.0))),
        MeshMaterial3d(materials.add(StandardMaterial { base_color: palette::GROUND, unlit: true, ..default() })),
        Transform::from_xyz(0.0, -0.02, 0.0),
        DespawnOnExit(AppState::InGame),
    ));
    if state.meshes.is_none() {
        state.meshes = Some(DecorMeshes {
            crystal: meshes.add(super::monument::octahedron(0.6)),
            block: meshes.add(Cuboid::new(1.6, 0.8, 1.6)),
            ring: meshes.add(Torus::new(1.0, 1.15).mesh().minor_resolution(4).major_resolution(24)),
            shard: meshes.add(Cone { radius: 0.5, height: 1.4 }.mesh().resolution(4)),
        });
    }
}

fn follow_ground(
    player: Query<&Transform, (With<LocalPlayer>, Without<Ground>)>,
    mut ground: Query<&mut Transform, With<Ground>>,
) {
    if let (Ok(p), Ok(mut g)) = (player.single(), ground.single_mut()) {
        g.translation.x = (p.translation.x / 50.0).round() * 50.0;
        g.translation.z = (p.translation.z / 50.0).round() * 50.0;
    }
}

fn materials_for(
    state: &mut DecorState,
    materials: &mut Assets<StandardMaterial>,
    hue: f32,
) -> (Handle<StandardMaterial>, Handle<StandardMaterial>) {
    let key = (hue / 10.0) as u16 % 36;
    state
        .materials
        .entry(key)
        .or_insert_with(|| {
            let h = key as f32 * 10.0;
            (materials.add(palette::body_material(h)), materials.add(palette::neon_material(h, 3.5)))
        })
        .clone()
}

fn stream_chunks(
    mut commands: Commands,
    world: Res<GameWorld>,
    player: Query<&Transform, With<LocalPlayer>>,
    mut state: ResMut<DecorState>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut center: Local<Option<(i32, i32)>>,
) {
    let (Ok(p), Some(info), Some(m)) = (player.single(), world.info.as_ref(), state.meshes.clone()) else {
        *center = None;
        return;
    };
    let c = worldgen::chunk_of([p.translation.x, p.translation.z]);
    if *center == Some(c) && !world.is_changed() {
        return;
    }
    *center = Some(c);

    // Unload far chunks.
    state.loaded.retain(|(x, y), e| {
        let keep = (x - c.0).abs() <= VIEW_CHUNKS + 1 && (y - c.1).abs() <= VIEW_CHUNKS + 1;
        if !keep {
            commands.entity(*e).despawn();
        }
        keep
    });

    let monuments: Vec<[f32; 2]> = world.monuments.values().map(|m| m.pos).collect();
    for cx in c.0 - VIEW_CHUNKS..=c.0 + VIEW_CHUNKS {
        for cy in c.1 - VIEW_CHUNKS..=c.1 + VIEW_CHUNKS {
            if state.loaded.contains_key(&(cx, cy)) {
                continue;
            }
            let root =
                commands.spawn((Transform::default(), Visibility::default(), DespawnOnExit(AppState::InGame))).id();
            for f in worldgen::chunk_features(info.seed, cx, cy) {
                // Keep the area around monuments clear.
                if monuments.iter().any(|m| factory_shared::dist2(*m, f.pos) < 16.0 * 16.0) {
                    continue;
                }
                let (body, neon) = materials_for(&mut state, &mut materials, f.hue);
                let base = Transform::from_xyz(f.pos[0], 0.0, f.pos[1])
                    .with_rotation(Quat::from_rotation_y(f.rotation))
                    .with_scale(Vec3::splat(f.size));
                let child = match f.kind {
                    FeatureKind::Crystal => {
                        let y = 1.0 * f.size;
                        commands
                            .spawn((
                                Mesh3d(m.crystal.clone()),
                                MeshMaterial3d(neon),
                                base.with_translation(Vec3::new(f.pos[0], y, f.pos[1])),
                                Bob { base: y, amplitude: 0.15, speed: 1.3, phase: f.rotation },
                                Spin { axis: Vec3::Y, speed: 0.5 },
                            ))
                            .id()
                    }
                    FeatureKind::Block => commands
                        .spawn((
                            Mesh3d(m.block.clone()),
                            MeshMaterial3d(body),
                            base.with_translation(Vec3::new(f.pos[0], 0.4 * f.size, f.pos[1])),
                        ))
                        .id(),
                    FeatureKind::Ring => commands
                        .spawn((
                            Mesh3d(m.ring.clone()),
                            MeshMaterial3d(neon),
                            base.with_translation(Vec3::new(f.pos[0], 0.05, f.pos[1])),
                        ))
                        .id(),
                    FeatureKind::Shards => {
                        let parent = commands.spawn((base, Visibility::default())).id();
                        let mut rng = factory_shared::rng::Rng::new(f.seed);
                        for i in 0..rng.range_u32(3, 5) {
                            let a = i as f32 * 2.1 + rng.range_f32(0.0, 1.0);
                            let d = rng.range_f32(0.4, 1.4);
                            let s = rng.range_f32(0.6, 1.3);
                            let mat = if i == 0 { neon.clone() } else { body.clone() };
                            let shard = commands
                                .spawn((
                                    Mesh3d(m.shard.clone()),
                                    MeshMaterial3d(mat),
                                    Transform::from_xyz(a.cos() * d, 0.7 * s, a.sin() * d).with_scale(Vec3::splat(s)),
                                ))
                                .id();
                            commands.entity(parent).add_child(shard);
                        }
                        parent
                    }
                };
                commands.entity(root).add_child(child);
            }
            state.loaded.insert((cx, cy), root);
        }
    }
}

fn draw_grid(mut gizmos: Gizmos, world: Res<GameWorld>, player: Query<&Transform, With<LocalPlayer>>) {
    let (Ok(p), Some(info)) = (player.single(), world.info.as_ref()) else {
        return;
    };
    let c = p.translation;
    let hue = worldgen::region_hue(info.seed, [c.x, c.z]);
    let minor = {
        let l: LinearRgba = Color::hsl(hue, 0.6, 0.6).into();
        LinearRgba::new(l.red * 0.35, l.green * 0.35, l.blue * 0.35, 0.55)
    };
    let major = palette::glow(hue, 1.6).with_alpha(0.9);
    let clear = |c: LinearRgba| c.with_alpha(0.0);
    let y = 0.01;
    let x0 = ((c.x - GRID_HALF) / GRID_STEP).floor() as i32;
    let x1 = ((c.x + GRID_HALF) / GRID_STEP).ceil() as i32;
    let z0 = ((c.z - GRID_HALF) / GRID_STEP).floor() as i32;
    let z1 = ((c.z + GRID_HALF) / GRID_STEP).ceil() as i32;
    let per_chunk = (CHUNK_SIZE / GRID_STEP) as i32;
    for i in x0..=x1 {
        let x = i as f32 * GRID_STEP;
        let col = if i.rem_euclid(per_chunk) == 0 { major } else { minor };
        let mid = Vec3::new(x, y, c.z);
        let fade = 1.0 - ((x - c.x).abs() / GRID_HALF).min(1.0);
        let col = col.with_alpha(col.alpha * fade);
        gizmos.line_gradient(mid, Vec3::new(x, y, c.z - GRID_HALF), col, clear(col));
        gizmos.line_gradient(mid, Vec3::new(x, y, c.z + GRID_HALF * 0.6), col, clear(col));
    }
    for j in z0..=z1 {
        let z = j as f32 * GRID_STEP;
        let col = if j.rem_euclid(per_chunk) == 0 { major } else { minor };
        let mid = Vec3::new(c.x, y, z);
        let fade = 1.0 - ((z - c.z).abs() / GRID_HALF).min(1.0);
        let col = col.with_alpha(col.alpha * fade);
        gizmos.line_gradient(mid, Vec3::new(c.x - GRID_HALF, y, z), col, clear(col));
        gizmos.line_gradient(mid, Vec3::new(c.x + GRID_HALF, y, z), col, clear(col));
    }
}
