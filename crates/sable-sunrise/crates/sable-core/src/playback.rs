//! Which server tick to show now.
//!
//! Java: `network/client/ClientSableInterpolationState.java`.

/// How many ticks playback runs behind the server, so that a late snapshot is still in time.
/// `SableClientConfig.INTERPOLATION_DELAY`.
pub const DEFAULT_DELAY: f64 = 1.5;
/// How far the estimate of the server's tick may run ahead of the last one it sent.
const MAX_LEAD: f64 = 1.5;
/// How much of the way to the measured speed the estimate moves each tick.
const SPEED_CORRECTION: f64 = 0.05;

/// Follows the server's ticks at an even pace, whatever the network does to them. One clock serves
/// every sub-level.
#[derive(Clone, Debug)]
pub struct PlaybackClock {
    delay: f64,
    started: bool,
    stopped: bool,
    latest_tick: i32,
    ms_between: i32,
    /// The estimate of the tick the server is at.
    server_tick: f64,
    /// Server ticks for each client tick.
    speed: f64,
    playback: f64,
    last_playback: f64,
}

impl Default for PlaybackClock {
    fn default() -> Self {
        Self::new(DEFAULT_DELAY)
    }
}

impl PlaybackClock {
    /// A clock that runs `delay` ticks behind the server.
    pub fn new(delay: f64) -> Self {
        Self {
            delay,
            started: false,
            stopped: true,
            latest_tick: -1,
            ms_between: 0,
            server_tick: 0.0,
            speed: 1.0,
            playback: -delay,
            last_playback: -delay,
        }
    }

    /// The server reported its tick, and whether it has stopped sending snapshots. An older tick
    /// than the last is ignored.
    pub fn receive(&mut self, ms_since_last: i32, tick: i32, stopped: bool) {
        if tick < self.latest_tick {
            return;
        }
        if !self.started || self.stopped && !stopped {
            self.server_tick = f64::from(tick);
            self.speed = 1.0;
            self.started = true;
        }
        self.stopped = stopped;
        self.latest_tick = tick;
        self.ms_between = ms_since_last;
    }

    /// Moves on by one client tick. `ms_per_tick` is how long a server tick should take.
    pub fn advance(&mut self, ms_per_tick: f64) {
        if !self.started {
            return;
        }
        if !self.stopped {
            let measured = ms_per_tick / f64::from(self.ms_between.max(1));
            self.speed += (measured - self.speed) * SPEED_CORRECTION;
        }
        let latest = f64::from(self.latest_tick);
        let moved = self.server_tick + self.speed;
        self.server_tick = moved.clamp(latest - self.delay, latest + MAX_LEAD);
        self.last_playback = self.playback;
        self.playback = self.server_tick - self.delay;
    }

    /// The server tick to show at this client tick. Before the first report it is below zero.
    pub fn playback_tick(&self) -> f64 {
        self.playback
    }

    /// The server tick that was shown at the client tick before.
    pub fn last_playback_tick(&self) -> f64 {
        self.last_playback
    }

    /// How many ticks playback is behind the last tick from the server.
    pub fn behind(&self) -> f64 {
        f64::from(self.latest_tick) - self.playback
    }

    /// How many server ticks pass in each client tick.
    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// Whether the server has stopped sending snapshots, or never began.
    pub fn is_stopped(&self) -> bool {
        self.stopped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS_PER_TICK: f64 = 50.0;

    #[test]
    fn nothing_moves_before_the_first_report() {
        let mut clock = PlaybackClock::default();
        clock.advance(MS_PER_TICK);
        assert!(clock.playback_tick() < 0.0);
        assert!(clock.is_stopped());
    }

    #[test]
    fn a_steady_server_is_followed_at_the_delay() {
        let mut clock = PlaybackClock::default();
        for tick in 100..200 {
            clock.receive(50, tick, false);
            clock.advance(MS_PER_TICK);
            // The clock starts at the first tick and then moves on by one.
            assert_eq!(clock.playback_tick(), f64::from(tick) + 1.0 - DEFAULT_DELAY);
        }
        assert_eq!(clock.last_playback_tick(), clock.playback_tick() - 1.0);
        assert_eq!(clock.behind(), DEFAULT_DELAY - 1.0);
        assert_eq!(clock.speed(), 1.0);
    }

    /// How many ticks arrive before each client tick: none, then several at once, and so on.
    #[test]
    fn jitter_never_turns_playback_back_or_lets_it_run_away() {
        let arrivals = [1, 1, 0, 2, 1, 0, 0, 0, 4, 1, 1, 0, 0, 3, 1, 0, 2, 0, 1, 1];
        let gaps = [50, 48, 3, 97, 51, 0, 210, 50, -5, 49];
        let mut clock = PlaybackClock::default();
        let mut tick = 1000;
        clock.receive(50, tick, false);
        clock.advance(MS_PER_TICK);
        for step in 0..400 {
            for _ in 0..arrivals[step % arrivals.len()] {
                tick += 1;
                clock.receive(gaps[step % gaps.len()], tick, false);
            }
            clock.advance(MS_PER_TICK);
            let playback = clock.playback_tick();
            assert!(playback >= clock.last_playback_tick(), "back at {step}");
            let latest = f64::from(tick);
            assert!(playback >= latest - 2.0 * DEFAULT_DELAY, "late at {step}");
            assert!(playback <= latest + MAX_LEAD - DEFAULT_DELAY);
        }
    }

    #[test]
    fn a_slow_server_is_followed_at_its_own_speed() {
        let mut clock = PlaybackClock::default();
        // Ten ticks a second: one for every two client ticks.
        for step in 0..800 {
            if step % 2 == 0 {
                clock.receive(100, step / 2, false);
            }
            clock.advance(MS_PER_TICK);
        }
        let moved = clock.playback_tick() - clock.last_playback_tick();
        assert!((moved - 0.5).abs() < 1e-3, "{moved}");
    }

    #[test]
    fn playback_waits_for_a_silent_server() {
        let mut clock = PlaybackClock::default();
        clock.receive(50, 100, false);
        for _ in 0..50 {
            clock.advance(MS_PER_TICK);
        }
        assert_eq!(clock.playback_tick(), 100.0 + MAX_LEAD - DEFAULT_DELAY);
        assert_eq!(clock.last_playback_tick(), clock.playback_tick());
    }

    #[test]
    fn the_first_report_after_a_stop_sets_the_clock() {
        let mut clock = PlaybackClock::default();
        clock.receive(200, 100, false);
        for _ in 0..20 {
            clock.advance(MS_PER_TICK);
        }
        clock.receive(50, 101, true);
        clock.advance(MS_PER_TICK);
        assert!(clock.is_stopped());
        clock.receive(50, 5000, false);
        clock.advance(MS_PER_TICK);
        assert_eq!(clock.playback_tick(), 5001.0 - DEFAULT_DELAY);
    }

    #[test]
    fn an_older_report_is_ignored() {
        let mut clock = PlaybackClock::default();
        clock.receive(50, 100, false);
        clock.receive(50, 99, true);
        assert!(!clock.is_stopped());
        clock.advance(MS_PER_TICK);
        assert_eq!(clock.playback_tick(), 101.0 - DEFAULT_DELAY);
    }
}
