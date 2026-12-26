# Blockers

What the bridge and Sunrise cannot do at the pinned commits, and which tasks wait on it. AGENTS.md says how to handle one.
Bridge paths are in `sunrise-neoforge-bridge` at `cbdf3d0`; Sunrise paths are at `814d486`.

| ID | Where | Gap | Blocks | Upstream |
|---|---|---|---|---|
| [B-05](#b-05) | Bridge | Modded block states can have the wrong name | M5-08 | [PR 24](https://github.com/horizon-rust-mod-rewrites/sunrise-neoforge-bridge/pull/24) |
| [B-08](#b-08) | Sunrise | No terrain meshing at a moving pose | nothing yet | none; see M3-07 |
| [B-09](#b-09) | Sunrise | A mod's crosshair target is refused past reach | nothing; solved by D-21 | none |
| [B-10](#b-10) | Sunrise | A mod cannot move an item frame or painting, or turn an entity as it is drawn | M3-09 | proposal written, not sent |
| [B-12](#b-12) | Sunrise | A mod can draw a block entity with its data only while an entity is drawn | nothing; open lids, banner patterns and skins are missing | proposal written, not sent |

## B-05

**Blocks of other mods cannot be mapped reliably.** `rebuild_block_states_from_registry` in `src/remap.rs` names their states from the
server's list of blocks. The list does not say how many states a block has, so it counts one for each. After the first block with several
states, every name is wrong. A fallback mapper sees only the number.

[PR 24](https://github.com/horizon-rust-mod-rewrites/sunrise-neoforge-bridge/pull/24) lets an addon give the number of states of a block. After it is merged and the pin has moved, M5-08 has to count every block of the
mods in D-39. Blocks of a mod that nobody counts still make the names after them wrong, and a mapper is not told which state of a block it is.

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

## B-12

**Block entities on a sub-level are drawn at rest.** Lids stay closed, banners have no patterns and heads of players have no skin (DECISIONS.md,
D-34). `BlockEntityDrawContext::block_entity` draws a block entity with its data at any pose, but Sunrise lends that context only while
it draws an entity.

- **Proposal:** `proposals/world-block-entity-draw.md`, for the maintainer to review. It is not sent.
