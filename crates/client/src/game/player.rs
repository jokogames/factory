//! Local player (joystick / keyboard movement) and remote players.

use std::collections::HashMap;

use bevy::prelude::*;
use factory_shared::ids::{PlayerId, SessionId};
use factory_shared::protocol::{ClientMsg, TICK_HZ};

use super::monument::octahedron;
use super::{Bob, Spin, from_pos, to_pos};
use crate::AppState;
use crate::net::{Connection, GameWorld};
use crate::palette;

pub const SPEED: f32 = 16.0;
const HOVER: f32 = 1.4;

#[derive(Component)]
pub struct LocalPlayer {
    pub velocity: Vec3,
    pub heading: f32,
}

#[derive(Component)]
pub struct RemotePlayer {
    pub session: SessionId,
    pub target: Vec3,
    pub heading: f32,
}

/// Avatar body (visual), rotated to face the heading.
#[derive(Component)]
pub struct AvatarBody;

/// Name shown above an entity.
#[derive(Component)]
pub struct Nameplate(pub String);

/// Requested move direction (joystick or keyboard), length ≤ 1.
#[derive(Resource, Default)]
pub struct MoveInput(pub Vec2);

#[derive(Resource, Default)]
struct RemoteEntities(HashMap<SessionId, Entity>);

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MoveInput>()
            .init_resource::<RemoteEntities>()
            .add_systems(OnEnter(AppState::InGame), spawn_local_player)
            .add_systems(
                Update,
                (keyboard_input, move_local_player, send_state, sync_remote_players, move_remote_players)
                    .chain()
                    .run_if(in_state(AppState::InGame)),
            );
    }
}

pub fn spawn_avatar(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    id: PlayerId,
    pos: Vec3,
) -> Entity {
    let hue = id.hue();
    let core = materials.add(palette::neon_material(hue, 5.0));
    let shell = materials.add(palette::body_material(hue));
    let ring = materials.add(palette::neon_material((hue + 40.0) % 360.0, 3.0));
    commands
        .spawn((Transform::from_translation(pos), Visibility::default()))
        .with_children(|p| {
            p.spawn((AvatarBody, Transform::default(), Visibility::default())).with_children(|b| {
                b.spawn((
                    Mesh3d(meshes.add(octahedron(0.75))),
                    MeshMaterial3d(core),
                    Transform::from_xyz(0.0, HOVER, 0.0).with_scale(Vec3::new(1.0, 1.4, 1.0)),
                    Bob { base: HOVER, amplitude: 0.18, speed: 2.4, phase: 0.0 },
                    Spin { axis: Vec3::Y, speed: 1.5 },
                ));
                // Direction tip (forward = local -Z).
                b.spawn((
                    Mesh3d(meshes.add(Cone { radius: 0.3, height: 0.9 }.mesh().resolution(3))),
                    MeshMaterial3d(shell),
                    Transform::from_xyz(0.0, 0.35, -1.5)
                        .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                ));
            });
            p.spawn((
                Mesh3d(meshes.add(Torus::new(1.05, 1.18).mesh().minor_resolution(4).major_resolution(6))),
                MeshMaterial3d(ring),
                Transform::from_xyz(0.0, 0.05, 0.0),
                Spin { axis: Vec3::Y, speed: -0.6 },
            ));
        })
        .id()
}

fn spawn_local_player(
    mut commands: Commands,
    world: Res<GameWorld>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut remotes: ResMut<RemoteEntities>,
    profile: Res<crate::storage::Profile>,
) {
    remotes.0.clear();
    let Some(me) = world.me else { return };
    let e = spawn_avatar(&mut commands, &mut meshes, &mut materials, me, from_pos(world.start_pos, 0.0));
    commands.entity(e).insert((
        LocalPlayer { velocity: Vec3::ZERO, heading: 0.0 },
        Nameplate(profile.name.clone()),
        DespawnOnExit(AppState::InGame),
    ));
}

fn keyboard_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut input: ResMut<MoveInput>,
    mut had: Local<bool>,
    time: Res<Time>,
) {
    let mut v = Vec2::ZERO;
    // Dev tool: `FACTORY_AUTOMOVE=x,y` moves the player automatically after 3 s.
    if let Ok(dir) = std::env::var("FACTORY_AUTOMOVE")
        && let Some((x, y)) = dir.split_once(',')
        && time.elapsed_secs() > 3.0
    {
        v = Vec2::new(x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0));
    }
    if keys.any_pressed([KeyCode::KeyW, KeyCode::KeyZ, KeyCode::ArrowUp]) {
        v.y += 1.0;
    }
    if keys.any_pressed([KeyCode::KeyS, KeyCode::ArrowDown]) {
        v.y -= 1.0;
    }
    if keys.any_pressed([KeyCode::KeyA, KeyCode::KeyQ, KeyCode::ArrowLeft]) {
        v.x -= 1.0;
    }
    if keys.any_pressed([KeyCode::KeyD, KeyCode::ArrowRight]) {
        v.x += 1.0;
    }
    // The keyboard only overrides the joystick while in use.
    if v != Vec2::ZERO {
        input.0 = v.normalize();
        *had = true;
    } else if *had {
        input.0 = Vec2::ZERO;
        *had = false;
    }
}

fn move_local_player(
    time: Res<Time>,
    input: Res<MoveInput>,
    mut world: ResMut<GameWorld>,
    mut q: Query<(&mut Transform, &mut LocalPlayer, &Children)>,
    mut bodies: Query<&mut Transform, (With<AvatarBody>, Without<LocalPlayer>)>,
) {
    let Ok((mut t, mut p, children)) = q.single_mut() else {
        return;
    };
    if let Some(c) = world.correction.take() {
        t.translation = from_pos(c, 0.0);
        p.velocity = Vec3::ZERO;
    }
    let dt = time.delta_secs();
    // Screen: up = -Z (away), right = +X.
    let wanted = Vec3::new(input.0.x, 0.0, -input.0.y) * SPEED;
    let k = 1.0 - (-9.0 * dt).exp();
    p.velocity = p.velocity.lerp(wanted, k);
    t.translation += p.velocity * dt;
    if let Some(info) = &world.info {
        let r = Vec2::new(t.translation.x, t.translation.z).length();
        if r > info.radius {
            t.translation.x *= info.radius / r;
            t.translation.z *= info.radius / r;
        }
    }
    if p.velocity.length_squared() > 0.5 {
        let target = f32::atan2(-p.velocity.x, -p.velocity.z);
        let diff = (target - p.heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        p.heading += diff * (1.0 - (-12.0 * dt).exp());
    }
    for c in children.iter() {
        if let Ok(mut b) = bodies.get_mut(c) {
            b.rotation = Quat::from_rotation_y(p.heading);
        }
    }
}

fn send_state(
    time: Res<Time>,
    conn: Option<ResMut<Connection>>,
    q: Query<(&Transform, &LocalPlayer)>,
    mut acc: Local<f32>,
    mut last: Local<Option<(Vec3, f32)>>,
) {
    let (Some(mut conn), Ok((t, p))) = (conn, q.single()) else {
        return;
    };
    *acc += time.delta_secs();
    if *acc < 1.0 / TICK_HZ as f32 {
        return;
    }
    *acc = 0.0;
    let now = (t.translation, p.heading);
    if last.is_some_and(|(pos, h)| pos.distance_squared(now.0) < 1e-4 && (h - now.1).abs() < 1e-3) {
        return;
    }
    *last = Some(now);
    conn.send(&ClientMsg::State { pos: to_pos(t.translation), heading: p.heading });
}

fn sync_remote_players(
    mut commands: Commands,
    world: Res<GameWorld>,
    mut remotes: ResMut<RemoteEntities>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut q: Query<&mut RemotePlayer>,
) {
    if !world.is_changed() {
        return;
    }
    for (sid, snap) in &world.players {
        if *sid == world.session {
            continue;
        }
        let target = from_pos(snap.pos, 0.0);
        if let Some(e) = remotes.0.get(sid) {
            if let Ok(mut r) = q.get_mut(*e) {
                r.target = target;
                r.heading = snap.heading;
            }
            continue;
        }
        let e = spawn_avatar(&mut commands, &mut meshes, &mut materials, snap.id, target);
        commands.entity(e).insert((
            RemotePlayer { session: *sid, target, heading: snap.heading },
            Nameplate(snap.name.clone()),
            DespawnOnExit(AppState::InGame),
        ));
        remotes.0.insert(*sid, e);
    }
    remotes.0.retain(|sid, e| {
        let keep = world.players.contains_key(sid);
        if !keep {
            commands.entity(*e).despawn();
        }
        keep
    });
}

fn move_remote_players(
    time: Res<Time>,
    mut q: Query<(&mut Transform, &RemotePlayer, &Children)>,
    mut bodies: Query<&mut Transform, (With<AvatarBody>, Without<RemotePlayer>)>,
) {
    let k = 1.0 - (-10.0 * time.delta_secs()).exp();
    for (mut t, r, children) in &mut q {
        if t.translation.distance_squared(r.target) > 60.0 * 60.0 {
            t.translation = r.target;
        } else {
            t.translation = t.translation.lerp(r.target, k);
        }
        for c in children.iter() {
            if let Ok(mut b) = bodies.get_mut(c) {
                b.rotation = b.rotation.slerp(Quat::from_rotation_y(r.heading), k);
            }
        }
    }
}
