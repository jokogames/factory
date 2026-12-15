//! On-device crash diagnostics (no cable, no logcat).
//!
//! - A panic hook writes the message to `crash.txt` (app data directory).
//! - A `running.flag` marker exists while the app is in the foreground: if it is
//!   still there on next launch, the app died abruptly (panic or native graphics
//!   driver crash).
//!
//! On next launch, the menu shows the error and offers to share a report.

use std::path::PathBuf;

use bevy::prelude::*;
use bevy::window::AppLifecycle;

use crate::storage::data_dir;

fn crash_path() -> PathBuf {
    data_dir().join("crash.txt")
}

fn flag_path() -> PathBuf {
    data_dir().join("running.flag")
}

/// Startup analysis result.
#[derive(Resource, Clone, Debug, Default)]
pub struct CrashReport {
    /// The previous session ended abruptly.
    pub previous_crashed: bool,
    /// Panic message, if any.
    pub message: Option<String>,
}

/// Call first thing: installs the hook and inspects the previous session.
pub fn init() -> CrashReport {
    let _ = std::fs::create_dir_all(data_dir());
    redirect_stderr();
    let previous_crashed = flag_path().exists();
    let message = std::fs::read_to_string(crash_path()).ok().filter(|s| !s.trim().is_empty());
    if message.is_some() {
        let _ = std::fs::rename(crash_path(), data_dir().join("crash-last.txt"));
    }
    set_flag(true);

    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "panic".to_string()
        };
        let loc = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let text = format!(
            "v{} build {} · thread {thread}\n{loc}\n{msg}\n",
            env!("CARGO_PKG_VERSION"),
            option_env!("FACTORY_BUILD").unwrap_or("dev")
        );
        let _ = std::fs::write(crash_path(), text);
        previous(info);
    }));

    CrashReport { previous_crashed: previous_crashed || message.is_some(), message }
}

/// On Android stderr goes nowhere: send it to a file to keep Rust abort messages
/// (allocation failure, double panic…).
fn redirect_stderr() {
    let dir = data_dir();
    let _ = std::fs::rename(dir.join("stderr.txt"), dir.join("stderr-prev.txt"));
    #[cfg(target_os = "android")]
    {
        use std::os::fd::IntoRawFd;
        if let Ok(f) = std::fs::File::create(dir.join("stderr.txt")) {
            let fd = f.into_raw_fd();
            // SAFETY: `fd` is a valid, owned descriptor we leak on purpose; dup2
            // onto fd 2 has no memory-safety implications.
            unsafe {
                libc::dup2(fd, 2);
            }
        }
    }
}

fn set_flag(on: bool) {
    if on {
        let _ = std::fs::write(flag_path(), b"1");
    } else {
        let _ = std::fs::remove_file(flag_path());
    }
}

pub struct CrashPlugin;

impl Plugin for CrashPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (track_lifecycle, log_window_events)).add_systems(Last, on_exit);
    }
}

/// Going to the background is not a crash: remove the marker, since Android
/// often kills background apps without notice.
fn track_lifecycle(mut events: MessageReader<AppLifecycle>, time: Res<Time<Real>>) {
    for e in events.read() {
        info!("Lifecycle: {e:?} at {:.2}s", time.elapsed_secs());
        match e {
            AppLifecycle::WillSuspend | AppLifecycle::Suspended => set_flag(false),
            AppLifecycle::WillResume | AppLifecycle::Running => set_flag(true),
            AppLifecycle::Idle => {}
        }
    }
}

fn on_exit(mut exit: MessageReader<AppExit>) {
    if exit.read().next().is_some() {
        set_flag(false);
    }
}

/// Logs window events (creation, resize, close).
fn log_window_events(
    time: Res<Time<Real>>,
    mut created: MessageReader<bevy::window::WindowCreated>,
    mut resized: MessageReader<bevy::window::WindowResized>,
    mut closed: MessageReader<bevy::window::WindowClosed>,
    mut destroyed: MessageReader<bevy::window::WindowDestroyed>,
    mut exit: MessageReader<AppExit>,
) {
    let t = time.elapsed_secs();
    for _ in created.read() {
        info!("Window created at {t:.2}s");
    }
    for e in resized.read() {
        info!("Window resized to {}x{} at {t:.2}s", e.width, e.height);
    }
    for _ in closed.read() {
        warn!("Window closed at {t:.2}s");
    }
    for _ in destroyed.read() {
        warn!("Window destroyed at {t:.2}s");
    }
    for e in exit.read() {
        warn!("AppExit {e:?} at {t:.2}s");
    }
}
