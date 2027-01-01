//! Ours (not retail), the browser build: when the server has been silent for a minute, which is when the Network widget
//! gets to 0%, the session is gone for good (the server drops it after as long). The world would stay up without anyone
//! in it, so the game ends and the page offers a new start (web/play.js vanaLost).

use std::time::Duration;

/// The server's silence after which it has dropped us too.
const GONE: Duration = Duration::from_secs(60);
/// How much of that the game has to have been running: after a computer's sleep the server gets this long to be heard.
const AWAKE: f32 = 10.0;

#[derive(Default)]
pub struct Silence(f32);

impl Silence {
    /// Each frame: `quiet` since the server's last packet, `dt` seconds since the last frame. Whether the session is gone.
    pub fn step(&mut self, quiet: Duration, dt: f32) -> bool {
        // A frame after a sleep counts as one, not as the whole night.
        self.0 = if quiet < Duration::from_secs(5) { 0.0 } else { self.0 + dt.min(1.0) };
        quiet >= GONE && self.0 >= AWAKE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &mut Silence, from: f32, to: f32) -> Option<f32> {
        let mut t = from;
        while t < to {
            if s.step(Duration::from_secs_f32(t), 0.2) {
                return Some(t);
            }
            t += 0.2;
        }
        None
    }

    #[test]
    fn gone_after_a_minute() {
        let at = run(&mut Silence::default(), 0.0, 100.0).unwrap();
        assert!((59.9..60.5).contains(&at), "{at}");
    }

    #[test]
    fn a_short_gap_is_not_the_end() {
        let mut s = Silence::default();
        assert_eq!(run(&mut s, 0.0, 55.0), None);
        assert_eq!(run(&mut s, 0.0, 55.0), None);
    }

    #[test]
    fn after_a_sleep_the_server_gets_time_to_answer() {
        let mut s = Silence::default();
        assert!(!s.step(Duration::from_secs(30000), 30000.0));
        assert_eq!(run(&mut s, 30000.0, 30005.0), None);
        assert!(!s.step(Duration::ZERO, 0.2));
        assert!(!s.step(Duration::from_secs(30000), 0.2));
        assert!(run(&mut s, 30000.0, 30015.0).is_some());
    }
}
