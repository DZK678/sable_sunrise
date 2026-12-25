# Architecture

## Layout

```text
Cargo.toml                       workspace: sable-core, sable-protocol
scripts/                         pins, reference fetching, the two CI checks
crates/sable-sunrise/            the mod; `cargo sunrise-mod` packs this folder
├── sunrise-mod.toml             id, bridge dependency, Sunrise pin, mixin rows
├── src/                         the only code that touches Sunrise or the bridge
│   ├── bridge.rs                channel registration
│   ├── connection.rs            state for one connection: payloads in, one tick at a time
│   ├── chunks.rs                which chunks to keep outside the view distance
│   ├── render/                  drawing at the render pose
│   ├── entities.rs              moves entities in a plot to where they are in the world
│   └── mixins/                  one helper for each mixin row (from M3)
└── crates/
    ├── sable-core/              maths and state: plots, poses, interpolation, raycast, collision
    └── sable-protocol/          payload codecs and the channel table; depends on sable-core
```

DECISIONS.md D-01 explains the nesting.

## Data flow

```text
NeoForge 1.21.1 + Sable server
   │ TCP, protocol 767
   ▼
sunrise-neoforge-bridge          proxy on 127.0.0.1, on its own threads
   │ vanilla packets translated to 777; sable:* payloads passed through unchanged
   ▼
Sunrise's packet queue           order kept: start_tracking, plot chunks, finalize
   │ Hooks::client_packet, on the game thread
   ▼
sable-protocol                   bytes → typed payloads
   ▼
sable-core                       sub-levels, snapshot buffer, poses
   │ read each tick and each frame
   ▼
rendering · picking · collision · serverbound rewrites
```

A player reaches a server through the bridge by adding `nf://` before its address. This mod does nothing on other
connections: it has no sub-levels until a `sable:start_tracking_sub_level` arrives, and drops them all on disconnect.

## Ideas to keep in mind

- **A sub-level's blocks are ordinary chunks**, sent at plot coordinates about 20.48 million blocks out. A pose maps
  that plot space to the world: `world = R·(local − rotation_point) + position`.
- **Two spaces.** Positions are world or plot. Name variables for the space they are in. Mixing them up is the most
  likely bug here.
- **Three poses.** *Last* and *logical* are the poses at the previous and the current tick, for ticking and collision.
  The *render* pose is between them, for drawing and picking.
- **The server is right.** The client predicts only its own player.

## Integration points

All checked at the pinned commits. `SCG` is `crates/sunrise-client-gameplay/src/game` and `MV` is
`crates/sunrise-mod-vocab/src` in the Sunrise repository.

| Need | Use | Source |
|---|---|---|
| Offer channels | `api::register_play_channel` with `ChannelSpec` | bridge `src/api.rs` |
| Start and drop state for a connection | `Hooks::client_player_logging_in`, `client_player_logging_out` (D-16) | `crates/sunrise-mod-vocab/src/hooks/` |
| Know the server address | `api::register_session_hooks`, `SessionInfo` | bridge `src/api.rs` |
| Receive payloads in order | `Hooks::client_packet` | `MV/hooks/client_packet.rs` |
| Send payloads and vanilla packets | `ClientHost::send_packet`, `build_play_packet` | `MV/host/network.rs` |
| Tick | `Hooks::client_tick_pre`, `client_tick_post` | `MV/hooks/client_tick_post.rs` |
| Draw at any pose | `Hooks::submit_custom_geometry`, `WorldDrawContext::draw_model_instances` | `MV/host/draw.rs`, `MV/client/model_instance.rs` |
| Model of a block state | `RenderAssets::block_state_model` | `MV/client/phase.rs` |
| Replace the crosshair target | `Hooks::client_pick` | `MV/hooks/client_pick.rs` |
| Change the player's move and velocity | `Hooks::entity_move`, `living_travel_moved`, `player_tick_post` (D-23) | `MV/hooks/entity_move.rs`, `living_travel_moved.rs` |
| Turn the player, move the camera (D-26) | `Hooks::render_frame_pre`, `ClientHost::set_local_rotation`, `Hooks::camera_position`, `camera_distance` | `MV/hooks/` |
| Tilt the camera, add views to F5 (D-38) | `Hooks::player_turn`, `compute_camera_angles`, `camera_type_cycle`, `mouse_scrolling` | `MV/hooks/` |
| Settings | `Registrar::register_setting` | `docs/modding/src/how-to/mod-settings.md` |
| Hide or rewrite an outgoing packet | `Hooks::client_packet_send` with `Flow::Cancel`, then `send_packet` | `MV/hooks/client_packet.rs` |

Where the API stops, a mixin can help, but only on a function that the Sunrise build made replaceable. Most methods of
`ClientGame` are not. Look a target up before planning on it: `functions.json` in `build-data.tar.xz` of Sunrise's
`sdk-<commit>` release lists the good ones under `functions`, and the others with the reason under `refused`.

| Need | Target | Takes a mixin |
|---|---|---|
| Keep plot chunks outside the view distance (D-18) | `sunrise_client_lib::net::Session::poll` | yes, in use |
| Report the player's position in plot space | `sunrise_client_lib::player_sync::PositionSender::update` | yes, in use |
| Move the crumbs of a broken block out of the plot (D-27) | `sunrise_client_render::particles::ParticleEngine::push` | yes, in use |
| End the rain on top of a sub-level (D-29) | `sunrise_gameplay_common::game::weather_height::motion_blocking_height` | yes, in use |
| Keep the player low where they cannot stand | `sunrise_sim::pose::desired_pose` | yes, in use |
| Accept a crosshair hit in plot space; it is refused past block reach | `accept_client_pick`, `SCG/native_hooks/client_pick_client.rs:132` | no, and not needed (D-21) |
| Add sub-levels to the player's moving colliders | `client_placed_moving_colliders`, `SCG/modding/native_colliders_client.rs:96` | no, and not needed (D-23) |

Sunrise already has swept, turned colliders that carry players (`crates/sunrise-core/src/geometry/oriented.rs`, and
`docs/modding/src/how-to/entities/collision-exclusions.md`). They follow Create's rules, not Sable's, so this mod
has its own collision (D-23).

## Where Sable's client goes

Java paths are under `common/src/main/java/dev/ryanhcode/sable/`. Rust paths marked *core* and *protocol* are in
`sable-core` and `sable-protocol`; the others are in `crates/sable-sunrise/src/` and mostly do not exist yet.

| Java | What it does | Rust | Milestone |
|---|---|---|---|
| `network/tcp/`, `network/packets/tcp/` | Payloads and channels | *protocol* `channel.rs`, `packet.rs`; `bridge.rs` | M1, M2 |
| `util/SableBufferUtils` | Shared wire types | *protocol* `reader.rs` | M2 |
| `api/sublevel/SubLevelContainer`, `sublevel/plot/LevelPlot` | Plot grid | *core* `plot.rs` | M0 (grid), M3 |
| `companion/math/Pose3dc` (in `sable-companion`) | Pose maths | *core* `pose.rs` | M2 |
| `network/client/SubLevelSnapshotInterpolator`, `ClientSableInterpolationState` | Snapshot smoothing | *core* `interpolation.rs` | M2 |
| `sublevel/ClientSubLevel`, `api/sublevel/ClientSubLevelContainer`, `mixin/plot/container/` | Tracked sub-levels | *core* `sublevel.rs`, `state.rs` | M3 |
| `mixin/plot/ClientChunkCacheMixin`, `mixin/plot/lighting/` | Plot chunks and light | `mixins/`, `chunks.rs` | M3 |
| `mixin/plot/MinecraftMixin` | Tick order | `lib.rs` hooks | M3 |
| `mixin/player_freezing/` | Hold the player until its sub-level is ready | *core* `freeze.rs` | M3 |
| `mixin/player_standup/` | Whether the player fits when it stands up under a sub-level | `player.rs` | M4 |
| `sublevel/render/vanilla/`, `sublevel/render/dispatcher/`, `mixin/sublevel_render/` | Drawing blocks | `render/blocks.rs` | M3 |
| `mixin/sublevel_render/block_entity_render/`, NeoForge `mixin/block_entity_visible/` | Drawing block entities | `render/block_entities.rs` | M5 |
| `sublevel/render/fancy/`, `sublevel/render/staging/` | Faster GPU path | not ported; Sunrise has its own | none |
| `mixin/entity/entity_rendering/`, `mixin/entity/entity_rendering/shadows/` | Entities on sub-levels | `render/entities.rs` | M3 |
| `mixin/block_decal_render/`, NeoForge `mixin/block_outline_render/` | Block outline and breaking overlay | *core* `outline.rs`, `cracks.rs`, `render/target.rs` | M4 |
| `mixin/clip_overwrite/` | Raycasts through sub-levels | *core* `raycast.rs`, `pick.rs` | M4 |
| `mixin/interaction_distance/` | Reach in plot space | `pick.rs`, `mixins/` | M4 |
| `mixin/block_placement/` | Placement checks | *core* `collision.rs`, `pick.rs` | M4 |
| `mixin/punching/`, `network/client/ClientSubLevelPunchHelper` | Punching a sub-level | *core* `punch.rs` | M4 |
| `sublevel/entity_collision/` | Player against a turned sub-level | *core* `collision.rs` | M4 |
| `mixin/entity/entity_sublevel_collision/`, `mixin/entity/entity_collision/` | Applying it, and carried velocity | `player.rs` | M4 |
| `mixin/entity/entities_stick_sublevels/` (with `player/`, `packet_mixin/`) | Tracking and position rewrites | `player.rs`, `entities.rs` | M4 |
| `mixin/entity/entities_turn_with_sub_levels/`, `mixin/entity/entity_rotations_and_riding/` | Turning and riding | `player.rs`, `entities.rs` | M4 |
| `mixin/entity/entity_aabb_lookup/`, `mixin/entity/entity_leashing/`, `mixin/entity/entity_swimming/`, `mixin/entity/parrot/`, `mixin/climbing_sub_levels/`, `mixin/fluids_on_sub_levels/` | Smaller entity rules | `entities.rs` | M5 |
| `mixin/camera/` and NeoForge `mixin/camera_rotation/` | Camera follows the sub-level | *core* `camera.rs`, `seat.rs` | M5 |
| `network/udp/`, `mixin/udp/`, `network/client/SableClientNetworkEventLoop` | UDP snapshots | *protocol* `udp.rs`, `udp.rs` | M5 |
| `mixin/particle/`, `mixin/sublevel_sounds/`, `mixin/stop_rain/`, `mixin/water_occlusion/`, `mixin/sky_light_shadow/`, `mixin/dynamic_directional_shading/`, `mixin/conduit/` | Visual and sound parity | `effects.rs` | M5 |
| `mixin/debug_render/`, `mixin/loaded_chunk_debug/` | Debug views | `debug.rs` | M5 |
| `debug/SableClientGizmoHandler`, `debug/GizmoScreen` | Gizmo mode | *core* `gizmo.rs`, `gizmo.rs` | M5 |
| `mixin/compatibility/`, NeoForge `mixin/compatibility/` | Other mods | separate stubs | M5 |
| `physics/`, `mixin/assembly/`, `mixin/explosion/`, `mixin/plot/serialization/`, `sable_rapier/` and other server code | Simulation | out of scope | none |
