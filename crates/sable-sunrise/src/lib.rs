//! Client-only port of Sable for Sunrise.
//!
//! This crate is the only one that touches the game or the NeoForge bridge. Keep anything that can
//! be tested without them in `sable-core` or `sable-protocol`: `cargo test` cannot run here, since
//! only `cargo sunrise-mod` can resolve the bridge.

pub mod bridge;
mod inbox;

use inbox::Inbox;
use mod_api::{
    ClientHost, ClientPacketEvent, ClientPlayerLoggingInEvent, ClientPlayerLoggingOutEvent, Hooks,
};
use sable_core::session::Session;
use std::sync::{Mutex, MutexGuard, PoisonError};

struct Mod {
    session: Mutex<Session<Inbox>>,
}

impl Mod {
    fn session(&self) -> MutexGuard<'_, Session<Inbox>> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Default for Mod {
    fn default() -> Self {
        bridge::register_channels();
        Self {
            session: Mutex::default(),
        }
    }
}

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn client_player_logging_in(&self, _: &mut dyn ClientHost, _: &mut ClientPlayerLoggingInEvent) {
        self.session().start();
    }

    fn client_player_logging_out(
        &self,
        _: &mut dyn ClientHost,
        _: &mut ClientPlayerLoggingOutEvent,
    ) {
        self.session().end();
    }

    fn client_packet(&self, _: &mut dyn ClientHost, event: &mut ClientPacketEvent<'_>) {
        if let Some(payload) = &event.packet.custom_payload
            && let Some(inbox) = self.session().state()
        {
            inbox.receive(payload.channel, payload.data);
        }
    }
}
