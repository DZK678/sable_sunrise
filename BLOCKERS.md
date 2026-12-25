# Blockers

What the bridge and Sunrise cannot do at the pinned commits, and which tasks wait on it. AGENTS.md says how to handle one.
Bridge paths are in `sunrise-neoforge-bridge` at `636848e`; Sunrise paths are at `814d486`.

| ID | Where | Gap | Blocks | Upstream |
|---|---|---|---|---|
| [B-01](#b-01) | Bridge | Drops the sub-level flag on entity moves | M4-09 | [PR 17](https://github.com/horizon-rust-mod-rewrites/sunrise-neoforge-bridge/pull/17) |
| [B-02](#b-02) | Bridge | Attack, interact and swing are dropped | M4-10 | [PR 15](https://github.com/horizon-rust-mod-rewrites/sunrise-neoforge-bridge/pull/15) |
| [B-03](#b-03) | Bridge | Sneaking is dropped | M4-11 | [PR 15](https://github.com/horizon-rust-mod-rewrites/sunrise-neoforge-bridge/pull/15) |
| [B-04](#b-04) | Bridge | Section count is always 24 | plots in dimensions higher than that | [PR 16](https://github.com/horizon-rust-mod-rewrites/sunrise-neoforge-bridge/pull/16) |
| [B-05](#b-05) | Bridge | Modded block states have no name | M5-08 | not sent |
| [B-06](#b-06) | Bridge | Other players, metadata, passengers and block entities are dropped | M5-02, M5-04 | [PR 18](https://github.com/horizon-rust-mod-rewrites/sunrise-neoforge-bridge/pull/18), [PR 19](https://github.com/horizon-rust-mod-rewrites/sunrise-neoforge-bridge/pull/19) |
| [B-07](#b-07) | Bridge | One packet it cannot translate ends the session | robustness | [PR 13](https://github.com/horizon-rust-mod-rewrites/sunrise-neoforge-bridge/pull/13) |
| [B-08](#b-08) | Sunrise | No terrain meshing at a moving pose | nothing yet | none; see M3-07 |
| [B-09](#b-09) | Sunrise | A mod's crosshair target is refused past reach | nothing; solved by D-21 | none |
| [B-10](#b-10) | Sunrise | A mod cannot move an item frame or painting, or turn an entity as it is drawn | M3-09 | proposal written, not sent |
| [B-11](#b-11) | Bridge | An addon cannot change an outgoing vanilla packet | M4-03 | [PR 17](https://github.com/horizon-rust-mod-rewrites/sunrise-neoforge-bridge/pull/17) |

## B-01

**Entity moves lose their sub-level flag.** Sable adds a `bool` to the end of Move Entity Pos, Move Entity Pos Rot and Teleport
Entity (PROTOCOL.md). `translate_move_entity_pos_767_to_777`, `translate_move_entity_pos_rot_767_to_777` and
`translate_teleport_entity_767_to_777` in `src/translate/play.rs` read the vanilla fields and ignore the rest.

- **Workaround:** a position inside the plot grid implies the flag for absolute positions, but moves are relative, and Sable
  uses the flag to tell a missing sub-level from an ordinary entity.
- **Upstream proposal:** let an addon see a clientbound packet's untranslated bytes, or register a listener for bytes left
  after the vanilla fields. A general hook is better than one for Sable.

## B-02

**The player cannot hit anything.** `translate_c2s` in `src/translate/play.rs` has no case for `INTERACT`, `ATTACK` or `SWING`, so
they are dropped. This is also in the bridge's own `TODO.md`. Breaking and placing blocks work: `PLAYER_ACTION` and `USE_ITEM_ON`
are translated.

## B-03

**The server never sees the player sneak.** `translate_c2s` drops `PLAYER_INPUT`, which carries sneaking in protocol 777. In 767 it
is a `PLAYER_COMMAND`. Servers use it for the crouched pose and for sneak-placing. Sable also reads it for scaffolding on a
sub-level (`sublevel/entity_collision/SubLevelEntityCollision.java:525`).

## B-04

**Chunks in dimensions higher than 24 sections are cut off.** `translate_chunk_sections` in `src/translate/play.rs` stops after
`section_count` sections, which is always 24. Lower dimensions work, because it also stops at the end of the data. The overworld is 24
sections high, the nether and end are 16, so only dimensions of mods or data packs are affected.

## B-05

**Modded blocks cannot be mapped.** `remap_block_state` in `src/remap.rs` looks in `block_state_ids`, which nothing fills, then asks for
`unknown:block_state_<id>`. A mapper registered for a namespace is never asked. A fallback mapper sees only the number.

## B-06

**Much entity and block entity data is dropped:** `PLAYER_INFO_UPDATE`, `SET_ENTITY_DATA`, `SET_EQUIPMENT`, `SET_PASSENGERS`,
`BLOCK_ENTITY_DATA` and others fall to the default case in `src/translate/play.rs`. Other players are invisible, and seats on a
sub-level do not work.

[PR 18](https://github.com/horizon-rust-mod-rewrites/sunrise-neoforge-bridge/pull/18) forwards
`SET_PASSENGERS` for M5-02. [PR 19](https://github.com/horizon-rust-mod-rewrites/sunrise-neoforge-bridge/pull/19)
translates `BLOCK_ENTITY_DATA`, the types of block entities and the text of signs for M5-04. No PR covers other players, metadata and
equipment yet.

## B-07

**One bad packet disconnects the player.** An error from a translator ends the read loop in `src/proxy.rs`. It should log and drop
that packet. Related bugs in the bridge's `TODO.md`: the pitch in Teleport Entity is read unsigned, and Set Simulation
Distance uses the wrong 767 ID. [PR 14](https://github.com/horizon-rust-mod-rewrites/sunrise-neoforge-bridge/pull/14) fixes both.

## B-08

**Sunrise has no public way to mesh terrain at a turning pose.** Its section meshes are drawn in place. The public route is
`draw_model_instances`, one copy for each block (DECISIONS.md D-12). It is expected to lack smooth lighting, fluids and block
entities, and its cost for a large ship is unknown. M3-07 measures it. If it falls short, write `proposals/moving-sections.md`
for the maintainer and block the affected tasks.

## B-09

**`client_pick` cannot return a plot-space block.** `accept_client_pick` (`crates/sunrise-client-gameplay/src/game/native_hooks/client_pick_client.rs:132`)
refuses a hit farther from the eye than block reach, and turns it into a miss. A plot-space point is about 20 million blocks
away. The function takes no mixin, but it measures only to the point and not to the block. So this mod gives the point in the
world (DECISIONS.md, D-21).

## B-10

**Entities on a sub-level stand upright, and item frames and paintings are missing.** On the client `EntityRef::set_pos` returns
`Unavailable` for item frames and paintings (`crates/sunrise-client-gameplay/src/game/modding/native_entity_motion_client.rs:201`). No
hook turns an entity as it is drawn. `mobs::render::base_transform_at` takes a mixin, but armor stands, minecarts and displays do
not use it, and of the vanilla entities that Sable leaves in a plot only the snow golem does.

- **Proposal:** `proposals/entity-draw-transform.md`, for the maintainer to review. It is not sent.

## B-11

**An addon cannot change an outgoing vanilla packet.** Sunrise sends the hit point in Use Item On relative to the block. For a block
of a sub-level that is wrong (DECISIONS.md, D-21), and the server ignores a use whose point is not at the block. The number cannot be
repaired from the packet, because it is 20 million blocks off and an `f32`. Sunrise has no hook that changes a packet, and
`remote_use_item_on` takes no mixin. PR 17 lets an addon replace a packet's data in the bridge. This mod then puts in the point it
found when it picked the block.
