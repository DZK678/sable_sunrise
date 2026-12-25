# Blockers

What the bridge and Sunrise cannot do at the pinned commits, and which tasks wait on it. AGENTS.md says how to handle one.
Bridge paths are in `sunrise-neoforge-bridge` at `0cf5901`; Sunrise paths are at `814d486`.

| ID | Where | Gap | Blocks | Upstream |
|---|---|---|---|---|
| [B-01](#b-01) | Bridge | Drops the sub-level flag on entity moves | M4-09 | [PR 17](https://github.com/horizon-rust-mod-rewrites/sunrise-neoforge-bridge/pull/17) |
| [B-05](#b-05) | Bridge | Modded block states can have the wrong name | M5-08 | not sent |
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

## B-05

**Blocks of other mods cannot be mapped reliably.** `rebuild_block_states_from_registry` in `src/remap.rs` names their states from the
server's list of blocks. The list does not say how many states a block has, so it counts one for each. After the first block with several
states, every name is wrong. A fallback mapper sees only the number.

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

## B-12

**Block entities on a sub-level are drawn at rest.** Lids stay closed, banners have no patterns and heads of players have no skin (DECISIONS.md,
D-34). `BlockEntityDrawContext::block_entity` draws a block entity with its data at any pose, but Sunrise lends that context only while
it draws an entity.

- **Proposal:** `proposals/world-block-entity-draw.md`, for the maintainer to review. It is not sent.
