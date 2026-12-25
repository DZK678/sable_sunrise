# Protocol

What Sable 2.0.7 puts on the wire, read from its source at `b3ce94b`. Java paths are under
`common/src/main/java/dev/ryanhcode/sable/` unless they say otherwise. If this file and the Java disagree, the Java is right:
fix this file.

Nothing here has been checked against a real server yet (DECISIONS.md D-05).

## Negotiation

`network/tcp/SableTCPPackets.java` registers 17 play channels through Veil, all with version `"1"`, and all **mandatory**: a
NeoForge server refuses a client that does not offer each one with the same version and direction. There are no
configuration channels.

## Shared types

Everything is big-endian (Netty). `VarInt`, `Utf`, `UUID` and `BlockPos` are vanilla's.

| Type | Bytes | Layout | Java |
|---|---|---|---|
| `Vector3d` | 24 | `f64` x, y, z | `util/SableBufferUtils.java` |
| `Vector3f` | 12 | `f32` x, y, z | same |
| `Quaternion` | 16 | `f32` x, y, z, **w last** | same |
| `Pose3d` | 64 | position `Vector3d`, orientation `Quaternion`, rotation point `Vector3d`. Scale is not sent. | same |
| `BoundingBox3i` | 24 | `i32` minX, minY, minZ, maxX, maxY, maxZ | same |
| `Plot` | 8 | `i64`, `ChunkPos.asLong(x, z)` of the plot's position **in the grid**, 0 to 127 on each axis; x in the low 32 bits | `sublevel/system/SubLevelTrackingSystem.java` |
| `UUID` | 16 | `i64` high, `i64` low | vanilla |
| `BlockPos` | 8 | packed `i64`: x 26 bits, z 26 bits, y 12 bits, from the top | vanilla |

**Plot grid** (`api/sublevel/SubLevelContainer.java`): 128 × 128 plots of 128 × 128 chunks. A chunk's plot is
`(chunk >> 7) − 10000` on each axis, so the first plot starts at chunk 1,280,000, block 20,480,000.

## Clientbound payloads

Files are in `network/packets/tcp/` unless a path is given. *M* is the milestone that needs the payload to have an effect.
All codecs are M2.

| Channel | Java | Layout | M |
|---|---|---|---|
| `sable:start_tracking_sub_level` | `ClientboundStartTrackingSubLevelPacket` | `Plot`, `UUID`, last `Pose3d`, current `Pose3d`, `BoundingBox3i` bounds, `bool` has name, `Utf` name if so, `i32` game tick | M3 |
| `sable:finalize_sub_level` | `ClientboundFinalizeSubLevelPacket` | `Plot` | M3 |
| `sable:stop_tracking_sub_level` | `ClientboundStopTrackingSubLevelPacket` | `Plot` | M3 |
| `sable:change_bounds_sublevel` | `ClientboundChangeBoundsSubLevelPacket` | `Plot`, `BoundingBox3i` | M3 |
| `sable:snapshot_packet` | `network/packets/ClientboundSableSnapshotDualPacket` | `i32` interpolation tick, `VarInt` count, then for each: `Plot`, `Pose3d`, linear velocity `Vector3f`, angular velocity `Vector3f` (96 bytes) | M3 |
| `sable:snapshot_info_packet` | `network/packets/ClientboundSableSnapshotInfoDualPacket` | `i32` ms since last, `i32` game tick, `bool` stopped | M3 |
| `sable:stop_moving_sub_level` | `ClientboundStopMovingSubLevelPacket` | `Plot` | M3 |
| `sable:recently_split_sub_level` | `ClientboundRecentlySplitSubLevelPacket` | `UUID` new, `UUID` split from, `Pose3d` | M3 |
| `sable:freeze_player` | `ClientboundFreezePlayerPacket` | `UUID` sub-level, `Vector3d` plot-space position | M3 |
| `sable:change_sub_level_name` | `ClientboundChangeSubLevelNamePacket` | `UUID`, `bool` has name, `Utf` name if so | M3 |
| `sable:udp_activation` | `ClientboundSableUDPActivationPacket` | `UUID` token, to send back over UDP (DECISIONS.md D-25). | M5 |
| `sable:physics_property` | `ClientboundPhysicsPropertyPacket`; `physics/config/block_properties/PhysicsBlockPropertiesDefinition` | network NBT compound: `selector`, `priority` (default 1000), `properties`, optional `overrides`. Only physics code reads it. Not decoded (DECISIONS.md D-17). | none |
| `sable:floating_material` | `ClientboundFloatingBlockMaterialPacket`; `physics/floating_block/FloatingBlockMaterial` | `Utf` identifier, then an NBT compound: `lift_strength` (required), `prevent_self_lift`, `scale_with_pressure`, `scale_friction_with_gravity`, `transition_speed`, `slow_`/`fast_vertical_friction`, `slow_`/`fast_horizontal_friction`. Not decoded (D-17). | none |
| `sable:dimension_physics` | `ClientboundDimensionPhysicsPacket`; `physics/config/dimension_physics/` | `VarInt` count, then for each: `Utf` dimension, `i32` priority, optional `f32` drag, optional `Vector3f` gravity, optional `f64` pressure, optional curve (`VarInt` count of `f64` altitude, value, slope), optional `Vector3f` magnetic north, `bool` ignore chunks. An optional is a `bool`, then the value.. Not decoded (D-17). | none |
| `sable:enter_gizmo_mode` | `ClientboundEnterGizmoPacket` | empty | M5 |

### Order

- Tracking starts with one vanilla bundle: `start_tracking_sub_level`, then the plot's chunks as ordinary
  `level_chunk_with_light` packets at plot coordinates, then `finalize_sub_level`. A mod can add payloads in between.
- TCP snapshots come as a bundle of `snapshot_info_packet`, then `snapshot_packet`. The server puts at most 16 entries in one
  packet. Accept any count that fits the bytes received.

## Serverbound payloads

| Channel | Java | Layout | M |
|---|---|---|---|
| `sable:punch_sub_level` | `ServerboundPunchSubLevelPacket` | `BlockPos` in plot space, `Vector3d` local position, `Vector3d` direction | M4 |
| `sable:gizmo_move_sub_level` | `ServerboundGizmoMoveSubLevelPacket` | `UUID`, `Vector3d`. The server requires permission level 1. | M5 |

`network/client/ClientSubLevelPunchHelper.java` decides when a punch is sent and in which space its vectors are. Read it
before writing M4-08.

## Changes to vanilla packets

Sable changes the meaning, and in three cases the bytes, of vanilla packets.

### Clientbound

| Packet | Change | Java |
|---|---|---|
| Move Entity Pos, Move Entity Pos Rot, Teleport Entity | One more `bool` at the end: the entity is in a sub-level. **The bridge drops it** ([B-01](BLOCKERS.md#b-01)). | `mixin/entity/entities_stick_sublevels/packet_mixin/` |
| The same packets | The position can be in plot space. A living entity is interpolated there; another entity is moved to the world at once. | `mixin/entity/entities_stick_sublevels/ClientPacketListenerMixin.java` |
| Player Position | A position in the plot grid is turned into a world position, without interpolation. | `mixin/entity/entity_rotations_and_riding/ClientPacketListenerMixin.java` |
| Level Chunk With Light, Light Update, Forget Level Chunk, block updates | Arrive at plot coordinates, outside the view distance. They must be accepted, and light applied at once. | `mixin/plot/ClientChunkCacheMixin.java`, `mixin/plot/lighting/ClientPacketListenerMixin.java` |

### Serverbound

| Packet | Change | Java |
|---|---|---|
| Move Player Pos, Pos Rot | While the player stands on a sub-level, the position is `logical_pose⁻¹(position)`, in plot space. Rotation stays as it is. The server learns from this which sub-level the player is on. | `mixin/entity/entities_stick_sublevels/player/LocalPlayerMixin.java`, `ServerboundMovePlayerPacketMixin.java` |
| Use Item On, Player Action | The block position and the hit point stay in plot space, unchanged. The server measures reach after moving the eye into plot space. | `mixin/interaction_distance/PlayerMixin.java` |

If a player reports a plot position where there is no sub-level, the server puts it back where it was and stops tracking.

## Pose maths

From `sable-companion` (MIT), `common/src/main/java/dev/ryanhcode/sable/companion/math/Pose3dc.java`:

- `world = R·(local − rotation_point) + position` and `local = R⁻¹·(world − position) + rotation_point`.
- Directions and normals use only `R` or `R⁻¹`.
- `lerp` interpolates each position linearly and the orientation by **normalised lerp**. `ClientSubLevel.renderPose`
  uses **slerp** for the orientation instead.

## Snapshot smoothing

`network/client/SubLevelSnapshotInterpolator.java` and `network/client/ClientSableInterpolationState.java`:

- Poses are kept sorted by tick, for each sub-level. Those older than 6 ticks before the playback point are dropped, and a
  second pose for the last tick is ignored.
- Playback runs 1.5 ticks behind by default (0 to 100 allowed). Between two poses it uses `lerp`; past the last one it extends
  the last two by at most one tick, unless the server said it stopped.
- The playback speed moves 5% of the way, each client tick, to the ratio of expected to measured time between snapshots.
  The clock is clamped to `[latest − delay, latest + 1.5]`.
- An info packet with an older tick is ignored. The first one, and the first after a stop, sets the clock and speed 1.

## UDP

`network/udp/`. The server listens on its TCP address and port. A datagram is one `u8` type, then the body, with no length.

| Type | Name | Body | Direction |
|---|---|---|---|
| 0 | Ping | `Utf` | both |
| 1 | Snapshot | as `sable:snapshot_packet` | to client |
| 2 | Snapshot info | as `sable:snapshot_info_packet` | to client |
| 3 | Authentication | `Utf`, the `udp_activation` token as text | to server |
| 4 | Keep alive | empty | to client |
| 5 | Alive | empty | to server |

The server pings every 2.5 seconds and returns to TCP after 10 unanswered ones. It stays on TCP until the authentication arrives. The
client must send to the real server (`SessionInfo::server_address`), because the bridge's local address has no UDP.
