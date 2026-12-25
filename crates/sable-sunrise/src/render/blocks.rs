//! Draws the blocks of sub-levels as copies of their models (DECISIONS.md, D-19).

use mod_api::{BlockState, ClientHost, HostBlockStates, LightCoords, ModelInstance, ModelRef};
use mod_api::{Overlay, WorldDrawContext};
use sable_core::blocks::{Block, DrawnBlocks};
use sable_core::chunks::Chunk;
use sable_core::plot::PlotCoord;
use sable_core::sublevel::{SubLevels, Uuid};
use std::collections::HashMap;

/// Most sections to read in one tick, so that a large ship does not stop the game when it appears.
const SECTIONS_PER_TICK: usize = 32;
/// White, which changes no colour. M3-05 replaces it.
const NO_TINT: u32 = 0xFFFF_FFFF;

/// The blocks of every sub-level, ready to draw.
#[derive(Default)]
pub struct BlockRenderer {
    // By identity too, because a plot is used again.
    sub_levels: HashMap<(PlotCoord, Uuid), DrawnBlocks<BlockState>>,
    looks: HashMap<BlockState, Look>,
}

/// What a block state looks like.
#[derive(Clone, Copy)]
struct Look {
    /// `None` when there is nothing to draw, as for air.
    model: Option<ModelRef>,
    opaque: bool,
}

impl BlockRenderer {
    /// A chunk arrived.
    pub fn chunk_changed(&mut self, chunk: Chunk) {
        let in_plot = PlotCoord::from_chunk(chunk.0, chunk.1);
        for ((plot, _), drawn) in &mut self.sub_levels {
            if Some(*plot) == in_plot {
                drawn.chunk_changed(chunk);
            }
        }
    }

    /// A block changed.
    pub fn block_changed(&mut self, position: [i32; 3]) {
        let in_plot = PlotCoord::from_chunk(position[0] >> 4, position[2] >> 4);
        for ((plot, _), drawn) in &mut self.sub_levels {
            if Some(*plot) == in_plot {
                drawn.block_changed(position);
            }
        }
    }

    /// Reads the blocks that changed since the last tick.
    pub fn update(&mut self, levels: &SubLevels, dimension: &str, host: &dyn ClientHost) {
        let Self { sub_levels, looks } = self;
        let is_here = |plot, id| levels.get(plot).is_some_and(|it| it.id == id);
        sub_levels.retain(|(plot, id), _| is_here(*plot, *id));
        let Some(level) = host.level(dimension) else {
            return;
        };
        let mut budget = SECTIONS_PER_TICK;
        for (plot, sub_level) in levels.iter() {
            let drawn = sub_levels.entry((plot, sub_level.id)).or_default();
            let (bounds, chunks) = (sub_level.bounds, sub_level.chunks());
            drawn.update(bounds, chunks, &mut budget, |position| {
                let state = level.block_state(host, position)?;
                let look = looks.entry(state).or_insert_with(|| look(state, host));
                look.model?;
                let opaque = look.opaque;
                Some(Block { state, opaque })
            });
        }
    }

    /// Draws every sub-level where it is a fraction of the way from the last tick to this one.
    pub fn draw(&self, levels: &SubLevels, partial_tick: f64, draw: &mut dyn WorldDrawContext) {
        // One call for each model takes far fewer draw calls than one for each block.
        let mut copies: HashMap<BlockState, Vec<ModelInstance>> = HashMap::new();
        for ((plot, _), drawn) in &self.sub_levels {
            let Some(sub_level) = levels.get(*plot) else {
                continue;
            };
            let pose = sub_level.render_pose(partial_tick);
            let transform = pose.block_transform();
            let light = LightCoords::FULL_BRIGHT;
            for (position, state) in drawn.iter() {
                let origin = pose.point_to_world(position.map(f64::from));
                let copy = ModelInstance::new(origin, transform, NO_TINT, light, Overlay::NONE);
                copies.entry(state).or_default().push(copy);
            }
        }
        for (state, copies) in &copies {
            if let Some(model) = self.looks.get(state).and_then(|look| look.model) {
                // It fails only for a model from before a resource reload, for a frame at most.
                let _ = draw.draw_model_instances(model, copies);
            }
        }
    }
}

fn look(state: BlockState, host: &dyn ClientHost) -> Look {
    let model = host.render_assets().block_state_model(state).ok();
    let opaque = host.block_states().is_solid_render(state);
    Look {
        model,
        opaque: opaque.unwrap_or(false),
    }
}
