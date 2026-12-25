# Proposal to Sunrise: draw a carried block entity from `submit_custom_geometry`

**Status:** draft for the maintainer. Not sent. Written against Sunrise `814d486`.

## Problem

`BlockEntityDrawContext::block_entity` draws a block entity that a mod carries, "a moving structure's chest, sign, banner". A mod gets
that context only in hooks that draw an entity, such as `render_player_pre` or a renderer for its own entity type.

A mod whose moving structures are no entities draws them in `submit_custom_geometry`. Its `WorldDrawContext` has
`draw_model_instances`, which draws a block entity without its data: a plain banner, a head without a skin. A client-only mod
cannot add an entity type either, because the server does not know it.

## Proposed method

```rust
pub trait WorldDrawContext {
    /// Draws `entity` as `BlockEntityDrawContext::block_entity` does, under `pose` (row-major 3×4) placed at `origin` in the
    /// world, in `light`.
    fn block_entity(
        &mut self,
        origin: [f64; 3],
        pose: [f32; 12],
        entity: &SceneBlockEntity,
        light: LightCoords,
    ) -> Result<(), BlockEntityDrawRefusal>;
}
```

- It is the call that exists, with the arguments that `WorldDrawContext::text` and `ModelInstance` already have.
- A lid that opens needs one more argument, because `block_entity` draws at rest: how far it is open, from 0 to 1.

## What this mod does until then

It draws the models of `block_state_model`, and the text of signs with `WorldDrawContext::text` (DECISIONS.md, D-34).
