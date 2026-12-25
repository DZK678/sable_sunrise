//! The payloads themselves, one type for each channel.
//!
//! [`SnapshotInfo`] is the pattern for the rest, which are the M2 codec tasks in `TODO.md`.

use crate::{DecodeError, Reader, Uuid};

/// `sable:snapshot_info_packet`: the clock the snapshots are interpolated against.
///
/// Java: `network/packets/ClientboundSableSnapshotInfoDualPacket.java`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapshotInfo {
    /// Milliseconds since the server's previous snapshot.
    pub ms_since_last: i32,
    /// The server's interpolation tick.
    pub game_tick: i32,
    /// Whether the server has stopped sending snapshots, because nothing moves.
    pub stopped: bool,
}

impl SnapshotInfo {
    /// Decodes a whole payload.
    pub fn decode(payload: &[u8]) -> Result<Self, DecodeError> {
        let mut reader = Reader::new(payload);
        let packet = Self {
            ms_since_last: reader.i32()?,
            game_tick: reader.i32()?,
            stopped: reader.bool()?,
        };
        reader.finish()?;
        Ok(packet)
    }
}

/// `sable:udp_activation`: an invitation to send `token` back over UDP.
///
/// Ignoring it keeps the connection on TCP (DECISIONS.md, D-10).
///
/// Java: `network/packets/tcp/ClientboundSableUDPActivationPacket.java`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UdpActivation {
    /// Proves to the server which player a datagram is from. Never log it.
    pub token: Uuid,
}

impl UdpActivation {
    /// Decodes a whole payload.
    pub fn decode(payload: &[u8]) -> Result<Self, DecodeError> {
        let mut reader = Reader::new(payload);
        let packet = Self {
            token: reader.uuid()?,
        };
        reader.finish()?;
        Ok(packet)
    }
}
