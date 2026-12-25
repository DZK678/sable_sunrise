//! Client-only port of Sable for Sunrise.
//!
//! This crate is the only one that touches the game or the NeoForge bridge. Keep anything that can
//! be tested without them in `sable-core` or `sable-protocol`: `cargo test` cannot run here, since
//! only `cargo sunrise-mod` can resolve the bridge.

pub mod bridge;

use mod_api::Hooks;

struct Mod;

impl Default for Mod {
    fn default() -> Self {
        bridge::register_channels();
        Self
    }
}

#[mod_api::sunrise_mod]
impl Hooks for Mod {}
