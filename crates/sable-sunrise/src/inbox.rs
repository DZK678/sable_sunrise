//! Sable's payloads from the server, on the game thread and in packet order (DECISIONS.md, D-11).

use sable_protocol::channel;
use std::collections::HashSet;

/// Most channel names to remember for the log. Sable has 17; a server could invent more.
const LOGGED_CHANNELS: usize = 64;

/// Receives every payload whose channel is in Sable's namespace.
#[derive(Default)]
pub struct Inbox {
    logged: HashSet<String>,
}

impl Inbox {
    /// Handles one custom payload. Channels of other mods are ignored.
    pub fn receive(&mut self, id: &str, payload: &[u8]) {
        if !id.starts_with(channel::NAMESPACE) {
            return;
        }
        let first = self.is_first(id);
        if channel::by_id(id).is_none() {
            if first {
                eprintln!("[sable_sunrise] ignoring {id}, which Sable 2.0.7 does not have");
            }
            return;
        }
        if first {
            let len = payload.len();
            eprintln!("[sable_sunrise] first payload on {id}: {len} bytes");
        }
    }

    /// Whether to log this channel: the first time only, because snapshots come every tick.
    fn is_first(&mut self, id: &str) -> bool {
        self.logged.len() < LOGGED_CHANNELS && self.logged.insert(id.to_owned())
    }
}
