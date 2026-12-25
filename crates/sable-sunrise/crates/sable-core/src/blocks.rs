//! Which blocks of a sub-level to draw.
//!
//! The blocks are read again only where something changed, a section of 16 × 16 × 16 at a time.

use crate::chunks::Chunk;
use crate::fluids::{self, Fluid, FluidFace};
use crate::light::Light;
use crate::plot::Bounds;
use std::collections::HashMap;

/// The lowest and highest block y that Minecraft allows, so that wrong bounds cost no time.
const WORLD_Y: [i32; 2] = [-2032, 2031];

/// Each section gets new light once in this many ticks, because nothing says when light changes.
const RELIGHT_TICKS: usize = 20;

const NEIGHBOURS: [[i32; 3]; 6] = [
    [-1, 0, 0],
    [1, 0, 0],
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
];

/// A block that can be seen. `S` is the game's own block state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block<S> {
    /// What it is.
    pub state: S,
    /// Whether it is a full cube that hides everything behind it.
    pub opaque: bool,
}

/// Reads the plots.
pub trait PlotView {
    /// The game's own block state.
    type State: Copy;

    /// The block at a position, or `None` where there is nothing to draw.
    fn block(&mut self, position: [i32; 3]) -> Option<Block<Self::State>>;

    /// The light at a position.
    fn light(&mut self, position: [i32; 3]) -> Light;

    /// The fluid at a position, which can be in a block, such as a fence under water.
    fn fluid(&mut self, _position: [i32; 3]) -> Option<Fluid> {
        None
    }
}

/// A block to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawn<S> {
    /// Its position in plot space.
    pub position: [i32; 3],
    /// What it is.
    pub state: S,
    /// The light on its brightest side.
    pub light: Light,
}

/// The blocks to draw of one sub-level.
#[derive(Clone, Debug)]
pub struct DrawnBlocks<S> {
    sections: HashMap<[i32; 3], Section<S>>,
}

#[derive(Clone, Debug)]
struct Section<S> {
    /// The part of it that was read.
    area: Bounds,
    drawn: Vec<Drawn<S>>,
    fluids: Vec<FluidFace>,
}

impl<S> Default for DrawnBlocks<S> {
    fn default() -> Self {
        let sections = HashMap::new();
        Self { sections }
    }
}

impl<S: Copy> DrawnBlocks<S> {
    /// Every block to draw.
    pub fn iter(&self) -> impl Iterator<Item = &Drawn<S>> {
        self.sections.values().flat_map(|section| &section.drawn)
    }

    /// Every face of a fluid to draw.
    pub fn fluids(&self) -> impl Iterator<Item = &FluidFace> {
        self.sections.values().flat_map(|section| &section.fluids)
    }

    /// A chunk arrived. It and the sides of the chunks around it must be read again.
    pub fn chunk_changed(&mut self, (x, z): Chunk) {
        self.sections
            .retain(|[sx, _, sz], _| (sx - x).abs() > 1 || (sz - z).abs() > 1);
    }

    /// A block changed. It and those that touch it must be read again.
    pub fn block_changed(&mut self, position: [i32; 3]) {
        self.sections.remove(&section_of(position));
        for step in NEIGHBOURS {
            let beside = neighbour(position, step);
            self.sections.remove(&section_of(beside));
            // A fluid stands higher under more of it, which the one beside it can see.
            let below = neighbour(beside, [0, -1, 0]);
            self.sections.remove(&section_of(below));
        }
    }

    /// Reads what has changed, but at most `budget` sections, and lowers `budget` by those read.
    pub fn update(
        &mut self,
        bounds: Option<Bounds>,
        chunks: impl Iterator<Item = Chunk>,
        budget: &mut usize,
        view: &mut impl PlotView<State = S>,
    ) {
        let areas = areas(bounds, chunks);
        self.sections.retain(|at, _| areas.contains_key(at));
        for (at, area) in areas {
            if self.sections.get(&at).is_some_and(|it| it.area == area) {
                continue;
            }
            if *budget == 0 {
                return;
            }
            *budget -= 1;
            let section = Section {
                area,
                drawn: visible_blocks(area, view),
                fluids: area
                    .blocks()
                    .flat_map(|at| fluids::faces(at, view))
                    .collect(),
            };
            self.sections.insert(at, section);
        }
    }

    /// Reads the light again of a part of the sections, a different part each tick.
    pub fn relight(&mut self, tick: usize, view: &mut impl PlotView<State = S>) {
        let first = tick % RELIGHT_TICKS;
        let due = self.sections.values_mut().skip(first);
        for section in due.step_by(RELIGHT_TICKS) {
            for block in &mut section.drawn {
                block.light = light_around(block.position, view);
            }
            for face in &mut section.fluids {
                face.light = light_around(face.position, view);
            }
        }
    }
}

fn section_of(position: [i32; 3]) -> [i32; 3] {
    position.map(|axis| axis >> 4)
}

pub(crate) fn neighbour(position: [i32; 3], step: [i32; 3]) -> [i32; 3] {
    [0, 1, 2].map(|axis| position[axis] + step[axis])
}

/// The part of `bounds` in each section of these chunks.
fn areas(bounds: Option<Bounds>, chunks: impl Iterator<Item = Chunk>) -> HashMap<[i32; 3], Bounds> {
    let mut areas = HashMap::new();
    let Some(bounds) = bounds else {
        return areas;
    };
    let [low, high] = WORLD_Y;
    let sections = (bounds.min()[1].max(low) >> 4)..=(bounds.max()[1].min(high) >> 4);
    for (x, z) in chunks {
        for y in sections.clone() {
            let corner = [x, y, z].map(|axis| axis * 16);
            let section = Bounds::new(corner, corner.map(|axis| axis + 15));
            if let Some(area) = section.and_then(|section| section.overlap(bounds)) {
                areas.insert([x, y, z], area);
            }
        }
    }
    areas
}

/// The blocks of an area, without those that opaque blocks enclose.
fn visible_blocks<V: PlotView>(area: Bounds, view: &mut V) -> Vec<Drawn<V::State>> {
    let blocks: HashMap<_, _> = area
        .blocks()
        .filter_map(|at| view.block(at).map(|block| (at, block)))
        .collect();
    let mut visible = Vec::new();
    for position in area.blocks() {
        let Some(block) = blocks.get(&position) else {
            continue;
        };
        let enclosed = NEIGHBOURS.iter().all(|step| {
            let beside = neighbour(position, *step);
            let known = blocks.get(&beside).copied();
            let block = known.or_else(|| view.block(beside));
            block.is_some_and(|block| block.opaque)
        });
        if !enclosed {
            visible.push(Drawn {
                position,
                state: block.state,
                light: light_around(position, view),
            });
        }
    }
    visible
}

/// The brightest light in or beside a block. Inside a full block there is none.
pub(crate) fn light_around(position: [i32; 3], view: &mut impl PlotView) -> Light {
    let beside = NEIGHBOURS.map(|step| view.light(neighbour(position, step)));
    let inside = view.light(position);
    beside.into_iter().fold(inside, Light::brightest)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lowest block of the first plot, which is the corner of a chunk.
    const CORNER: [i32; 3] = [20_480_000, 64, 20_480_000];
    const CHUNK: Chunk = (1_280_000, 1_280_000);

    fn at(offset: [i32; 3]) -> [i32; 3] {
        neighbour(CORNER, offset)
    }

    fn cube(side: i32) -> Option<Bounds> {
        Bounds::new(CORNER, at([side - 1; 3]))
    }

    /// A plot where every block in the bounds is the same, but for one block of glass.
    #[derive(Default)]
    struct Plot {
        bounds: Option<Bounds>,
        glass: Option<[i32; 3]>,
        lamp: Option<[i32; 3]>,
    }

    impl PlotView for Plot {
        type State = char;

        fn block(&mut self, position: [i32; 3]) -> Option<Block<char>> {
            let here = Bounds::new(position, position)?;
            self.bounds?.overlap(here)?;
            let opaque = self.glass != Some(position);
            let state = if opaque { 's' } else { 'g' };
            Some(Block { state, opaque })
        }

        fn light(&mut self, position: [i32; 3]) -> Light {
            let block = if self.lamp == Some(position) { 14 } else { 0 };
            Light { block, sky: 0 }
        }
    }

    fn solid(bounds: Option<Bounds>) -> Plot {
        Plot {
            bounds,
            ..Plot::default()
        }
    }

    /// Reads what changed in one chunk and returns how many sections it took.
    fn update(drawn: &mut DrawnBlocks<char>, mut plot: Plot) -> usize {
        let mut budget = 100;
        drawn.update(plot.bounds, [CHUNK].into_iter(), &mut budget, &mut plot);
        100 - budget
    }

    #[test]
    fn only_the_shell_of_a_solid_cube_is_drawn() {
        let mut drawn = DrawnBlocks::default();
        assert_eq!(update(&mut drawn, solid(cube(4))), 1);
        assert_eq!(drawn.iter().count(), 64 - 8);
        assert!(drawn.iter().all(|block| block.position != at([1, 1, 1])));
    }

    #[test]
    fn a_block_behind_glass_is_drawn() {
        let mut drawn = DrawnBlocks::default();
        let mut plot = solid(cube(3));
        plot.glass = Some(at([0, 1, 1]));
        update(&mut drawn, plot);
        assert_eq!(drawn.iter().count(), 27);
        assert_eq!(drawn.iter().filter(|block| block.state == 'g').count(), 1);
    }

    #[test]
    fn sections_are_read_once_until_something_changes() {
        let mut drawn = DrawnBlocks::default();
        // y is 64 to 95, so two sections.
        let tall = Bounds::new(CORNER, at([15, 31, 15]));
        assert_eq!(update(&mut drawn, solid(tall)), 2);
        assert_eq!(update(&mut drawn, solid(tall)), 0);
        drawn.block_changed(at([5, 5, 5]));
        assert_eq!(update(&mut drawn, solid(tall)), 1);
        // This one touches both.
        drawn.block_changed(at([5, 15, 5]));
        assert_eq!(update(&mut drawn, solid(tall)), 2);
        drawn.chunk_changed((CHUNK.0 + 1, CHUNK.1));
        assert_eq!(update(&mut drawn, solid(tall)), 2);
        drawn.chunk_changed((CHUNK.0 + 2, CHUNK.1));
        assert_eq!(update(&mut drawn, solid(tall)), 0);
    }

    #[test]
    fn it_follows_the_bounds() {
        let mut drawn = DrawnBlocks::default();
        update(&mut drawn, solid(cube(2)));
        assert_eq!(drawn.iter().count(), 8);
        assert_eq!(update(&mut drawn, solid(cube(3))), 1);
        assert_eq!(drawn.iter().count(), 26);
        update(&mut drawn, solid(None));
        assert_eq!(drawn.iter().count(), 0);
    }

    #[test]
    fn a_large_sub_level_is_read_over_several_ticks() {
        let mut drawn = DrawnBlocks::default();
        let mut plot = solid(Bounds::new(CORNER, at([0, 47, 0])));
        for expected in [16, 32, 48, 48] {
            drawn.update(plot.bounds, [CHUNK].into_iter(), &mut 1, &mut plot);
            assert_eq!(drawn.iter().count(), expected);
        }
    }

    #[test]
    fn a_block_has_the_light_of_its_brightest_side() {
        let mut drawn = DrawnBlocks::default();
        let mut plot = solid(cube(1));
        plot.lamp = Some(at([0, 1, 0]));
        update(&mut drawn, plot);
        let lit = Light { block: 14, sky: 0 };
        assert!(drawn.iter().all(|block| block.light == lit));
        // The lamp goes out. Within a second the block is dark.
        for tick in 0..RELIGHT_TICKS {
            drawn.relight(tick, &mut solid(cube(1)));
        }
        let dark = Light::default();
        assert!(drawn.iter().all(|block| block.light == dark));
    }

    #[test]
    fn bounds_outside_the_world_cost_nothing() {
        let absurd = Bounds::new([i32::MIN; 3], [i32::MAX; 3]);
        assert_eq!(areas(absurd, [CHUNK].into_iter()).len(), 254);
    }
}
