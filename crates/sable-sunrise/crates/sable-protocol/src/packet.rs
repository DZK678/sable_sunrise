//! The payloads themselves. Java paths are under `network/packets/`.

use crate::channel::{self, Channel};
use crate::reader::{DEFAULT_UTF_LIMIT, DecodeError, Reader};
use sable_core::plot::{Bounds, PlotCoord};
use sable_core::pose::Pose;
use sable_core::sublevel::Uuid;

/// A payload from the server.
#[derive(Clone, Debug, PartialEq)]
pub enum Clientbound {
    /// A sub-level comes into view. Its chunks follow, then [`Clientbound::Finalize`].
    StartTracking(Box<StartTracking>),
    /// All of a new sub-level's chunks have been sent.
    Finalize(PlotCoord),
    /// A sub-level is gone or out of range.
    StopTracking(PlotCoord),
    /// The blocks of a sub-level now fill these bounds, or there are none.
    ChangeBounds(PlotCoord, Option<Bounds>),
    /// A sub-level came to rest at the last pose sent.
    StopMoving(PlotCoord),
    /// A sub-level was given a name, or lost it.
    ChangeName(Uuid, Option<String>),
    /// A sub-level broke off another.
    RecentlySplit(RecentlySplit),
    /// Hold the player at a plot-space position until the sub-level is ready.
    FreezePlayer(Uuid, [f64; 3]),
    /// The poses of moving sub-levels at one tick.
    Snapshot(Snapshot),
    /// The clock for snapshots.
    SnapshotInfo(SnapshotInfo),
    /// An invitation to send this token back over UDP. Ignoring it keeps the connection on TCP
    /// (DECISIONS.md, D-25). The token proves who the player is: never log it.
    UdpActivation(Uuid),
    /// Show the tool that moves sub-levels.
    EnterGizmo,
}

/// A payload to the server.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Serverbound {
    /// `tcp/ServerboundPunchSubLevelPacket.java`: the player hit a sub-level, which pushes it.
    Punch {
        /// The block that was hit, in plot space.
        block: [i32; 3],
        /// The point that was hit, from the sub-level's position, in the world's axes.
        offset: [f64; 3],
        /// Where the player looks: in the plot space of the sub-level it stands on, or else in the
        /// world.
        direction: [f64; 3],
    },
    /// `tcp/ServerboundGizmoMoveSubLevelPacket.java`: put a sub-level at a world position. The
    /// server refuses a player without permission level 1.
    GizmoMove {
        /// The sub-level to move.
        id: Uuid,
        /// Its new position.
        position: [f64; 3],
    },
}

impl Serverbound {
    /// The channel to send this on.
    pub fn channel(&self) -> Channel {
        match self {
            Self::Punch { .. } => channel::PUNCH,
            Self::GizmoMove { .. } => channel::GIZMO_MOVE,
        }
    }

    /// The body of a vanilla `custom_payload` packet: the channel, then the payload's bytes.
    pub fn packet_body(&self) -> Vec<u8> {
        let id = self.channel().id;
        // The length is a `VarInt`, which is one byte for anything below 128.
        let mut body = vec![id.len() as u8];
        body.extend(id.as_bytes());
        body.extend(self.encode());
        body
    }

    /// The payload's bytes.
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::Punch {
                block,
                offset,
                direction,
            } => {
                let mut bytes = block_pos(*block).to_be_bytes().to_vec();
                let vectors = offset.iter().chain(direction);
                bytes.extend(vectors.flat_map(|v| v.to_be_bytes()));
                bytes
            }
            Self::GizmoMove { id, position } => {
                let mut bytes = id.0.to_be_bytes().to_vec();
                bytes.extend(position.iter().flat_map(|v| v.to_be_bytes()));
                bytes
            }
        }
    }
}

/// Vanilla's `BlockPos.asLong`: 26 bits of x, 26 of z, then 12 of y, from the top.
fn block_pos([x, y, z]: [i32; 3]) -> i64 {
    let low_bits = |value: i32, bits: u32| i64::from(value) & ((1 << bits) - 1);
    (low_bits(x, 26) << 38) | (low_bits(z, 26) << 12) | low_bits(y, 12)
}

/// `tcp/ClientboundStartTrackingSubLevelPacket.java`.
#[derive(Clone, Debug, PartialEq)]
pub struct StartTracking {
    /// The plot the sub-level's blocks are in.
    pub plot: PlotCoord,
    /// The sub-level's own identity. A plot is used again after its sub-level is gone.
    pub id: Uuid,
    /// The pose one tick before `game_tick`.
    pub last_pose: Pose,
    /// The pose at `game_tick`.
    pub pose: Pose,
    /// The blocks it fills, or `None` when it has none.
    pub bounds: Option<Bounds>,
    /// The name a player gave it.
    pub name: Option<String>,
    /// The server's interpolation tick.
    pub game_tick: i32,
}

/// `tcp/ClientboundRecentlySplitSubLevelPacket.java`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecentlySplit {
    /// The new sub-level.
    pub id: Uuid,
    /// The sub-level it broke off.
    pub from: Uuid,
    /// The new sub-level's pose, in the plot space of `from`.
    pub pose: Pose,
}

/// `ClientboundSableSnapshotDualPacket.java`.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    /// The server's interpolation tick.
    pub game_tick: i32,
    /// The sub-levels that moved.
    pub entries: Vec<SnapshotEntry>,
}

/// One sub-level in a [`Snapshot`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapshotEntry {
    /// The plot the sub-level's blocks are in.
    pub plot: PlotCoord,
    /// Its pose at the snapshot's tick.
    pub pose: Pose,
    /// Metres a second, in the world.
    pub linear_velocity: [f32; 3],
    /// Radians a second, in the world.
    pub angular_velocity: [f32; 3],
}

impl SnapshotEntry {
    /// `Plot`, `Pose3d` and two `Vector3f`.
    const BYTES: usize = 8 + 64 + 12 + 12;
}

/// `ClientboundSableSnapshotInfoDualPacket.java`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapshotInfo {
    /// Milliseconds since the server's previous snapshot.
    pub ms_since_last: i32,
    /// The server's interpolation tick.
    pub game_tick: i32,
    /// Whether the server has stopped sending snapshots, because nothing moves.
    pub stopped: bool,
}

impl Clientbound {
    /// Decodes a whole payload. `Ok(None)` is a payload this client has no use for.
    pub fn decode(channel: Channel, payload: &[u8]) -> Result<Option<Self>, DecodeError> {
        Reader::whole(payload, |reader| {
            Ok(Some(match channel {
                channel::START_TRACKING => Self::StartTracking(Box::new(StartTracking {
                    plot: reader.plot()?,
                    id: reader.uuid()?,
                    last_pose: reader.pose()?,
                    pose: reader.pose()?,
                    bounds: reader.bounds()?,
                    name: name(reader)?,
                    game_tick: reader.i32()?,
                })),
                channel::FINALIZE => Self::Finalize(reader.plot()?),
                channel::STOP_TRACKING => Self::StopTracking(reader.plot()?),
                channel::CHANGE_BOUNDS => Self::ChangeBounds(reader.plot()?, reader.bounds()?),
                channel::STOP_MOVING => Self::StopMoving(reader.plot()?),
                channel::CHANGE_NAME => Self::ChangeName(reader.uuid()?, name(reader)?),
                channel::RECENTLY_SPLIT => Self::RecentlySplit(RecentlySplit {
                    id: reader.uuid()?,
                    from: reader.uuid()?,
                    pose: reader.pose()?,
                }),
                channel::FREEZE_PLAYER => Self::FreezePlayer(reader.uuid()?, reader.vector3d()?),
                channel::SNAPSHOT => Self::Snapshot(snapshot(reader)?),
                channel::SNAPSHOT_INFO => Self::SnapshotInfo(SnapshotInfo {
                    ms_since_last: reader.i32()?,
                    game_tick: reader.i32()?,
                    stopped: reader.bool()?,
                }),
                channel::UDP_ACTIVATION => Self::UdpActivation(reader.uuid()?),
                channel::ENTER_GIZMO => Self::EnterGizmo,
                _ => {
                    reader.skip_rest();
                    return Ok(None);
                }
            }))
        })
    }
}

fn name(reader: &mut Reader<'_>) -> Result<Option<String>, DecodeError> {
    reader.optional(|reader| reader.utf(DEFAULT_UTF_LIMIT))
}

fn snapshot(reader: &mut Reader<'_>) -> Result<Snapshot, DecodeError> {
    let game_tick = reader.i32()?;
    let length = reader.list_length(SnapshotEntry::BYTES)?;
    let mut entries = Vec::with_capacity(length);
    for _ in 0..length {
        entries.push(SnapshotEntry {
            plot: reader.plot()?,
            pose: reader.pose()?,
            linear_velocity: reader.vector3f()?,
            angular_velocity: reader.vector3f()?,
        });
    }
    Ok(Snapshot { game_tick, entries })
}
