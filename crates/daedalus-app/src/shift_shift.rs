//! Detects a double tap of Shift (opens Search Everywhere).

use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_millis(400);

#[derive(Debug, Default)]
pub struct ShiftShift {
    shift_was_down: bool,
    /// Time of the last clean Shift release.
    last_tap: Option<Instant>,
    /// Another key or modifier was involved since Shift went down.
    dirty: bool,
}

impl ShiftShift {
    /// Feed one frame of input. `shift` is the Shift modifier state, `other`
    /// is true if any other key or modifier was active this frame.
    /// Returns true when a double tap completes.
    pub fn update(&mut self, shift: bool, other: bool, now: Instant) -> bool {
        let mut fired = false;
        if other {
            self.dirty = true;
            self.last_tap = None;
        }
        if shift && !self.shift_was_down {
            // Shift pressed.
            if !other {
                self.dirty = false;
            }
        } else if !shift && self.shift_was_down {
            // Shift released.
            if !self.dirty {
                match self.last_tap {
                    Some(t) if now.duration_since(t) <= WINDOW => {
                        fired = true;
                        self.last_tap = None;
                    }
                    _ => self.last_tap = Some(now),
                }
            }
            self.dirty = false;
        }
        self.shift_was_down = shift;
        fired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tap(d: &mut ShiftShift, t: Instant) -> bool {
        d.update(true, false, t);
        d.update(false, false, t + Duration::from_millis(40))
    }

    #[test]
    fn double_tap_fires_once() {
        let mut d = ShiftShift::default();
        let t0 = Instant::now();
        assert!(!tap(&mut d, t0));
        assert!(tap(&mut d, t0 + Duration::from_millis(200)));
        // A third tap starts a new sequence.
        assert!(!tap(&mut d, t0 + Duration::from_millis(300)));
    }

    #[test]
    fn slow_taps_do_not_fire() {
        let mut d = ShiftShift::default();
        let t0 = Instant::now();
        assert!(!tap(&mut d, t0));
        assert!(!tap(&mut d, t0 + Duration::from_millis(900)));
    }

    #[test]
    fn shift_with_another_key_does_not_count() {
        let mut d = ShiftShift::default();
        let t0 = Instant::now();
        assert!(!tap(&mut d, t0));
        // Shift+A typed in between.
        d.update(true, false, t0 + Duration::from_millis(100));
        d.update(true, true, t0 + Duration::from_millis(120));
        assert!(!d.update(false, false, t0 + Duration::from_millis(150)));
        assert!(!tap(&mut d, t0 + Duration::from_millis(250)));
    }
}
