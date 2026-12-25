//! Wire codecs for Sable 2.0.7's custom payloads. `PROTOCOL.md` is the specification.
//!
//! The input comes from a server, so nothing here may panic: decoders return [`DecodeError`].
//! [`Clientbound`] is the way in for payloads from the server, and [`Serverbound`] the way out.
//!
//! This crate must not depend on Sunrise or on the NeoForge bridge.
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

mod apply;
pub mod channel;
pub mod packet;
pub mod reader;
pub mod udp;
pub mod vanilla;

pub use packet::{Clientbound, Serverbound};
pub use reader::{DecodeError, Reader};
pub use sable_core::sublevel::Uuid;
