//! Sable's payloads from the server, on the game thread and in packet order (DECISIONS.md, D-11).

use sable_protocol::Clientbound;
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
        let Some(channel) = channel::by_id(id) else {
            if first {
                eprintln!("[sable_sunrise] ignoring {id}, which Sable 2.0.7 does not have");
            }
            return;
        };
        if first {
            let len = payload.len();
            eprintln!("[sable_sunrise] first payload on {id}: {len} bytes");
        }
        match Clientbound::decode(channel, payload) {
            // Nothing acts on a payload yet; the sub-level store is M3-02. Not answering
            // `UdpActivation` keeps the server on TCP (DECISIONS.md, D-10).
            Ok(_) => {}
            // One bad payload costs only itself.
            Err(error) => eprintln!("[sable_sunrise] dropped a payload on {id}: {error}"),
        }
    }

    /// Whether to log this channel: the first time only, because snapshots come every tick.
    fn is_first(&mut self, id: &str) -> bool {
        self.logged.len() < LOGGED_CHANNELS && self.logged.insert(id.to_owned())
    }
}
