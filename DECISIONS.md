# Decisions

Newest last. Add an entry when a later reader would ask "why is it like this?". Do not rewrite old entries; supersede them.

## Pinned versions

[scripts/pins.txt](scripts/pins.txt) is what the scripts read. This table explains it.

| What | Version | Commit |
|---|---|---|
| Sunrise SDK | 26.3, protocol 777, `sdk-814d486a…` | `814d486a73389a36d02a4e5b1e04e43edd13a439` |
| horizon-mixins | matches that SDK | `e59da9094f0c2fdda6c627fe9eff22dec6a906f0` |
| sunrise-neoforge-bridge | 0.1.1 | `cbdf3d067deb4383aa71c828d51c6a1f0dd45b42` |
| Sable (reference) | 2.0.7, Minecraft 1.21.1, protocol 767 | `b3ce94b20b614822a255e13ee44aff9ff39cb699` |
| sable-companion (reference) | MIT | `652ecf0e051846f3a433dd20126dd4d64ec3793a` |
| Rust | 1.99.1 | `rust-toolchain.toml` |

The Sunrise commit is written in `scripts/pins.txt` and `sunrise-mod.toml`; `check-sunrise.sh` fails if they differ. The
hash of the prebuilt mod tool in that script belongs to the same pin.

## Answers from the maintainer, 2026-12-25

### D-01: The game-independent crates live inside the mod folder

`cargo sunrise-mod` refuses path dependencies outside the package. So `sable-core` and `sable-protocol` are in
`crates/sable-sunrise/crates/`, and the root workspace lists them as members and excludes the mod. The mod cannot be a
member, because it depends on `.sunrise/sdk`, which does not exist on a fresh checkout. Nested manifests cannot inherit
from the workspace, because the packer refuses that.

### D-02: Pin Sunrise 814d486

It is the commit the bridge pins, and a published SDK exists for it. Read Sunrise HEAD if useful, but build and cite the pin.
Move the pin only after the bridge moves.

### D-03: Use the bridge as a separate mod, and fix its gaps upstream

The bridge is a run-time dependency at a pinned commit, not a fork or a vendored copy. Its gaps are fixed by PRs to its
repository. Tasks that need one are `[BLOCKED]` until it is merged and the pin moves. PRs come from a fork, since this
project's account cannot push there.

### D-04: Only NeoForge 1.21.1 with Sable 2.0.7

Companion mods (Create, Aeronautics and others) come after Sable itself works, in M5.

### D-05: Golden vectors are derived by hand

There are no packet captures. Vectors are worked out from the Java codecs and labelled so. A wrong reading of the Java
would therefore pass its own test, so replace or confirm vectors when a real capture exists.

### D-06: Typed API, then narrow mixins, then OVERWRITE

`OVERWRITE` needs an entry in this file. If M3 needs a change to Sunrise itself, the task becomes `[BLOCKED]` and a draft goes
to `proposals/` for the maintainer to review. Nothing is sent to Sunrise without their decision.

### D-07: One branch and PR for each task

Agents merge their own PRs once CI is green. Only the bootstrap went straight to `main`.

### D-08: Fetch over HTTPS, push over SSH

`origin` is `https://github.com/DZK678/sable_sunrise.git`. The maintainer's `gh` token has no `workflow` scope, so pushes that
touch `.github/workflows/` fail over HTTPS.

### D-09: MIT, no copied Java, AI disclosed

Original code is MIT. Java from Sable is not copied, except constants and short formulas needed for parity, listed in
NOTICE.md. `sable-companion` (MIT) is the reference for maths. The README discloses AI assistance.

## Made during the bootstrap

### D-10: Always offer Sable's channels and never answer `udp_activation`

All 17 channels are mandatory, so a server refuses a client that lacks one. The server stays on TCP until the client sends
its UDP authentication, so ignoring the token is a complete fallback, not a degraded one. Since M5-01 it is answered (D-25).

### D-11: Consume Sable payloads on the game thread, in packet order

Bridge handlers run on its proxy thread. Handling a payload there would race the chunks around it. The handler returns
`PayloadAction::PassThrough`, the payload reaches Sunrise in order, and this mod reads it in `Hooks::client_packet`. At the pin
Sunrise ignores a payload on a channel it does not know (the `_ => {}` arm in
`crates/sunrise-client-gameplay/src/game/network/remote/mod_client.rs`). M1-03 proves this in the game.

### D-12: Draw sub-levels with the public model instance API first

`WorldDrawContext::draw_model_instances` takes an `f64` origin and a 3×4 transform for each copy, and hidden faces, which is
enough for a turning block. It needs no engine change, so M3 is not blocked. Its cost for large ships and its lighting are not
measured; M3-07 does that, and only a measured shortfall justifies a proposal to Sunrise.

### D-13: CI downloads the prebuilt mod tool

`check-sunrise.sh` takes `cargo-sunrise-mod` from the pinned SDK release instead of compiling it, and checks a SHA-256 written in
the script. The hash is from that release's `SHA256SUMS`, whose signature was checked against Sunrise's release key.

### D-14: `sunrise-integration` is skipped through a `changes` job

GitHub's `paths` filter covers a whole workflow. The two jobs share one, so a small job compares the commits instead. It also
runs the build when a script or pin the build uses changes.

### D-15: Both `Cargo.lock` files are committed

The mod's own lock pins what the Sunrise SDK's API crate pulls from crates.io. `cargo sunrise-mod build` wrote it in CI, and it was
copied from the built package, since nothing can write it locally. After moving the Sunrise pin, delete it, let CI build, and
commit the one inside the new `.smod`.

## Made during M1

### D-16: Session state follows Sunrise's login and logout, not the bridge's session hooks

The bridge's `register_session_hooks` callbacks run on proxy threads, and nothing orders them against the packets the game
handles. After a quick rejoin, the old connection's disconnect can also arrive after the new one's connect, and `SessionInfo` cannot tell
them apart. `Hooks::client_player_logging_in` and `client_player_logging_out` run on the game thread. Login fires while the
login packet is handled, before any payload that follows it. So `sable_core::session::Session` needs no hand-over between
threads. The bridge's hook is still the way to learn the real server address for UDP (M5-01).

## Made during M2

### D-17: Physics settings are accepted and not decoded

`physics_property`, `floating_material` and `dimension_physics` only feed Sable's server physics, lift and propellers, which
are out of scope (AGENTS.md, rule 5). Their readers in the Java are `sublevel/system/SubLevelPhysicsSystem.java`,
`sublevel/ServerSubLevel.java`, `physics/floating_block/` and `api/block/`. So `Clientbound::decode` returns `None` for
them, and this mod needs no NBT reader. The channels are still offered, because the server refuses a client without them.
If a companion mod's client side needs one in M5, PROTOCOL.md has the layouts.

## Made during M3

### D-18: Plot chunks are kept with the message Sunrise's own servers send

Sunrise refuses a chunk outside the view distance, and hides the others when the view moves. The exception is its list of far
columns, which a server changes with a `far` message on `sunrise:levels`. The client takes that message from any server. So a
`RETURN` mixin on `net::Session::poll` writes one in front of each received plot chunk, or in front of the bundle that holds
it, and another when a sub-level has gone. From there on it is all Sunrise's own code.

The plan was to patch `remote_chunk_in_range`. Neither it, nor `remote_chunk`, nor the packet hook's own function can take a mixin
(ARCHITECTURE.md says how to look that up), and it would only have let a chunk in until the view next moved.

- Sunrise closes the connection when more than 4,489 columns are to be kept. `sable_core::chunks` never asks for more.
- Messages are written when packets are received, which can be frames before they are handled. So a chunk on its way is
  not dropped, and the bookkeeping belongs to the connection, not to the login.
- Sunrise draws far columns where they are. A section is meshed there only when all eight columns around it are here, once
  for each change, and it is 20 million blocks away from the camera. M3-07 measures what that costs.

### D-19: Blocks are drawn as copies of their models, and faces are not hidden

`draw_model_instances` draws copies on the GPU, unless a copy has `hidden_faces` set: then Sunrise bakes it on the CPU each frame.
The plan was to hide the faces between full blocks. That would put nearly every block of a ship on the slow path, to leave out
faces that nobody can see. So `sable_core::blocks` leaves out whole blocks that opaque blocks enclose, and hides no single face.

Known differences from Java: the faces between two blocks of glass or ice are visible, a block with several random models always
has the same one, there is no ambient occlusion, all sides of a block have the light of its brightest side,
and all tinted faces of a block have the first tint. M3-07 measures the speed and decides what is worth more work.

### D-20: Entities in a plot are moved, not drawn elsewhere

Java leaves some entities in the plot and changes how they are drawn, and moves the others to the world. Sunrise has no hook for
the first, so `entities.rs` moves the client's copy of both to the world after each tick. That also makes culling, light and name tags
right. The server is not told, and relative moves still work: Sunrise counts them from the last position that was sent.

- The game eases an entity from where we put it to its new place in the plot. `sable_core::rider` works out that place from
  the length of a step, and eases in plot space instead.
- An entity that comes onto a sub-level is out of sight for up to three ticks, until the game has eased it into the plot.
- It does not tilt with the sub-level (B-10).

### D-21: A crosshair target has its block in the plot and its point in the world

`accept_client_pick` refuses a target whose point is past the player's reach, and takes no mixin. It does not compare the point with
the block. So `client_pick` returns the plot-space block, state and face, but the point in world space. Reach, and the choice
between a block and an entity, are then right without any patch.

- Sunrise sends the point in Use Item On relative to the block, which is wrong for such a target. A filter in the bridge puts the right
  one in as the packet leaves (`sable-protocol/src/vanilla.rs`). It runs on the thread of the network, a little after the use. So
  `sable-core/src/picked.rs` keeps the last point on each of the last 16 blocks.
- The outline and the breaking overlay are drawn at the block, so in the plot. M4-04 draws them on the sub-level.

### D-22: This mod draws the outline and the cracks of blocks in sub-levels

Sunrise draws both at the block, which is in the plot, and none of the functions that do so take a useful mixin.

- **When:** `block_highlight` comes after all of the game's own checks, such as a hidden HUD or adventure mode. This mod cancels it for
  a block of a sub-level and draws the outline itself. `client_break_progress` tells about every crack.
- **Outline:** the lines follow the outer edges of the block's outline shape. They stay 2.5 pixels wide and 40% black, so they do not
  follow the High Contrast Block Outline setting or grow on very wide screens.
- **Cracks:** they are drawn on the outline shape, not on the model, so they can be a little off on a block such as a flower. Each of
  the ten stages has an optional render pipeline with the game's own texture and blending.

### D-23: The player collides with sub-levels through this mod's own code

`sable_core::collision` works out the move, and three hooks apply it. No mixin is needed. `SCG` is
`crates/sunrise-client-gameplay/src/game` in Sunrise.

- `entity_move` gives the movement and lets a mod change it before the game's own collision runs. Java hooks in at the same place:
  `EntityMixin` in `mixin/entity/entity_sublevel_collision/` redirects `Entity.collide`. It fires for the client's own player
  (`crates/sunrise-sim/src/motion/integrate.rs`, `move_ordinary`). It has no host, so the block shapes near the player are read in
  `player_tick_pre`.
- `living_travel_moved` changes the velocity after the move, before gravity and drag.
- `player_tick_post` carries the player and sets the ground flag. Sunrise sends the position after it (`tick_remote_player` in
  `SCG/network/remote/tick_client.rs`).

Sunrise's moving colliders are not used, although they are turned boxes too:

| | Sable (`sublevel/entity_collision/SubLevelEntityCollision.java`) | Sunrise (`crates/sunrise-core/src/geometry/oriented.rs`) |
|---|---|---|
| Where they come from | Any sub-level | An entity to which a server gave a collider. A client mod can't add one, and `client_placed_moving_colliders` (`SCG/modding/native_colliders_client.rs`) takes no mixin |
| Slopes | Up to 40° is ground, steeper is a wall | One world axis at a time (`collide`). Slopes are climbed as steps (`step_heights`), with no limit on the angle |
| Player's box | Turns with the sub-level | Stays in line with the world |
| Carrying | In the substeps, also during a jump | After all entities have ticked, only while standing |
| Blocks that are not full cubes | Every box of the shape | Every box it is given |
| Size | The blocks near the player | A grid over all boxes, which a mod would have to keep up to date |

The Java class is not translated (D-09). The rules a player notices stay the same: the 40° limit, at least 8 substeps, a box that turns
with the sub-level, stepping up, and carrying until there is no block near.

### D-24: Sub-levels move before the player, and carry them after

A tick goes in this order, as in Java:

1. `client_tick_pre` moves the sub-levels. This was in `client_tick_post` until M4-07, and the player would then have stood on them one
   tick behind.
2. `player_tick_pre` reads the blocks near the player.
3. The game moves the player. `entity_move` and `living_travel_moved` put the collision with sub-levels in.
4. `player_tick_post` moves the player along with their sub-level by `move_by`, so blocks of the world still stop them. Then the game
   sends the position.

`sable_core::walker` holds the state between these steps. Differences from Java that a player may notice:

- Blocks of a sub-level have no friction, step sound or bounce of their own. Ice and slime feel like stone.
- Running into a sub-level does not end sprinting, and does no damage.
- Scaffolding is as solid as its collision shape says, so one cannot sink through it.
- Who sneaks stops at the edge of the sub-level that they ride, as in Java. They cannot step from there onto blocks of the world or onto
  another deck that is lower than a step. From the ground onto a sub-level they cannot sneak at all, because the game decides that alone.
- Who has to crouch below a sub-level is slowed down by `movement_input_update`, because the game looks only at blocks of the world for
  that. They can still sprint there.

## Made during M5

### D-25: UDP is read once a tick, and authentication is repeated

The server sends snapshots over UDP after it got the token back, and everything else stays on TCP. A datagram has the same body as the TCP
payload, and both go into the same buffers, which sort by tick. So it does not matter which way a snapshot comes.

- The bridge gives the address of the real server to the handler of `sable:udp_activation`. The game itself is connected to the bridge.
  The token goes only to that address.
- Only the lookup of the address has a thread. The socket never blocks and is read in `client_tick_pre`, because sub-levels move only there.
- Java sends the token once. Here it goes out every second, up to ten times, until the server is heard. A lost datagram then does not cost
  the whole session its UDP.
- After 30 quiet seconds the socket closes. The server has then gone back to TCP, because ten of its pings had no answer. If only the way
  to the client is blocked, sub-levels stand still for those 25 seconds. That is the same in Java, and the client can't tell the server.
- Datagrams are dropped while there are no sub-levels, so that late ones from the last dimension do not set the clock.
- The setting `udp` turns it off, like `attempt_udp_networking` in Sable's client settings.

### D-26: The camera is changed through hooks, and only its place needs a correction

- `render_frame_pre` turns the player by as much as their sub-level turned about the vertical axis since the last frame. The setting
  `turn_with_sub_levels` turns that off. Java has no such setting.
- `camera_position` moves the eye onto the bend that a turning sub-level carries it along. The game would move it in a straight line. The
  crosshair starts at the same place.
- `camera_distance` keeps the third-person camera from going through sub-levels.
- Sable's own camera types, and the view that tilts with the sub-level, are only for players in a seat (D-38).

### D-27: Sounds and particles start in the world, and stay there

The server and the game's own block code start them in plots. `play_sound` moves a sound to where its sub-level is at that moment. A long
sound does not follow the sub-level afterwards, because a live refresh can change only volume and pitch.

`client_particle_add` moves a particle before the game compares its distance to the camera. The crumbs of a broken block do not pass there,
so a mixin on `ParticleEngine::push` moves those. Differences from Java:

- Particles do not travel with the sub-level or collide with it.
- Notes have another colour on a turned sub-level, because the game passes the colour as a velocity.
- Some blocks have no ambient particles (D-32).

The poses are copied once a tick into `places.rs`. A mixin and the particle engine have no access to the connection, and its lock could be
held when they run.

### D-28: Water and lava are drawn as copies of our own models

The game has no model of a fluid to copy, so the mod brings one face of each fluid in three directions. A copy is moved into place and
stretched to the height of the surface. The game then does the light, the animation, the order of see-through faces and shader packs.

Differences from Java: the surface is flat in each block and steps between blocks, it always shows the still texture, one sub-level has
one colour of water, the texture of a low side is squeezed, and fluids of other mods are not drawn.

### D-29: Rain stops at sub-levels, water inside a hull waits for other mods

All rain of the game asks `motion_blocking_height` where to end, so one mixin covers what is drawn, the splashes and the sound. The
columns around the camera are looked up once a tick while it rains.

`camera_submersion` gives the view and the fog of water or lava when the camera is in that of a sub-level. Differences from Java: lava
shows when the camera is in it, not just before, and powder snow on a sub-level is left out.

Two things in the plan for this task are not in Sable 2.0.7:

- It has no code for clouds.
- It can keep water out of a hull, but only in regions that another mod marks through `WaterOcclusionContainer.addRegion`. Sable never
  calls that itself. It belongs to M5-08.

### D-30: Gizmo mode is an empty screen, and debug views use the game's own switches

`sable:enter_gizmo_mode` opens a screen that belongs to this mod and has nothing on it. That frees the mouse and shows the world behind.
The arrows are drawn in the world, and the mouse is turned into a direction with the camera of that frame. Differences from Java:

- The nearest arrow is taken, not the first in the list.
- A sub-level is moved at most once a tick, because the server does not look more often.
- Both picking and dragging start at the camera. Java drags from the player's eye, which is elsewhere in third person.
- A sub-level cannot be dragged to a place more than 100 blocks from the camera. With the mouse almost along the plane of the arrow, a small
  move would otherwise send it out of sight.

The move goes out as a plain `custom_payload` packet. `send_payload_to_server` is only for channels that the game itself has negotiated, and
here the bridge did that. The bridge passes the packet on unchanged. Punching (M4-10) can use the same way.

The boxes of sub-levels appear with those of entities (F3 + B). The lines about playback are an entry of their own in the debug options and
start off, since the game leaves that choice to the player. Two options for developers of Sable are left out: the borders of loaded chunks
and the boxes of snapshots.

### D-31: A punch is sent when the attack key goes down on a block

`interaction_key_mapping_triggered` tells of the press, and `crosshair_target` of the block. The hit is known in the world, so it goes back
into its block with the pose of the last tick. Differences from Java:

- A creative player never punches. Java lets them with an item that breaks nothing, such as a sword.
- Holding the key while the crosshair wanders to another block is not another punch.
- The cooldown is left to the server, which counts it for each player anyway.
- Rowing with a paddle is left out. Sable has a tag for paddles, but only other mods put items into it (M5-08).

### D-32: This mod makes the flames and the smoke of torches, furnaces and campfires itself

The game gives blocks their ambient particles only around the player, and a mod cannot ask for them elsewhere. Java calls the game's own
method at blocks near the player in each plot, so it covers every block. Here `sable-core/src/ambience.rs` has its own small list, and
`add_particle` adds the result to the world. The places and the odds are those of the game, so that a ship looks like the ground beside it.

- Left out: candles, end rods, leaves, portals, dripping fluids and everything else that is not on the list, and the crackling of fires.
- The game picks random blocks. This picks each block on the list with the same odds, because it knows where they are.

### D-33: Messages go to the game's log through the `log` crate

The maintainer approved this dependency. It is the first one from outside, and the SDK already uses the same version. The game writes
`INFO` and above to `logs/latest.log`, with the module path in front of each line, and drops `DEBUG`. So the positions that
`SABLE_SUNRISE_TRACE` asks for are `INFO` too.

### D-34: Signs are drawn as blocks, with their text drawn over them

A block's model from `block_state_model` already holds what the game draws for its block entity: a closed chest, a plain banner, a head. The
game can also draw a block entity with its data at any place (`BlockEntityDrawContext::block_entity`), but it lends that context only while
it draws an entity, and a sub-level is none. So only the text of signs is added, with `WorldDrawContext::text`. The places and the colours
are those of the game, in `sable-core/src/signs.rs`.

- Text is read again every 10 ticks, because nothing tells a mod that the data of a block entity changed.
- Lids do not open, bells do not swing, banners have no patterns, and heads of players have no skin. Showing these needs a way to draw a block
  entity in the world, so it is a proposal for Sunrise (B-12).
- A line that is too long for the sign is not cut off. Players cannot write one, but commands can.

### D-35: The sub-level flag of entity moves is not used

Sable adds a `bool` to the end of Move Entity Pos, Move Entity Pos Rot and Teleport Entity. It is true for an entity that lives in the plot,
such as a seat, and false for one that stands on the sub-level. Java then moves each in its own way. Here `sable-core/src/rider.rs` moves
both the same way, from the position alone (D-20), and an entity whose sub-level is missing stays in the plot, where nobody sees it.

- Turning entities with their sub-level (M3-09) needs to know which entities live in the plot, because only their yaw is in plot space. The
  bridge lets an addon read these packets, so nothing blocks that part.

### D-36: A seated player looks into the world here, and out of the plot on the server

The server keeps what the player sits on in the plot, and takes their yaw and pitch as if they were in the plot too. Java turns the look into the
plot when the player sits down, and turns the camera instead. Here the look stays in the world, so that the camera, the crosshair and the yaw
that follows the sub-level (D-26) work as for a player who stands. The bridge's filter turns the look as Move Player Rot and Use Item leave.

- What the player sits on is moved into the world in `player_tick_pre` too, because the game puts the player onto it right after that. The game
  has already seated other passengers by then, so they are moved as far as their vehicle.
- The game sends a rotation only when the player's own changes. So a sub-level that tilts under a player who keeps still leaves the server with
  the old one until the mouse moves.
- With Sable alone, only minecarts can be ridden in a plot. The seats of Create come with M5-08.

### D-37: Attacks need no code

Entities of a plot are in the world on the client (D-20), so the game's own crosshair finds them, and an attack only names the entity. The
point in Interact At is measured along the axes of the world. On a tilted sub-level it can name the wrong part of an armor stand.

### D-38: Who sits looks at the deck, and the game gets the same look in the world

In Java the yaw and pitch of a seated player are those on the deck, and the camera is turned by the sub-level on top. `sable-core/src/seat.rs`
keeps that look, and gives the player the one in the world that means the same in each frame. So the crosshair and the filter of D-36 work as
before, and the server gets the same look for as long as the mouse is still. This supersedes what D-36 says about that.

- `player_turn` changes the turn of the mouse, so that it goes along the deck. In the world, the view would stop at the point right below.
- `compute_camera_angles` adds the roll. It is worked out for the way that Sunrise turns its camera (`rotation_with_roll` in
  `crates/sunrise-level/src/camera_math.rs`).
- The filter uses the pose that the last frame was drawn with, because the look in the world belongs to that.
- The eye is above the seat on the deck, not in the world. Java moves the whole player so (`EntityRidingSubLevelVehicleHelper.java`). Here
  only the camera and the crosshair move, and the player is drawn upright (B-10).
- Sunrise has a fixed list of three cameras. The two views from outside are its view from behind, moved by `camera_position`. F5 brings them
  after that one, as in Java.

Differences from Java:

- With the setting `turn_with_sub_levels` off, the view from a seat does not turn or tilt. The setting has no effect on the views from outside.
- In the view from outside that stays level, Java's server still turns the look by the sub-level. Here the server gets the way that the player
  looks.
- Sub-levels that hang on the one the player sits on are in the way of the view from outside. Java finds such links through block entities
  (`getConnectedChain` in `SubLevelHelper.java`), which this mod does not read.
- The view from a bed on a sub-level does not tilt.
- With the game's minecart improvements experiment on, the view does not tilt while the cart moves along its rails. Sunrise does not run
  `compute_camera_angles` then (`frame_camera` in `crates/sunrise-client-gameplay/src/game/interface/perspective.rs`).

### D-39: M5-08 is for Create 6.0.10 and Create Aeronautics 1.3.3

The maintainer chose the latest versions for NeoForge 1.21.1. On 2026-12-26 Modrinth has these releases as the latest. The number of states of
a block can change between versions, so the counts for the bridge (B-05) belong to exactly these.
