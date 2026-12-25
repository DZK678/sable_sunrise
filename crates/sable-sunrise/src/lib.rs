//! Client-only port of Sable for Sunrise.
//!
//! This crate is the only one that touches the game or the NeoForge bridge. Keep anything that can
//! be tested without them in `sable-core` or `sable-protocol`: `cargo test` cannot run here, since
//! only `cargo sunrise-mod` can resolve the bridge.

pub mod bridge;
pub mod chunks;
mod connection;

use connection::Connection;
use mod_api::{
    ClientChunkLoadEvent, ClientHost, ClientLevelLoadEvent, ClientPacketEvent,
    ClientPlayerLoggingInEvent, ClientPlayerLoggingOutEvent, ClientTickPostEvent, Hooks,
};
use sable_core::session::Session;
use std::sync::{Mutex, MutexGuard, PoisonError};

struct Mod {
    session: Mutex<Session<Connection>>,
}

impl Mod {
    fn session(&self) -> MutexGuard<'_, Session<Connection>> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn forget_sub_levels(&self) {
        if let Some(connection) = self.session().state() {
            connection.forget_sub_levels();
        }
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
        self.forget_sub_levels();
        self.session().start();
    }

    fn client_player_logging_out(
        &self,
        _: &mut dyn ClientHost,
        _: &mut ClientPlayerLoggingOutEvent,
    ) {
        self.forget_sub_levels();
        self.session().end();
    }

    fn client_level_load(&self, _: &mut dyn ClientHost, _: &mut ClientLevelLoadEvent<'_>) {
        self.forget_sub_levels();
    }

    fn client_chunk_load(&self, _: &mut dyn ClientHost, event: &mut ClientChunkLoadEvent<'_>) {
        if let Some(connection) = self.session().state() {
            connection.chunk_arrived(event.chunk);
        }
    }

    fn client_packet(&self, _: &mut dyn ClientHost, event: &mut ClientPacketEvent<'_>) {
        if let Some(payload) = &event.packet.custom_payload
            && let Some(connection) = self.session().state()
        {
            connection.receive(payload.channel, payload.data);
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        if let Some(rate) = host.tick_rate()
            && let Some(connection) = self.session().state()
        {
            // Vanilla allows no rate below one.
            connection.tick(1000.0 / f64::from(rate.tick_rate).max(1.0));
        }
    }
}
