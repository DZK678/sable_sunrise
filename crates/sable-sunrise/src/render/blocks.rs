//! Draws the blocks of sub-levels as copies of their models (DECISIONS.md, D-19).

use crate::ambience::emitter;
use crate::render::signs::Sign;
use mod_api::{
    BlockState, ClientHost, ColorResolver, HostBlockStates, Identifier, LevelRef, LightCoords,
    LightLayer, ModelInstance, ModelRef, Overlay, StandaloneModelsEvent, WorldDrawContext,
};
use sable_core::ambience::{self, Emitter, Puff, Random};
use sable_core::blocks::{Block, DrawnBlocks, PlotView};
use sable_core::chunks::Chunk;
use sable_core::fluids::{Fluid, Liquid, Plane};
use sable_core::light::{Light, sky_over};
use sable_core::plot::PlotCoord;
use sable_core::sublevel::{SubLevels, Uuid};
use sable_core::vec3::Vec3;
use std::collections::HashMap;

/// Most sections to read in one tick, so that a large ship does not stop the game when it appears.
const SECTIONS_PER_TICK: usize = 32;
/// Signs are read again once in this many ticks, because nothing says when their text changes.
const READ_SIGNS_TICKS: usize = 10;
/// White, which changes no colour.
const NO_TINT: u32 = 0xFFFF_FFFF;
/// Our models of one face of a fluid, 1 × 1 at the lowest corner of a block.
const FLUID_MODELS: [(Liquid, Plane, &str); 6] = [
    (Liquid::Water, Plane::X, "sable_sunrise:block/water_x"),
    (Liquid::Water, Plane::Y, "sable_sunrise:block/water_y"),
    (Liquid::Water, Plane::Z, "sable_sunrise:block/water_z"),
    (Liquid::Lava, Plane::X, "sable_sunrise:block/lava_x"),
    (Liquid::Lava, Plane::Y, "sable_sunrise:block/lava_y"),
    (Liquid::Lava, Plane::Z, "sable_sunrise:block/lava_z"),
];

/// Tells the game about our models.
pub fn register(event: &mut StandaloneModelsEvent<'_>) {
    for (_, _, id) in FLUID_MODELS {
        event.register_model(id);
    }
}

/// The blocks of every sub-level, ready to draw.
#[derive(Default)]
pub struct BlockRenderer {
    // By identity too, because a plot is used again.
    sub_levels: HashMap<(PlotCoord, Uuid), Rendered>,
    looks: HashMap<BlockState, Look>,
    fluid_models: HashMap<(Liquid, Plane), ModelRef>,
    ticks: usize,
    random: Random,
}

#[derive(Default)]
struct Rendered {
    blocks: DrawnBlocks<Tinted>,
    signs: Vec<Sign>,
    /// The sky light where it is in the world.
    sky: u8,
    /// The colour of its water.
    water: u32,
}

/// A block state and what goes with it where it is.
#[derive(Clone, Copy)]
struct Tinted {
    state: BlockState,
    /// The colour of its tinted faces, `0xAARRGGBB`.
    tint: u32,
    emitter: Option<Emitter>,
    has_block_entity: bool,
}

/// What a block state looks like.
#[derive(Clone, Copy)]
struct Look {
    /// `None` when there is nothing to draw, as for air.
    model: Option<ModelRef>,
    opaque: bool,
    fluid: Option<Fluid>,
    /// What it gives off.
    emitter: Option<Emitter>,
    /// Whether it can be a sign.
    has_block_entity: bool,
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
        if self.fluid_models.is_empty() {
            self.fluid_models = fluid_models(host);
        }
        let mut view = LevelView {
            host,
            level,
            looks: &mut self.looks,
            last: None,
        };
        let mut budget = SECTIONS_PER_TICK;
        for (plot, sub_level) in levels.iter() {
            let key = (plot, sub_level.id);
            let rendered = self.sub_levels.entry(key).or_default();
            let (bounds, chunks) = (sub_level.bounds, sub_level.chunks());
            let blocks = &mut rendered.blocks;
            blocks.update(bounds, chunks, &mut budget, &mut view);
            blocks.relight(self.ticks, &mut view);
            if self.ticks.is_multiple_of(READ_SIGNS_TICKS) {
                let signs = blocks.iter().filter(|it| it.state.has_block_entity);
                let signs = signs.filter_map(|it| {
                    let state = it.state.state;
                    Sign::read(host, level, it.position, state, it.light)
                });
                rendered.signs = signs.collect();
            }
            if let Some(bounds) = bounds {
                let sky = |position| view.brightness(LightLayer::Sky, position, 15);
                rendered.sky = sky_over(sub_level.pose(), bounds, sky);
                let water = host.biome_tint(bounds.min(), ColorResolver::Water);
                rendered.water = water.unwrap_or(NO_TINT);
            }
        }
    }

    /// What the blocks near the camera give off in this tick.
    pub fn puffs(&mut self, levels: &SubLevels, camera: Vec3) -> Vec<Puff> {
        let mut puffs = Vec::new();
        for ((plot, _), rendered) in &self.sub_levels {
            let Some(sub_level) = levels.get(*plot) else {
                continue;
            };
            let burning = rendered.blocks.iter();
            let burning = burning.filter_map(|it| Some((it.position, it.state.emitter?)));
            let pose = sub_level.pose();
            puffs.extend(ambience::puffs(burning, pose, camera, &mut self.random));
        }
        puffs
    }

    /// Draws every sub-level where it is a fraction of the way from the last tick to this one.
    pub fn draw(
        &self,
        levels: &SubLevels,
        partial_tick: f64,
        camera: Vec3,
        draw: &mut dyn WorldDrawContext,
    ) {
        // One call for each model takes far fewer draw calls than one for each block.
        let mut copies: HashMap<BlockState, Vec<ModelInstance>> = HashMap::new();
        let mut fluids: HashMap<(Liquid, Plane), Vec<ModelInstance>> = HashMap::new();
        for ((plot, _), rendered) in &self.sub_levels {
            let Some(sub_level) = levels.get(*plot) else {
                continue;
            };
            let pose = sub_level.render_pose(partial_tick);
            let transform = pose.block_transform();
            let lit = |light: Light| {
                let light = light.under_sky(rendered.sky);
                let light = LightCoords::new(light.block, light.sky);
                light.unwrap_or(LightCoords::FULL_BRIGHT)
            };
            for block in rendered.blocks.iter() {
                let origin = pose.point_to_world(block.position.map(f64::from));
                let light = lit(block.light);
                let Tinted { state, tint, .. } = block.state;
                let copy = ModelInstance::new(origin, transform, tint, light, Overlay::NONE);
                copies.entry(state).or_default().push(copy);
            }
            for sign in &rendered.signs {
                sign.draw(&pose, rendered.sky, camera, draw);
            }
            for face in rendered.blocks.fluids() {
                let origin = pose.point_to_world(face.corner());
                let transform = face.stretch(transform);
                let (tint, light) = (rendered.water, lit(face.light));
                let copy = ModelInstance::new(origin, transform, tint, light, Overlay::NONE);
                let model = (face.liquid, face.plane);
                fluids.entry(model).or_default().push(copy);
            }
        }
        for (state, copies) in &copies {
            if let Some(model) = self.looks.get(state).and_then(|look| look.model) {
                // It fails only for a model from before a resource reload, for a frame at most.
                let _ = draw.draw_model_instances(model, copies);
            }
        }
        for (key, copies) in &fluids {
            if let Some(model) = self.fluid_models.get(key) {
                let _ = draw.draw_model_instances(*model, copies);
            }
        }
    }
}

fn fluid_models(host: &dyn ClientHost) -> HashMap<(Liquid, Plane), ModelRef> {
    let models = FLUID_MODELS.iter().filter_map(|(liquid, plane, id)| {
        let id = Identifier::parse(id).ok()?;
        let model = host.render_assets().model(&id).ok()?;
        Some(((*liquid, *plane), model))
    });
    models.collect()
}

/// Reads the game's level.
struct LevelView<'a> {
    host: &'a dyn ClientHost,
    level: LevelRef,
    looks: &'a mut HashMap<BlockState, Look>,
    /// The last state that was read, because its block and its fluid are asked for in turn.
    last: Option<([i32; 3], BlockState)>,
}

impl LevelView<'_> {
    /// The block state at a position and what it looks like.
    fn look(&mut self, position: [i32; 3]) -> Option<(BlockState, Look)> {
        let host = self.host;
        let state = match self.last {
            Some((at, state)) if at == position => state,
            _ => self.level.block_state(host, position)?,
        };
        self.last = Some((position, state));
        let look = self.looks.entry(state);
        Some((state, *look.or_insert_with(|| look_of(state, host))))
    }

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
        let (state, look) = self.look(position)?;
        look.model?;
        // A model copy has one tint, so all tinted faces get the first.
        let tint = self.host.block_tint_color(state, 0, position);
        let tint = tint.map_or(NO_TINT, |rgb| 0xFF00_0000 | rgb);
        let state = Tinted {
            state,
            tint,
            emitter: look.emitter,
            has_block_entity: look.has_block_entity,
        };
        let opaque = look.opaque;
        Some(Block { state, opaque })
    }

    fn light(&mut self, position: [i32; 3]) -> Light {
        Light {
            block: self.brightness(LightLayer::Block, position, 0),
            sky: self.brightness(LightLayer::Sky, position, 15),
        }
    }

    fn fluid(&mut self, position: [i32; 3]) -> Option<Fluid> {
        self.look(position)?.1.fluid
    }
}

fn look_of(state: BlockState, host: &dyn ClientHost) -> Look {
    let model = host.render_assets().block_state_model(state).ok();
    let states = host.block_states();
    Look {
        model,
        opaque: states.is_solid_render(state).unwrap_or(false),
        fluid: fluid_in(state, host),
        emitter: emitter(state, host),
        has_block_entity: states.has_block_entity(state).unwrap_or(false),
    }
}

/// The water or lava that a block state holds.
pub fn fluid_in(state: BlockState, host: &dyn ClientHost) -> Option<Fluid> {
    let states = host.block_states();
    let fluid = state.fluid_state(&states).filter(|it| !it.is_empty())?;
    let is = |id| {
        let other = host.fluid_key(id);
        other.is_some_and(|other| fluid.fluid.is_same(&states, other))
    };
    let liquid = if is("minecraft:water") {
        Liquid::Water
    } else if is("minecraft:lava") {
        Liquid::Lava
    } else {
        return None;
    };
    let height = f64::from(fluid.amount) / 9.0;
    Some(Fluid { liquid, height })
}

/// Whether a block or the fluid in it stops the rain.
pub fn stops_rain(state: BlockState, host: &dyn ClientHost) -> bool {
    let states = host.block_states();
    let fluid = state.fluid_state(&states);
    states.is_solid(state) == Some(true) || fluid.is_some_and(|fluid| !fluid.is_empty())
}
