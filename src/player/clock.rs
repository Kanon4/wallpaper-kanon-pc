//! Decides when the next frame appears, and waits for that moment.
//!
//! The wallpaper has no sound to stay in step with, so the plan is relaxed:
//! after a hiccup it carries on from now instead of rushing to catch up.
//!
//! Some computers do not show frames as fast as the video has them, because of
//! a 30 Hz television or a frame limiter in the settings of the driver. The
//! driver then makes us wait, and NVIDIA's waits by running in circles: that
//! alone took 57 % of a processor core. So we never let it come to that. We
//! arrive a little later, or leave frames out.

use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Threading::*;
use windows::core::Result;

pub struct Clock {
    timer: HANDLE,
    plan: Plan,
}

impl Clock {
    pub fn new() -> Result<Self> {
        let create = |flags| unsafe { CreateWaitableTimerExW(None, None, flags, TIMER_ALL_ACCESS.0) };
        // The precise timer exists since Windows 10 1803.
        let timer = create(CREATE_WAITABLE_TIMER_HIGH_RESOLUTION).or_else(|_| create(0))?;
        Ok(Self { timer, plan: Plan::new(Instant::now()) })
    }

    /// False if the next frame would come too early for this computer.
    pub fn has_room_for_next(&self) -> bool {
        self.plan.has_room_for_next()
    }

    /// Sleeps until the next frame is due, or until `bell` rings.
    pub fn wait(&self, bell: HANDLE) {
        let left = self.plan.due.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        // Negative means "from now on", counted in 100 ns.
        let relative = -(left.as_nanos() as i64 / 100);
        unsafe {
            if SetWaitableTimer(self.timer, &relative, 0, None, None, false).is_ok() {
                WaitForMultipleObjects(&[bell, self.timer], false, INFINITE);
            }
        }
    }

    /// Runs `show`, which hands the frame to the driver, and learns from how
    /// long that takes.
    pub fn watch(&mut self, show: impl FnOnce() -> Result<()>) -> Result<()> {
        let start = Instant::now();
        show()?;
        self.plan.on_shown(start, Instant::now());
        Ok(())
    }

    /// The next frame follows after `duration`, counted in 100 ns.
    pub fn advance(&mut self, duration: u32) {
        self.plan.advance(Duration::from_nanos(duration as u64 * 100), Instant::now());
    }

    /// After a pause.
    pub fn restart(&mut self) {
        self.plan = Plan::new(Instant::now());
    }
}

/// The thinking part of the clock. It never asks for the time itself, so that
/// the tests can.
struct Plan {
    /// When the next frame should appear.
    due: Instant,
    /// When the last one appeared.
    shown: Instant,
    /// How many frames in a row had to wait in the driver.
    held_back: u32,
    /// The smallest distance between two frames that this computer allows, and
    /// how long we believe that before we try again.
    limit: Option<(Duration, Instant)>,
}

impl Plan {
    /// Handing a frame to the driver normally takes a quarter of this.
    const HELD_BACK: Duration = Duration::from_millis(1);
    /// One slow frame can have many reasons. This many in a row have only one.
    const PROOF: u32 = 3;
    const BELIEVE_FOR: Duration = Duration::from_secs(10);

    fn new(now: Instant) -> Self {
        Self { due: now, shown: now, held_back: 0, limit: None }
    }

    fn has_room_for_next(&self) -> bool {
        /// Being held back this shortly is cheaper than losing a frame.
        const TOLERANCE: Duration = Duration::from_millis(2);
        match self.limit {
            Some((gap, until)) if self.due < until => self.due + TOLERANCE >= self.shown + gap,
            _ => true,
        }
    }

    fn on_shown(&mut self, start: Instant, end: Instant) {
        let gap = end - self.shown;
        self.shown = end;
        if end - start < Self::HELD_BACK {
            self.held_back = 0;
            return;
        }
        // Next time arrive when the driver is ready.
        self.due = end;
        self.held_back = self.held_back.saturating_add(1);
        if self.held_back >= Self::PROOF || self.limit.is_some() {
            self.limit = Some((gap, end + Self::BELIEVE_FOR));
        }
    }

    fn advance(&mut self, duration: Duration, now: Instant) {
        self.due = (self.due + duration).max(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(milliseconds: f64) -> Duration {
        Duration::from_nanos((milliseconds * 1e6) as u64)
    }

    struct Result {
        shown: u32,
        /// All the time we were stuck in the driver.
        stuck: Duration,
        /// How long the whole video took.
        length: Duration,
    }

    /// Plays `frames` frames on a computer that needs `gap` between two of them.
    fn play(frames: u32, duration: Duration, gap: Duration) -> Result {
        let begin = Instant::now();
        let (mut now, mut plan) = (begin + ms(20.0), Plan::new(begin));
        let mut ready = now;
        let mut result = Result { shown: 0, stuck: Duration::ZERO, length: Duration::ZERO };
        for _ in 0..frames {
            now += ms(0.2); // decoding
            if plan.has_room_for_next() {
                now = now.max(plan.due);
                let start = now;
                now = now.max(ready) + ms(0.2);
                ready = now + gap - ms(0.2);
                result.stuck += now - start - ms(0.2);
                result.shown += 1;
                plan.on_shown(start, now);
            }
            plan.advance(duration, now);
        }
        result.length = now - begin;
        result
    }

    #[test]
    fn normally_every_frame_is_shown_on_time() {
        let result = play(600, ms(16.667), ms(4.2));
        assert_eq!(result.shown, 600);
        assert!(result.stuck < ms(5.0), "stuck for {:?} in ten seconds", result.stuck);
        assert!(result.length < ms(16.667 * 600.0 + 30.0));
    }

    #[test]
    fn a_limiter_at_the_same_speed_costs_nothing() {
        let result = play(600, ms(16.667), ms(16.666));
        assert_eq!(result.shown, 600);
        assert!(result.stuck < ms(60.0), "stuck for {:?} in ten seconds", result.stuck);
    }

    #[test]
    fn a_slow_screen_gets_every_second_frame_and_not_slow_motion() {
        let result = play(3000, ms(16.667), ms(33.333));
        assert!((1500..1520).contains(&result.shown), "{} shown", result.shown);
        assert!(result.stuck < ms(300.0), "stuck for {:?} in fifty seconds", result.stuck);
        assert!(result.length < ms(16.667 * 3000.0 * 1.01), "took {:?}", result.length);
    }

    #[test]
    fn a_single_slow_frame_changes_nothing() {
        let begin = Instant::now();
        let mut plan = Plan::new(begin);
        plan.on_shown(begin, begin + ms(25.0));
        plan.advance(ms(16.667), begin + ms(25.0));
        assert!(plan.has_room_for_next());
        assert_eq!(plan.due, begin + ms(25.0) + ms(16.667));
    }

    #[test]
    fn after_a_hiccup_it_carries_on_from_now() {
        let begin = Instant::now();
        let mut plan = Plan::new(begin);
        plan.advance(ms(33.333), begin + ms(500.0));
        assert_eq!(plan.due, begin + ms(500.0));
    }
}
