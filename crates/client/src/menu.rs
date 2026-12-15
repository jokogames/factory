//! Main menu: Solo, Host (LAN), Join (LAN / address).

use crate::lang::t;
use bevy::prelude::*;
use factory_shared::protocol::Monument;

use crate::AppState;
use crate::game::monument::spawn_monument;
use crate::net::{LanScan, MenuNotice, NetMode, connect};
use crate::palette::{self, ACCENT, ACCENT2};
use crate::settings::Graphics;
use crate::storage::Profile;
use crate::ui_kit::{UiAction, UiActionFired, button, key, small_button, text};
use factory_shared::sync::lock;

#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuScreen {
    #[default]
    Main,
    Join,
}

/// Address typed on the virtual keypad.
#[derive(Resource, Default)]
pub struct AddressInput(pub String);

#[derive(Component)]
struct MenuRoot;

#[derive(Component)]
struct AddressText;

#[derive(Component)]
struct LanList;

/// Optional public server, set at build time (`FACTORY_DEFAULT_SERVER`).
const DEFAULT_SERVER: Option<&str> = option_env!("FACTORY_DEFAULT_SERVER");

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuScreen>()
            .init_resource::<AddressInput>()
            .add_systems(OnEnter(AppState::Menu), (enter_menu, spawn_backdrop))
            .add_systems(OnExit(AppState::Menu), |scan: Res<LanScan>| scan.stop())
            .add_systems(OnEnter(AppState::Connecting), spawn_connecting)
            .add_systems(
                Update,
                (dev_autostart, handle_actions, rebuild_menu, refresh_address, refresh_lan_list)
                    .chain()
                    .run_if(in_state(AppState::Menu)),
            );
    }
}

fn enter_menu(mut screen: ResMut<MenuScreen>, mut addr: ResMut<AddressInput>, profile: Res<Profile>) {
    *screen = MenuScreen::Main;
    screen.set_changed();
    if addr.0.is_empty() {
        addr.0 = if profile.last_server.is_empty() { "192.168.1.".into() } else { profile.last_server.clone() };
    }
}

/// The player's monument as menu backdrop: its shape is unique and follows them across worlds.
fn spawn_backdrop(
    mut commands: Commands,
    profile: Res<Profile>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let id = profile.secret.public_id();
    let m = Monument { owner: id, owner_name: profile.name.clone(), pos: [0.0, 0.0], seed: id.0, created_at: 0 };
    let e = spawn_monument(&mut commands, &mut meshes, &mut materials, &m);
    commands.entity(e).insert(DespawnOnExit(AppState::Menu));
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(400.0, 400.0))),
        MeshMaterial3d(materials.add(StandardMaterial { base_color: palette::GROUND, unlit: true, ..default() })),
        Transform::from_xyz(0.0, -0.01, 0.0),
        DespawnOnExit(AppState::Menu),
    ));
}

fn spawn_connecting(mut commands: Commands) {
    commands.spawn((
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        DespawnOnExit(AppState::Connecting),
        children![text(t("Connecting…", "Connexion…"), 26.0, palette::pastel(ACCENT2))],
    ));
}

#[allow(clippy::too_many_arguments)]
fn handle_actions(
    mut commands: Commands,
    mut actions: MessageReader<UiActionFired>,
    mut screen: ResMut<MenuScreen>,
    mut addr: ResMut<AddressInput>,
    mut profile: ResMut<Profile>,
    mut notice: ResMut<MenuNotice>,
    mut next: ResMut<NextState<AppState>>,
    scan: Res<LanScan>,
    time: Res<Time>,
    mut graphics: ResMut<Graphics>,
) {
    for UiActionFired(action) in actions.read() {
        let now = time.elapsed_secs_f64();
        let go = |mode: NetMode,
                  commands: &mut Commands,
                  notice: &mut MenuNotice,
                  profile: &Profile,
                  next: &mut NextState<AppState>| {
            match connect(commands, profile, mode, now) {
                Ok(()) => {
                    notice.0 = None;
                    next.set(AppState::Connecting);
                }
                Err(e) => notice.0 = Some(e),
            }
        };
        match action {
            UiAction::Solo => go(NetMode::Solo, &mut commands, &mut notice, &profile, &mut next),
            UiAction::Host => go(NetMode::Host { lan_addr: None }, &mut commands, &mut notice, &profile, &mut next),
            UiAction::OpenJoin => {
                *screen = MenuScreen::Join;
                scan.start();
            }
            UiAction::Back => {
                *screen = MenuScreen::Main;
                scan.stop();
            }
            UiAction::Key(c) => {
                if addr.0.len() < 40 {
                    addr.0.push(*c);
                }
            }
            UiAction::Backspace => {
                addr.0.pop();
            }
            UiAction::Connect => {
                let a = addr.0.trim().to_string();
                if a.is_empty() {
                    continue;
                }
                profile.last_server = a.clone();
                profile.save();
                go(NetMode::Remote { url: a }, &mut commands, &mut notice, &profile, &mut next);
            }
            UiAction::ConnectTo(a) => {
                go(NetMode::Remote { url: a.clone() }, &mut commands, &mut notice, &profile, &mut next)
            }
            UiAction::ToggleBackend => {
                graphics.gl = !graphics.gl;
                graphics.save();
                notice.0 = Some(format!("{} : relance l'app pour l'appliquer.", graphics.backend_label()));
            }
            UiAction::ShareReport => {
                if let Err(e) = crate::report::share() {
                    notice.0 = Some(e);
                }
            }
            UiAction::LeaveGame => {}
        }
    }
}

fn rebuild_menu(
    mut commands: Commands,
    screen: Res<MenuScreen>,
    notice: Res<MenuNotice>,
    profile: Res<Profile>,
    addr: Res<AddressInput>,
    graphics: Res<Graphics>,
    roots: Query<Entity, With<MenuRoot>>,
) {
    if !screen.is_changed() && !notice.is_changed() && !graphics.is_changed() {
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }
    let hue = profile.secret.public_id().hue();

    let root = commands
        .spawn((
            MenuRoot,
            DespawnOnExit(AppState::Menu),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                // Portrait: menu in the lower half, monument above.
                justify_content: JustifyContent::FlexEnd,
                align_items: AlignItems::Center,
                padding: UiRect::new(Val::Px(16.0), Val::Px(16.0), Val::Px(16.0), Val::Px(56.0)),
                ..default()
            },
        ))
        .id();

    let header = vec![
        commands.spawn(text("Factory", 34.0, palette::pastel(ACCENT))).id(),
        commands
            .spawn(text(
                format!(
                    "{} · v{} ({})",
                    t("networked automation", "auto-usinage en réseau"),
                    env!("CARGO_PKG_VERSION"),
                    option_env!("FACTORY_BUILD").map(|b| format!("build {b}")).unwrap_or("dev".into())
                ),
                14.0,
                palette::TEXT_DIM,
            ))
            .id(),
        commands
            .spawn((
                text(format!("{} {}", t("Pilot:", "Pilote :"), profile.name), 15.0, palette::pastel(hue)),
                Node { margin: UiRect::bottom(Val::Px(12.0)), ..default() },
            ))
            .id(),
    ];
    if let Some(n) = &notice.0 {
        // Message panel at the top, outside the button flow.
        let panel = commands
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(10.0),
                    right: Val::Px(10.0),
                    left: Val::Px(10.0),
                    padding: UiRect::all(Val::Px(8.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(8.0)),
                    ..default()
                },
                BorderColor::all(palette::vivid(10.0)),
                BackgroundColor(Color::srgba(0.05, 0.02, 0.08, 0.85)),
                children![text(n.clone(), 11.0, palette::pastel(10.0))],
            ))
            .id();
        commands.entity(root).add_child(panel);
    }
    if *screen == MenuScreen::Join {
        // Keypad screen: keep room for the keys.
        for e in &header[1..] {
            commands.entity(*e).despawn();
        }
        commands.entity(root).add_child(header[0]);
    } else {
        commands.entity(root).add_children(&header);
    }

    match *screen {
        MenuScreen::Main => {
            let w = Val::Px(260.0);
            let b = [
                commands.spawn(button("Solo", ACCENT2, w, UiAction::Solo)).id(),
                commands
                    .spawn(button(t("Host (local network)", "Héberger (réseau local)"), 260.0, w, UiAction::Host))
                    .id(),
                commands.spawn(button(t("Join", "Rejoindre"), ACCENT, w, UiAction::OpenJoin)).id(),
            ];
            commands.entity(root).add_children(&b);
            // Settings: small buttons at the bottom right.
            let settings = commands
                .spawn(Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(8.0),
                    right: Val::Px(8.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    ..default()
                })
                .id();
            if crate::report::exists() {
                let e = commands
                    .spawn(small_button(t("Send the report", "Envoyer le rapport"), 10.0, UiAction::ShareReport))
                    .id();
                commands.entity(settings).add_child(e);
            }
            if cfg!(target_os = "android") {
                let e = commands.spawn(small_button(graphics.backend_label(), 200.0, UiAction::ToggleBackend)).id();
                commands.entity(settings).add_child(e);
            }
            commands.entity(root).add_child(settings);
        }
        MenuScreen::Join => {
            let row = commands
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::WrapReverse,
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(18.0),
                    row_gap: Val::Px(10.0),
                    ..default()
                })
                .id();

            // Left column: games found on the local network.
            let left =
                commands.spawn(Node { flex_direction: FlexDirection::Column, width: Val::Px(250.0), ..default() }).id();
            let title = commands.spawn(text(t("Local network", "Réseau local"), 16.0, palette::TEXT_DIM)).id();
            let list = commands.spawn((LanList, Node { flex_direction: FlexDirection::Column, ..default() })).id();
            let mut left_children = vec![title, list];
            if let Some(url) = DEFAULT_SERVER {
                left_children.push(
                    commands
                        .spawn(button(
                            t("Public server", "Serveur public"),
                            50.0,
                            Val::Px(240.0),
                            UiAction::ConnectTo(url.into()),
                        ))
                        .id(),
                );
            }
            left_children.push(commands.spawn(button(t("Back", "Retour"), 230.0, Val::Px(240.0), UiAction::Back)).id());
            commands.entity(left).add_children(&left_children);

            // Right column: address + keypad.
            let right = commands.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).id();
            let addr_box = commands
                .spawn((
                    Node {
                        width: Val::Px(182.0),
                        height: Val::Px(36.0),
                        padding: UiRect::horizontal(Val::Px(8.0)),
                        margin: UiRect::all(Val::Px(3.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        align_items: AlignItems::Center,
                        border_radius: BorderRadius::all(Val::Px(8.0)),
                        ..default()
                    },
                    BorderColor::all(palette::vivid(ACCENT2)),
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
                ))
                .with_children(|p| {
                    p.spawn((AddressText, text(addr.0.clone(), 17.0, palette::TEXT)));
                })
                .id();
            let mut kids = vec![addr_box];
            let rows = [['1', '2', '3'], ['4', '5', '6'], ['7', '8', '9'], ['.', '0', ':']];
            for r in rows {
                let row_e = commands.spawn(Node { flex_direction: FlexDirection::Row, ..default() }).id();
                for c in r {
                    let ke = commands.spawn(key(c.to_string(), ACCENT2, UiAction::Key(c))).id();
                    commands.entity(row_e).add_child(ke);
                }
                kids.push(row_e);
            }
            let last = commands.spawn(Node { flex_direction: FlexDirection::Row, ..default() }).id();
            let bs = commands.spawn(key("<", 10.0, UiAction::Backspace)).id();
            let ok = commands.spawn(button(t("Connect", "Connecter"), ACCENT, Val::Px(112.0), UiAction::Connect)).id();
            commands.entity(last).add_children(&[bs, ok]);
            kids.push(last);
            commands.entity(right).add_children(&kids);

            commands.entity(row).add_children(&[left, right]);
            commands.entity(root).add_child(row);
        }
    }
}

fn refresh_address(addr: Res<AddressInput>, mut q: Query<&mut Text, With<AddressText>>) {
    if addr.is_changed() {
        for mut t in &mut q {
            t.0 = if addr.0.is_empty() { " ".into() } else { addr.0.clone() };
        }
    }
}

fn refresh_lan_list(
    mut commands: Commands,
    scan: Res<LanScan>,
    lists: Query<(Entity, Option<&Children>), With<LanList>>,
    mut last: Local<Vec<(std::net::SocketAddr, String, u32)>>,
    mut timer: Local<f32>,
    time: Res<Time>,
) {
    *timer -= time.delta_secs();
    let Ok((list, children)) = lists.single() else {
        last.clear();
        return;
    };
    if *timer > 0.0 && children.is_some() {
        return;
    }
    *timer = 0.5;
    let current = lock(&scan.results).clone();
    if *last == current && children.is_some() {
        return;
    }
    *last = current.clone();
    commands.entity(list).despawn_related::<Children>();
    if current.is_empty() {
        let t = commands.spawn(text(t("Searching…", "Recherche…"), 14.0, palette::TEXT_DIM)).id();
        commands.entity(list).add_child(t);
    }
    for (addr, name, players) in current {
        let label = format!("{name} ({players})");
        let b = commands.spawn(button(label, ACCENT2, Val::Px(240.0), UiAction::ConnectTo(addr.to_string()))).id();
        commands.entity(list).add_child(b);
    }
}

/// Dev tool: `FACTORY_AUTOSTART=solo|host` starts a game right away.
fn dev_autostart(mut out: MessageWriter<UiActionFired>, mut done: Local<bool>) {
    if *done {
        return;
    }
    *done = true;
    match std::env::var("FACTORY_AUTOSTART").as_deref() {
        Ok("solo") => {
            out.write(UiActionFired(UiAction::Solo));
        }
        Ok("host") => {
            out.write(UiActionFired(UiAction::Host));
        }
        _ => {}
    }
}
