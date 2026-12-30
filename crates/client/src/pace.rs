//! How often the game is drawn, natively: 60 frames a second at most, 30 while another window has
//! the focus. Vertical sync is on besides (Bevy's default), so a 60 Hz screen sets the pace itself.
//! Only the drawing waits: what moves goes by the time elapsed. A browser paces its page by itself.

use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

const FOCUSED: u64 = 60;
const BACKGROUND: u64 = 30;

pub struct PacePlugin;

impl Plugin for PacePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Last, pace);
    }
}

fn pace(windows: Query<&Window, With<PrimaryWindow>>, mut next: Local<Option<Instant>>) {
    let focused = windows.single().is_ok_and(|window| window.focused);
    std::thread::sleep(wait(&mut next, Instant::now(), frame(focused)));
}

/// A frame's length, a hair under: at the screen's own rate, vertical sync alone sets the pace, and
/// the two never drift apart into a frame shown twice.
fn frame(focused: bool) -> Duration {
    let most = if focused { FOCUSED } else { BACKGROUND };
    Duration::from_nanos(995_000_000 / most)
}

/// How long to wait before the next frame. Late, it does not run after what was missed.
fn wait(next: &mut Option<Instant>, now: Instant, frame: Duration) -> Duration {
    let due = next.unwrap_or(now).max(now);
    *next = Some(due + frame);
    due - now
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_spaced_and_a_late_one_is_not_run_after() {
        let (start, frame) = (Instant::now(), frame(true));
        let mut next = None;
        assert_eq!(wait(&mut next, start, frame), Duration::ZERO);
        assert_eq!(wait(&mut next, start, frame), frame);
        let late = start + frame * 10;
        assert_eq!(wait(&mut next, late, frame), Duration::ZERO);
        assert_eq!(wait(&mut next, late, frame), frame);
    }

    #[test]
    fn half_as_many_in_the_background() {
        let rate = |focused| (1.0 / frame(focused).as_secs_f64()).round();
        assert_eq!((rate(true), rate(false)), (60.0, 30.0));
    }
}
