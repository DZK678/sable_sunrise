# Proposal to Sunrise: let a mod place and turn an entity as it is drawn

**Status:** draft for the maintainer. Not sent. Written against Sunrise `814d486`.

## Problem

Some mods have parts of the world that move and turn, such as ships. An entity on one has to be drawn where the ship is and tilted
with it. NeoForge mods do this with a mixin on `LevelRenderer.renderEntity` that changes the position and the pose stack.

A Sunrise mod can do half of it:

- `EntityRef::set_pos` moves the client's copy, but returns `MoveWriteError::Unavailable` for item frames and paintings.
- `render_living_pre` can cancel a living entity's drawing, but cannot change its transform.
- `sunrise_client_lib::mobs::render::base_transform_at` is replaceable. Mobs use it, but armor stands, minecarts, displays, item
  frames and paintings are placed by other code.

## Proposed hook

```rust
/// Before an entity is culled and drawn, once a frame for each entity.
#[hook(side = "client", contract = "listen")]
fn entity_draw_transform(
    entity: EntityRef,
    partial_tick: f32,
    /// Where its feet are drawn, in the world. Change it to draw the entity elsewhere.
    position: &mut [f64; 3],
    /// A turn about its feet, `[x, y, z, w]`. It is applied before the entity's own yaw.
    rotation: &mut [f32; 4],
);
```

- It covers every kind of entity, item frames and paintings too.
- Culling, light, shadow, name tag and leash use the changed position.
- It does not change the entity: collision, picking and packets stay as they are.
- Without a listener it costs one branch for each frame.

## Smaller alternative

Accept item frames and paintings in the client arm of `EntityRef::set_pos`. They would then be in the right place on a ship that
does not turn, but would still not tilt.

## What this mod does until then

It moves the client's copy of each entity every tick (DECISIONS.md, D-20). Entities stand upright on a tilted ship, and item frames
and paintings are missing.
