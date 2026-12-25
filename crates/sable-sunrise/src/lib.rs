//! Client-only port of Sable for Sunrise.
//!
//! This crate is the only one that touches the game or the NeoForge bridge. Keep anything that can
//! be tested without them in `sable-core` or `sable-protocol`: `cargo test` cannot run here, since
//! only `cargo sunrise-mod` can resolve the bridge.

pub mod bridge;
mod inbox;

use inbox::Inbox;
use mod_api::{ClientHost, ClientPacketEvent, Hooks};
use std::sync::{Mutex, PoisonError};

struct Mod {
    inbox: Mutex<Inbox>,
}

impl Default for Mod {
    fn default() -> Self {
        bridge::register_channels();
        Self {
            inbox: Mutex::default(),
        }
    }
}

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn client_packet(&self, _: &mut dyn ClientHost, event: &mut ClientPacketEvent<'_>) {
        if let Some(payload) = &event.packet.custom_payload {
            self.inbox
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .receive(payload.channel, payload.data);
        }
    }
}
