//! Factory — client.
//!
//! The same code serves Android (`cdylib` loaded by `NativeActivity`), desktop
//! (`factory` binary) and, later, the web.

// Bevy system queries are inherently long types.
#![allow(clippy::type_complexity)]

use crate::lang::t;
use bevy::prelude::*;
use bevy::window::WindowResized;

pub mod crash;
pub mod game;
pub mod lang;
pub mod logfile;
pub mod menu;
pub mod net;
#[cfg(not(target_arch = "wasm32"))]
mod pace;
pub mod palette;
pub mod report;
pub mod settings;
pub mod storage;
pub mod ui_kit;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod window_icon;

/// Application states.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AppState {
    #[default]
    Menu,
    Connecting,
    InGame,
}

#[bevy_main]
pub fn main() {
    run();
}

pub fn run() {
    let crash = crash::init();
    logfile::rotate();
    let mut graphics = settings::Graphics::load();
    let mut fallback = None;
    if crash.previous_crashed {
        // OpenGL ES is an opt-in choice: if it crashed, go back to Vulkan.
        if graphics.gl {
            graphics.gl = false;
            fallback = Some("moteur Vulkan réactivé");
        }
        graphics.save();
    }
    if crash.previous_crashed {
        let crashed_backend = if fallback.is_some() { "OpenGL ES" } else { "Vulkan" };
        let header = format!(
            "Factory v{} build {}\nMoteur au moment du plantage : {}\nErreur : {}\n",
            env!("CARGO_PKG_VERSION"),
            option_env!("FACTORY_BUILD").unwrap_or("dev"),
            crashed_backend,
            crash.message.as_deref().unwrap_or("(aucune panique Rust : plantage natif ou arrêt par le système)").trim()
        );
        // Never block here: until Bevy's event loop runs, Android's UI thread
        // waits on this thread for every lifecycle callback, so a slow logcat
        // read caused an ANR kill, hence another crash on the next launch.
        report::build(header);
    }
    let crash_notice = crash.previous_crashed.then(|| {
        let mut s = match &crash.message {
            Some(m) => {
                format!("{}\n{}", t("The app closed on an error:", "L'app s'est fermée sur une erreur :"), m.trim())
            }
            None => t("The app closed unexpectedly.", "L'app s'est fermée de façon inattendue.").to_string(),
        };
        if let Some(f) = fallback {
            s.push_str(&format!("\n→ {f}."));
        }
        s.push_str(t(
            "\nTap « Send the report » and paste it into the conversation.",
            "\nTouche « Envoyer le rapport » et colle-le dans la conversation.",
        ));
        s
    });
    let profile = storage::Profile::load_or_create();
    info!("Profile: {} ({})", profile.name, profile.secret.public_id().short());

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(TaskPoolPlugin { task_pool_options: task_pool_options() })
            .set(WindowPlugin {
                primary_window: Some(Window { title: "Factory".into(), resolution: window_size().into(), ..default() }),
                ..default()
            })
            .set(bevy::log::LogPlugin {
                filter: "info,wgpu=warn,wgpu_hal=warn,naga=warn,factory=debug".into(),
                custom_layer: logfile::layer,
                ..default()
            })
            .set(render_plugin(&graphics)),
    );
    // Embedded font (Inter, OFL): the default one lacks French accents and "·".
    if let Err(e) = app
        .world_mut()
        .resource_mut::<Assets<Font>>()
        .insert(AssetId::default(), Font::from_bytes(include_bytes!("../assets/fonts/Inter-SemiBold.otf").to_vec()))
    {
        warn!("Cannot install the embedded font: {e}");
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    app.add_plugins(window_icon::WindowIconPlugin);
    #[cfg(not(target_arch = "wasm32"))]
    app.add_plugins(pace::PacePlugin);
    app.insert_resource(profile)
        .insert_resource(crash.clone())
        .insert_resource(graphics)
        .insert_resource(net::MenuNotice(crash_notice))
        .insert_resource(ClearColor(palette::BACKGROUND))
        .init_state::<AppState>()
        .add_plugins((
            crash::CrashPlugin,
            settings::SettingsPlugin,
            net::NetPlugin,
            menu::MenuPlugin,
            game::GamePlugin,
            ui_kit::UiKitPlugin,
        ))
        .add_systems(Startup, game::camera::spawn_camera)
        .add_systems(Update, adapt_ui_scale)
        .run();
}

/// Bevy sizes its compute pool to every core: on an entry-level 8-core phone
/// that means many threads, each with its own stack and allocator cache, for a
/// game that does not need them.
fn task_pool_options() -> TaskPoolOptions {
    let mut options = TaskPoolOptions::default();
    if cfg!(target_os = "android") {
        options.max_total_threads = 4;
        options.compute.max_threads = 2;
        options.io.max_threads = 1;
        options.async_compute.max_threads = 1;
    }
    options
}

/// Desktop window size; `FACTORY_WINDOW=800x360` simulates a phone.
fn window_size() -> (u32, u32) {
    std::env::var("FACTORY_WINDOW")
        .ok()
        .and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))))
        .unwrap_or((540, 960))
}

fn render_plugin(graphics: &settings::Graphics) -> bevy::render::RenderPlugin {
    use bevy::render::settings::{Backends, RenderCreation, WgpuSettings};
    // Desktop picks its backend automatically.
    let mut wgpu = WgpuSettings::default();
    if cfg!(target_os = "android") {
        wgpu.backends = Some(if graphics.gl { Backends::GL } else { Backends::VULKAN });
    }
    info!("Render backends: {:?}", wgpu.backends);
    bevy::render::RenderPlugin { render_creation: RenderCreation::Automatic(Box::new(wgpu)), ..default() }
}

/// Scales the UI to the screen size (phone, tablet, desktop).
fn adapt_ui_scale(mut resized: MessageReader<WindowResized>, windows: Query<&Window>, mut scale: ResMut<UiScale>) {
    if resized.read().last().is_none() && scale.is_changed() {
        return;
    }
    if let Ok(w) = windows.single() {
        let short = w.width().min(w.height());
        if short > 0.0 {
            scale.0 = (short / 420.0).clamp(0.75, 2.5);
        }
    }
}
