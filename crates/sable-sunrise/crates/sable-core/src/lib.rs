//! Game-independent maths and state for Sable sub-levels.
//!
//! This crate must not depend on Sunrise or on the NeoForge bridge, so that all of it can be
//! tested in seconds without the game. See `ARCHITECTURE.md`.
#![forbid(unsafe_code)]

pub mod ambience;
pub mod blocks;
pub mod camera;
pub mod chunks;
pub mod collision;
pub mod cracks;
pub mod fluids;
pub mod freeze;
pub mod gizmo;
pub mod interpolation;
pub mod light;
pub mod outline;
pub mod picked;
pub mod playback;
pub mod plot;
pub mod pose;
pub mod punch;
pub mod raycast;
pub mod rider;
pub mod roofs;
pub mod seat;
pub mod session;
pub mod signs;
pub mod snapshot;
pub mod sublevel;
pub mod vec3;
pub mod walker;
