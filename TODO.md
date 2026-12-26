# Tasks

Take the first `[ ]` task whose dependencies are done. AGENTS.md has the workflow.

**Status:** `[ ]` open, `[~]` in progress, `[x]` done, `[BLOCKED]` waiting on an entry in BLOCKERS.md.
**Check:** the GitHub Actions job that must be green on the PR's last commit. *Core* is `core-and-protocol`, *Sunrise* is
`sunrise-integration`. Named tests must exist and run in that job.
**In game** means the task also adds a line to [In-game checks](#in-game-checks). CI cannot run the game.

## M0: Workspace and CI

- [x] **M0-01 Workspace, crates and scripts.** The two inner crates format, lint and test; the reference scripts fetch the pinned
  commits. *Check:* Core.
- [x] **M0-02 Mod builds against the pinned SDK and bridge.** `cargo sunrise-mod check` and `build` pass, and
  `sable_sunrise.smod` is uploaded. *Check:* Sunrise.

## M1: Join a Sable server

- [x] **M1-01 Register all channels.** `Mod::default` registers every `channel::ALL` entry through `bridge::channel_spec`, once per
  process, with a handler that returns `PayloadAction::PassThrough` (D-11). *Accept:* no channel is registered twice or
  as optional. *Check:* Sunrise. *In game:* I-01.
- [x] **M1-02 Session lifetime.** Needs M1-01. Sunrise's login and logout hooks start and drop this mod's state (D-16). *Accept:* state from
  one server is never visible on the next; the holder is a type in `sable-core` with a test for connect, disconnect and
  reconnect. *Check:* Core, Sunrise.
- [x] **M1-03 Receive payloads in order.** Needs M1-01. `Hooks::client_packet` picks out `sable:*` payloads and passes the bytes to one
  function. An unknown `sable:` channel is logged once. *Accept:* the lookup from a channel name to a `Channel` is in
  `sable-protocol`, tested with every entry and with an unknown name. *Check:* Core, Sunrise. *In game:* I-02 (settles D-11).
- [x] **M1-04 Stay on TCP.** Needs M1-03. `sable:udp_activation` is decoded and dropped, and nothing is sent back (D-10). *Accept:* golden
  vector for the token; no code path sends UDP. *Check:* Core, Sunrise. *In game:* I-02.
- [x] **M1-05 One bad packet must not end the session.** The bridge fixed it itself, and the pin has it. *Accept:* `scripts/pins.txt` names
  a commit that has it. *Check:* Sunrise.
- [x] **M1-06 Upstream PRs for the other bridge gaps.** The bridge fixed the others itself, and PR 17 is merged.

## M2: Maths and codecs

Codec tasks follow `tests/golden/clientbound.rs`: a vector worked out from the Java, a cut at every length, and a trailing byte.

- [x] **M2-01 Pose transforms.** `Pose`: point and direction, both ways. *Accept:* tests for identity, a 90° turn on each axis worked out by
  hand, a rotation point that is not the origin, a round trip within 1e-6 at plot coordinates, and a quaternion that is not quite unit
  length. *Check:* Core.
- [x] **M2-02 Pose interpolation.** Needs M2-01. `lerp` (normalised lerp) and `slerp` (for the render pose), taking the shorter way round. *Accept:*
  tests for both ends, the middle, opposite-sign quaternions and nearly equal ones. *Check:* Core.
- [x] **M2-03 Shared wire types.** `Reader`: `i64`, `f32`, `f64`, `VarInt`, `Utf` with a length limit, `Uuid`, `Vector3d`, `Vector3f`,
  `Quaternion`, `Pose3d`, `BoundingBox3i`, `Plot`. *Accept:* golden vectors for each, a `VarInt` over 5 bytes, a negative length, bad
  UTF-8, a string over the limit, NaN and infinity in a pose refused, and a plot outside the grid. *Check:* Core.
- [x] **M2-04 Lifecycle codecs.** Needs M2-03. `start_tracking`, `finalize`, `stop_tracking`, `change_bounds`, `stop_moving`, `change_name`,
  `recently_split`, `freeze_player`. *Accept:* golden vectors, with and without a name. *Check:* Core.
- [x] **M2-05 Snapshot codec.** Needs M2-03. *Accept:* golden vectors with 0, 1 and 2 entries; a count larger than the bytes left is an error
  before anything is allocated. *Check:* Core.
- [x] **M2-06 Serverbound writers.** Needs M2-03. `punch_sub_level` and `gizmo_move_sub_level`. *Accept:* the bytes written equal the golden
  vectors, with negative block coordinates. *Check:* Core.
- [x] **M2-07 Configuration payloads.** Needs M2-03. `enter_gizmo_mode` is decoded. `dimension_physics`, `floating_material` and `physics_property`
  are passed over unread (D-17). *Accept:* tested in `tests/golden/clientbound.rs`. *Check:* Core.
- [x] **M2-08 Snapshot buffer.** Needs M2-02. PROTOCOL.md, "Snapshot smoothing", for one sub-level. *Accept:* tests for out-of-order and
  duplicate ticks, extending past the last pose, the one-tick limit, a stop, and dropping old poses. Constants are in NOTICE.md.
  *Check:* Core.
- [x] **M2-09 Playback clock.** Needs M2-08. Speed correction, clamping and restart after a stop, with time passed in as an argument.
  *Accept:* a fixed list of arrivals with jitter gives a playback tick that never goes back or leaves the clamp. *Check:* Core.

## M3: See sub-levels

- [x] **M3-01 Sub-level store.** Needs M2-04, M2-08. `sable-core::sublevel`: sub-levels by plot and by UUID, their bounds, name, last and logical
  pose, and whether they are finalized. *Accept:* tests for start, finalize, stop, restart in the same plot, a split, and a message for
  an unknown plot. *Check:* Core.
- [x] **M3-02 Drive it.** Needs M1-03, M2-05, M2-09, M3-01. Payloads change the store; `client_tick_post` advances it. *Accept:* the tick is one
  `sable-core` function, tested from encoded payloads to poses. *Check:* Core, Sunrise. *In game:* I-03.
- [x] **M3-03 Keep plot chunks.** Needs M3-01. A mixin accepts chunks in the plot grid (D-18). They stay
  when the view moves, and go when the sub-level does or the dimension changes. *Accept:* the predicate is in `sable-core` and tested at plot edges. *Check:* Core, Sunrise.
  *In game:* I-03.
- [x] **M3-04 Draw blocks.** Needs M3-02, M3-03. `submit_custom_geometry` draws each block in the bounds with `draw_model_instances` at the render pose.
  Leave out blocks that opaque blocks enclose (D-19). Rebuild a section's list only when its blocks change. Subtract the origin in
  `f64`. *Accept:* the 3×4 transform and the list of blocks come from tested `sable-core` functions. *Check:* Core, Sunrise. *In game:* I-04.
- [x] **M3-05 Light and tint.** Needs M3-04. Block light from the plot; sky light from the place in the world, as `sublevel/ClientSubLevel.java` does;
  biome tint. *Accept:* the light rule is tested in `sable-core`. *Check:* Core, Sunrise. *In game:* I-04.
- [x] **M3-06 Freeze the player until ready.** Needs M3-02. `sable:freeze_player` holds the player until the sub-level is finalized, then puts it at the
  transformed position. It lets go if the sub-level stops being tracked. *Accept:* a tested state machine in `sable-core`. *Check:*
  Core, Sunrise. *In game:* I-05.
- [ ] **M3-07 Measure drawing.** Needs M3-05. Also what it costs that Sunrise meshes plot chunks in place (D-18). Frame time with ships of about 100, 1,000 and 10,000 blocks, and a list of visible differences from Java.
  *Accept:* results in DECISIONS.md. If the API falls short, `proposals/moving-sections.md` exists and the affected tasks
  are `[BLOCKED]` by B-08. *Check:* Sunrise. *In game:* I-06.
- [x] **M3-08 Position entities on sub-levels.** Needs M3-02. An entity whose position is in a plot is moved to its world position (D-20).
  Relative moves work too. *Accept:* the choice of space is a tested `sable-core` function. *Check:* Core, Sunrise.
  *In game:* I-07.
- [BLOCKED] **M3-09 Turn entities with their sub-level, and move item frames and paintings** (B-10). As `mixin/entity/entity_rendering/` does.
  *Accept:* the turn is a tested `sable-core` function. *Check:* Core, Sunrise. *In game:* I-07.

## M4: Use and walk on sub-levels

- [x] **M4-01 Raycast.** Needs M3-01. `sable-core::raycast`: a ray against the world hit and each sub-level in its own space, nearest in world distance
  wins. Blocks come through a trait. *Accept:* tests for a miss, a turned sub-level, a start inside a block, overlapping sub-levels,
  a ray along a block edge, and a zero-length ray. *Check:* Core.
- [x] **M4-02 Crosshair.** Needs M4-01, M3-04. `client_pick` returns the plot-space block with the point in the world (D-21), so reach is
  measured from the eye as before. *Accept:* the ray and the look direction are tested in `sable-core`. *Check:* Core, Sunrise. *In game:* I-08.
- [x] **M4-03 Break, place and use blocks.** Needs M4-02. Every packet has the right block and face already. Use Item On also has the hit
  point, which is corrected as it leaves (D-21). The server works out the direction and the overlap of a placed block itself.
  *Accept:* the correction is tested in `sable-protocol`. *Check:* Core, Sunrise. *In game:* I-08.
- [x] **M4-04 Outline and breaking overlay.** Needs M4-02. Both are drawn at the render pose (D-22). *Accept:* the lines, faces and cracks
  are tested in `sable-core`. *Check:* Core, Sunrise. *In game:* I-08.
- [x] **M4-05 Choose the collision route.** Needs M2-01. Compare Sable's `SubLevelEntityCollision` with Sunrise's moving colliders
  (`client_placed_moving_colliders`): slopes, stepping, carrying, blocks that are not full cubes, and size. *Accept:* an entry in DECISIONS.md
  with source paths. Only the choice that keeps M4-06's tests possible in `sable-core` is acceptable. *Check:* Core.
- [x] **M4-06 Swept box against a turned sub-level.** Needs M4-05. The player's box against block shapes, by separating axes, in substeps. *Accept:* tests for
  flat ground, a wall, a corner, a 30° and a 50° slope (walkable limit 40°), a step, a ceiling, a fast fall that must not pass through, a
  sub-level that turns into the player, and the seam between two blocks. Constants are in NOTICE.md. *Check:* Core.
- [x] **M4-07 Stand on it and be carried.** Needs M4-06, M3-02. Apply the collision to the local player, move and turn with the sub-level, and keep its velocity
  after leaving it, with Sable's drag. *Accept:* a tested tick function: standing still on a moving and turning sub-level leaves
  the plot-space position unchanged for 200 ticks within 1e-3. *Check:* Core, Sunrise. *In game:* I-09.
- [x] **M4-08 Report position in plot space.** Needs M4-07. While the player stands on a sub-level, Move Player packets carry the plot-space position; they return
  to world space when it leaves. A mixin on `PositionSender::update` is preferred to cancelling and resending. *Accept:* the send
  decision is tested, including a sub-level removed under the player. *Check:* Core, Sunrise. *In game:* I-09.
- [x] **M4-09 Entity sub-level flag.** Not needed: entities move the same way with and without it (D-35).
- [x] **M4-10 Punch and attack.** Send `sable:punch_sub_level` under the conditions in `ClientSubLevelPunchHelper` (D-31). Attacks on
  entities on sub-levels work without code of ours (D-37). *Accept:* the vectors sent are tested for standing on the ground and on another
  sub-level. *Check:* Core, Sunrise. *In game:* I-10.
- [x] **M4-11 Sneaking.** Sneaking does not fall off a sub-level's edge. *Accept:* edge test in `sable-core`. *Check:* Core, Sunrise.
  *In game:* I-09.
- [x] **M4-12 Fitting under a sub-level.** Needs M4-06. The player stays crouched where it cannot stand (`mixin/player_standup/`). *Accept:* tested with a sub-level just
  above and just below standing height. *Check:* Core, Sunrise.

## M5: UDP, parity and other mods

- [x] **M5-01 UDP snapshots.** Needs M3-02, M1-04. Authenticate to the real server address, answer pings, and merge with TCP by tick. Return to TCP when it goes quiet.
  *Accept:* golden datagrams for all six types, and a tested connection state machine with time passed in. *Check:* Core, Sunrise.
  *In game:* I-11.
- [x] **M5-02 Seats and riding.** The player and others stay on what they ride in a plot (D-36). *Accept:* the look that the server gets is tested.
  *Check:* Core, Sunrise. *In game:* I-15.
- [x] **M5-03 Camera.** Needs M4-07. Follow a turning sub-level as `mixin/camera/` does, with a setting to turn it off. *Accept:* the angle rule is tested.
  *Check:* Core, Sunrise.
- [x] **M5-04 Block entities on sub-levels.** Chests, signs, banners. Signs have their text (D-34). Lids, patterns and skins wait for Sunrise
  (B-12). *Accept:* the place and the colours of the text are tested. *Check:* Core, Sunrise. *In game:* I-14.
- [x] **M5-05 Fluids, particles and sounds.** Needs M3-05. One PR each. Sounds, particles (D-27), fluids, and the flames and smoke of
  torches, furnaces and campfires (D-32). *Check:* Core, Sunrise. *In game:* I-13.
- [x] **M5-06 Rain, clouds and water.** Needs M3-05. No rain through a deck. Sable does nothing about clouds, and leaves "no water inside a
  hull" to other mods (D-29). *Check:* Sunrise.
- [x] **M5-07 Gizmo and debug views.** Needs M2-06, M2-07 (D-30). *Check:* Core, Sunrise. *In game:* I-12.
- [BLOCKED] **M5-08 Other mods' blocks** (B-05). Fallback appearance for unknown blocks, then stubs for Create and Aeronautics (versions in D-39). *Check:* Sunrise.
- [x] **M5-09 The view from a seat.** Needs M5-02. The view tilts with the sub-level, and Sable's two camera types show it from outside, as in
  `mixin/camera/` (D-38). *Accept:* the angles are tested in `sable-core`. *Check:* Core, Sunrise. *In game:* I-16.

## In-game checks

Only the maintainer can do these: they need the game, a NeoForge 1.21.1 server with Sable 2.0.7, and both mods installed. Agents add what to
look for. The maintainer records the date and result.
`logs/latest.log` is in the game's home folder. Lines of this mod start with `[mod_sable_sunrise`.

| ID | What to do | Expect | Result |
|---|---|---|---|
| I-01 | Join with `nf://` before the address | No "mod mismatch" screen; the player spawns | |
| I-02 | Stay for five minutes near a sub-level | `receiving sable:…` lines in `logs/latest.log`, in the order PROTOCOL.md gives; no disconnect | |
| I-03 | Start the game with `SABLE_SUNRISE_TRACE=1`, then watch a moving sub-level | Every five seconds `logs/latest.log` shows positions that follow it; its chunks are kept | |
| I-04 | Look at a turning sub-level from all sides | Right blocks, no shaking, no holes, plausible light | |
| I-05 | Log out standing on a sub-level, then join again | The player appears on it and does not fall | |
| I-06 | Look at ships of about 100, 1,000 and 10,000 blocks | Frame times for M3-07 | |
| I-07 | Watch animals and items on a moving sub-level | They stay on it | |
| I-08 | Break, place and use blocks on a turning sub-level | Outline and result match the block aimed at | |
| I-09 | Walk, jump, sneak and stand on a moving, turning sub-level, then jump off | No sliding, no being sent back, speed kept on leaving | |
| I-10 | Punch a small sub-level, then hit an animal on one | It moves away from the player; the animal is hurt | |
| I-11 | Block UDP in the firewall, join, then unblock it and join | Smooth movement both times; `logs/latest.log` says `receiving snapshots over UDP` only the second time | |
| I-12 | As an operator, run `/sable engage_gizmo` and drag an arrow; then press F3 + B | The sub-level follows the mouse along that arrow; boxes appear around sub-levels | |
| I-13 | Stand near torches, a lit furnace and a campfire on a moving sub-level | Flames and smoke start at those blocks, as often as on the ground | |
| I-14 | Put signs on a moving sub-level: standing, on a wall, hanging, and one with glowing text | The text is on the board on both sides, turns with it, and changes within a second when edited | |
| I-15 | Ride a minecart on a moving, turning sub-level, use a bucket from it, then get off | The player stays in the cart, the bucket works on the block aimed at, and getting off ends beside the cart | |
| I-16 | Sit in a minecart on a sub-level that turns and tilts. Look around, also straight down. Then press F5 four times, and turn the mouse wheel in the two outside views | The view stays on the same place of the deck and tilts with it; the mouse moves it straight. After the view from behind come one from outside that turns with the sub-level and one that does not, then the one from the front. The wheel changes the distance. Getting off ends an outside view | |
