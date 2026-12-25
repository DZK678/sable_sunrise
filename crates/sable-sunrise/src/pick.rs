//! Lets the crosshair point at blocks of sub-levels.

use crate::places;
use mod_api::{BlockHit, BlockPos, BlockShapeKind, ClientHost, CrosshairTarget, LevelRef};
use sable_core::raycast::{Corners, Face, Shapes, cast_sub_levels, look_direction};
use sable_core::sublevel::{SubLevel, SubLevels};
use sable_core::vec3::{Vec3, add, distance, scale};
use std::ops::ControlFlow;

/// Longer than any reach, in blocks. Sunrise refuses a target that is past the player's own reach.
const LONGEST_REACH: f64 = 64.0;

/// The block of a sub-level under the crosshair, if it is nearer to the eye than what the game has
/// found.
///
/// The block is in plot space, but the point on it is in the world. Sunrise measures reach to the
/// point, and all it asks of the block is that it is loaded (DECISIONS.md, D-21).
pub fn target(
    levels: &SubLevels,
    dimension: &str,
    host: &dyn ClientHost,
    eye: Vec3,
    partial_tick: f64,
    found: Option<CrosshairTarget>,
) -> Option<CrosshairTarget> {
    let level = host.level(dimension)?;
    let look = look_direction(host.local_player()?.entity().rotation(host)?);
    let limit = match found {
        Some(CrosshairTarget::Block { hit, .. }) => distance(eye, hit.point),
        Some(CrosshairTarget::Entity { point, .. }) => distance(eye, point),
        _ => LONGEST_REACH,
    };
    let end = add(eye, scale(look, LONGEST_REACH));
    let kind = BlockShapeKind::Outline;
    let outlines = LevelShapes { host, level, kind };
    let pose = |sub_level: &SubLevel| sub_level.render_pose(partial_tick);
    let (plot, hit) = cast_sub_levels(eye, end, limit, levels, pose, &outlines)?;
    places::pick(hit.block, hit.point);
    let point = pose(levels.get(plot)?).point_to_world(hit.point);
    let [x, y, z] = hit.block;
    Some(CrosshairTarget::Block {
        pos: BlockPos::new(x, y, z),
        state: level.block_state(host, hit.block)?,
        hit: BlockHit::new(point, normal(hit.face), hit.inside),
    })
}

/// The shapes of the blocks in the game's level.
pub struct LevelShapes<'a> {
    pub host: &'a dyn ClientHost,
    pub level: LevelRef,
    pub kind: BlockShapeKind,
}

impl Shapes for LevelShapes<'_> {
    fn boxes(&self, block: [i32; 3]) -> Vec<Corners> {
        let mut boxes = Vec::new();
        if let Some(state) = self.level.block_state(self.host, block) {
            let mut visit = |[a, b, c, d, e, f]: [f64; 6]| {
                boxes.push([[a, b, c], [d, e, f]]);
                ControlFlow::Continue(())
            };
            // `None` is a block without a shape.
            let level = self.level;
            let _ = level.visit_block_shape(self.host, state, block, self.kind, &mut visit);
        }
        boxes
    }
}

fn normal(face: Face) -> [i32; 3] {
    let mut normal = [0; 3];
    normal[face.axis] = if face.positive { 1 } else { -1 };
    normal
}
