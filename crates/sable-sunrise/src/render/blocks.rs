//! Draws the blocks of sub-levels as copies of their models (DECISIONS.md, D-19).

use mod_api::{BlockState, ClientHost, HostBlockStates, LevelRef, LightCoords, LightLayer};
use mod_api::{ModelInstance, ModelRef, Overlay, WorldDrawContext};
use sable_core::blocks::{Block, DrawnBlocks, PlotView};
use sable_core::chunks::Chunk;
use sable_core::light::{Light, sky_over};
use sable_core::plot::PlotCoord;
use sable_core::sublevel::{SubLevels, Uuid};
use std::collections::HashMap;

/// Most sections to read in one tick, so that a large ship does not stop the game when it appears.
const SECTIONS_PER_TICK: usize = 32;
/// White, which changes no colour.
const NO_TINT: u32 = 0xFFFF_FFFF;

/// The blocks of every sub-level, ready to draw.
#[derive(Default)]
pub struct BlockRenderer {
    // By identity too, because a plot is used again.
    sub_levels: HashMap<(PlotCoord, Uuid), Rendered>,
    looks: HashMap<BlockState, Look>,
    ticks: usize,
}

#[derive(Default)]
struct Rendered {
    blocks: DrawnBlocks<Tinted>,
    /// The sky light where it is in the world.
    sky: u8,
}

/// A block state and the colour of its tinted faces, `0xAARRGGBB`.
#[derive(Clone, Copy)]
struct Tinted {
    state: BlockState,
    tint: u32,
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
        for ((plot, _), rendered) in &mut self.sub_levels {
            if Some(*plot) == in_plot {
                rendered.blocks.chunk_changed(chunk);
            }
        }
    }

    /// A block changed.
    pub fn block_changed(&mut self, position: [i32; 3]) {
        let in_plot = PlotCoord::from_chunk(position[0] >> 4, position[2] >> 4);
        for ((plot, _), rendered) in &mut self.sub_levels {
            if Some(*plot) == in_plot {
                rendered.blocks.block_changed(position);
            }
        }
    }

    /// Reads the blocks and the light that changed since the last tick.
    pub fn update(&mut self, levels: &SubLevels, dimension: &str, host: &dyn ClientHost) {
        let is_here = |plot, id| levels.get(plot).is_some_and(|it| it.id == id);
        self.sub_levels.retain(|(plot, id), _| is_here(*plot, *id));
        let Some(level) = host.level(dimension) else {
            return;
        };
        self.ticks = self.ticks.wrapping_add(1);
        let looks = &mut self.looks;
        let mut view = LevelView { host, level, looks };
        let mut budget = SECTIONS_PER_TICK;
        for (plot, sub_level) in levels.iter() {
            let key = (plot, sub_level.id);
            let rendered = self.sub_levels.entry(key).or_default();
            let (bounds, chunks) = (sub_level.bounds, sub_level.chunks());
            let blocks = &mut rendered.blocks;
            blocks.update(bounds, chunks, &mut budget, &mut view);
            blocks.relight(self.ticks, &mut view);
            if let Some(bounds) = bounds {
                let sky = |position| view.brightness(LightLayer::Sky, position, 15);
                rendered.sky = sky_over(sub_level.pose(), bounds, sky);
            }
        }
    }

    /// Draws every sub-level where it is a fraction of the way from the last tick to this one.
    pub fn draw(&self, levels: &SubLevels, partial_tick: f64, draw: &mut dyn WorldDrawContext) {
        // One call for each model takes far fewer draw calls than one for each block.
        let mut copies: HashMap<BlockState, Vec<ModelInstance>> = HashMap::new();
        for ((plot, _), rendered) in &self.sub_levels {
            let Some(sub_level) = levels.get(*plot) else {
                continue;
            };
            let pose = sub_level.render_pose(partial_tick);
            let transform = pose.block_transform();
            for block in rendered.blocks.iter() {
                let origin = pose.point_to_world(block.position.map(f64::from));
                let light = block.light.under_sky(rendered.sky);
                let light = LightCoords::new(light.block, light.sky);
                let light = light.unwrap_or(LightCoords::FULL_BRIGHT);
                let Tinted { state, tint } = block.state;
                let copy = ModelInstance::new(origin, transform, tint, light, Overlay::NONE);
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

/// Reads the game's level.
struct LevelView<'a> {
    host: &'a dyn ClientHost,
    level: LevelRef,
    looks: &'a mut HashMap<BlockState, Look>,
}

impl LevelView<'_> {
    /// One kind of light at a position, or `unloaded` where there is no chunk.
    fn brightness(&self, layer: LightLayer, position: [i32; 3], unloaded: u8) -> u8 {
        let light = self.level.brightness(self.host, layer, position);
        let light = light.and_then(|light| u8::try_from(light).ok());
        light.unwrap_or(unloaded).min(15)
    }
}

impl PlotView for LevelView<'_> {
    type State = Tinted;

    fn block(&mut self, position: [i32; 3]) -> Option<Block<Tinted>> {
        let host = self.host;
        let state = self.level.block_state(host, position)?;
        let look = self.looks.entry(state);
        let look = *look.or_insert_with(|| look_of(state, host));
        look.model?;
        // A model copy has one tint, so all tinted faces get the first.
        let tint = host.block_tint_color(state, 0, position);
        let tint = tint.map_or(NO_TINT, |rgb| 0xFF00_0000 | rgb);
        let state = Tinted { state, tint };
        let opaque = look.opaque;
        Some(Block { state, opaque })
    }

    fn light(&mut self, position: [i32; 3]) -> Light {
        Light {
            block: self.brightness(LightLayer::Block, position, 0),
            sky: self.brightness(LightLayer::Sky, position, 15),
        }
    }
}

fn look_of(state: BlockState, host: &dyn ClientHost) -> Look {
    let model = host.render_assets().block_state_model(state).ok();
    let opaque = host.block_states().is_solid_render(state);
    Look {
        model,
        opaque: opaque.unwrap_or(false),
    }
}
