//! Everything this mod knows about the server it is connected to.
//!
//! It is used on the game thread, in packet order (DECISIONS.md, D-11).

use crate::chunks;
use sable_core::sublevel::SubLevels;
use sable_protocol::Clientbound;
use sable_protocol::channel;
use std::collections::HashSet;

/// Most messages to remember so as to log each only once.
const LOGGED_ONCE: usize = 64;
/// Client ticks between two lines of the trace: five seconds.
const TRACE_INTERVAL: u32 = 100;

/// The state of one connection.
#[derive(Default)]
pub struct Connection {
    levels: SubLevels,
    logged: HashSet<String>,
    ticks: u32,
}

impl Connection {
    /// Handles one custom payload. Channels of other mods are ignored.
    pub fn receive(&mut self, id: &str, payload: &[u8]) {
        if !id.starts_with(channel::NAMESPACE) {
            return;
        }
        let Some(channel) = channel::by_id(id) else {
            self.log_once(format!("ignoring {id}, which Sable 2.0.7 does not have"));
            return;
        };
        self.log_once(format!("receiving {id}"));
        // One bad payload costs only itself.
        match Clientbound::decode(channel, payload) {
            Ok(Some(payload)) => {
                if let Err(error) = payload.apply(&mut self.levels) {
                    self.log_once(format!("dropped part of a payload on {id}: {error}"));
                }
            }
            Ok(None) => {}
            Err(error) => self.log_once(format!("dropped a payload on {id}: {error}")),
        }
        chunks::drop_all(self.levels.take_released());
    }

    /// Forgets every sub-level, because the dimension or the connection ends.
    pub fn forget_sub_levels(&mut self) {
        self.levels.clear();
        chunks::drop_all(self.levels.take_released());
    }

    /// The game has a chunk now.
    pub fn chunk_arrived(&mut self, [x, z]: [i32; 2]) {
        chunks::arrived((x, z), self.levels.own_chunk(x, z));
    }

    /// Moves every sub-level on by one client tick.
    pub fn tick(&mut self, ms_per_tick: f64) {
        self.levels.tick(ms_per_tick);
        self.ticks = self.ticks.wrapping_add(1);
        if self.ticks.is_multiple_of(TRACE_INTERVAL) && trace_wanted() {
            for (plot, sub_level) in self.levels.iter() {
                let (at, bounds) = (sub_level.pose().position, sub_level.bounds);
                eprintln!("[sable_sunrise] {plot:?} at {at:?}, {bounds:?}");
            }
        }
    }

    /// Logs a message the first time only, because snapshots come every tick.
    fn log_once(&mut self, message: String) {
        if self.logged.len() < LOGGED_ONCE && !self.logged.contains(&message) {
            eprintln!("[sable_sunrise] {message}");
            self.logged.insert(message);
        }
    }
}

/// Whether to log where every sub-level is, for the in-game checks in TODO.md.
fn trace_wanted() -> bool {
    std::env::var_os("SABLE_SUNRISE_TRACE").is_some()
}
