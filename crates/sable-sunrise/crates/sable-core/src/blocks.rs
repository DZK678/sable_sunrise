//! Which blocks of a sub-level to draw.
//!
//! The blocks are read again only where something changed, a section of 16 × 16 × 16 at a time.

use crate::chunks::Chunk;
use crate::plot::Bounds;
use std::collections::HashMap;

/// The lowest and highest block y that Minecraft allows, so that wrong bounds cost no time.
const WORLD_Y: [i32; 2] = [-2032, 2031];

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

/// The blocks to draw of one sub-level.
#[derive(Clone, Debug)]
pub struct DrawnBlocks<S> {
    sections: HashMap<[i32; 3], Section<S>>,
}

#[derive(Clone, Debug)]
struct Section<S> {
    /// The part of it that was read.
    area: Bounds,
    drawn: Vec<([i32; 3], S)>,
}

impl<S> Default for DrawnBlocks<S> {
    fn default() -> Self {
        let sections = HashMap::new();
        Self { sections }
    }
}

impl<S: Copy> DrawnBlocks<S> {
    /// Every block to draw, with its position in plot space.
    pub fn iter(&self) -> impl Iterator<Item = ([i32; 3], S)> {
        let sections = self.sections.values();
        sections.flat_map(|section| section.drawn.iter().copied())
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
            self.sections.remove(&section_of(neighbour(position, step)));
        }
    }

    /// Reads what has changed, but at most `budget` sections, and lowers `budget` by those read.
    /// `read` gives the block at a position, or `None` where there is nothing to draw.
    pub fn update(
        &mut self,
        bounds: Option<Bounds>,
        chunks: impl Iterator<Item = Chunk>,
        budget: &mut usize,
        mut read: impl FnMut([i32; 3]) -> Option<Block<S>>,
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
            let drawn = visible_blocks(area, &mut read);
            self.sections.insert(at, Section { area, drawn });
        }
    }
}

fn section_of(position: [i32; 3]) -> [i32; 3] {
    position.map(|axis| axis >> 4)
}

fn neighbour(position: [i32; 3], step: [i32; 3]) -> [i32; 3] {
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
fn visible_blocks<S: Copy>(
    area: Bounds,
    read: &mut impl FnMut([i32; 3]) -> Option<Block<S>>,
) -> Vec<([i32; 3], S)> {
    let blocks: HashMap<_, _> = area
        .blocks()
        .filter_map(|at| read(at).map(|block| (at, block)))
        .collect();
    let mut visible = Vec::new();
    for at in area.blocks() {
        let Some(block) = blocks.get(&at) else {
            continue;
        };
        let enclosed = NEIGHBOURS.iter().all(|step| {
            let beside = neighbour(at, *step);
            let known = blocks.get(&beside).copied();
            known.or_else(|| read(beside)).is_some_and(|it| it.opaque)
        });
        if !enclosed {
            visible.push((at, block.state));
        }
    }
    visible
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

    fn stone(_: [i32; 3]) -> Option<Block<char>> {
        let opaque = true;
        Some(Block { state: 's', opaque })
    }

    /// Reads `bounds` in one chunk and returns how many sections it took.
    fn update(
        drawn: &mut DrawnBlocks<char>,
        bounds: Option<Bounds>,
        read: impl Fn([i32; 3]) -> Option<Block<char>>,
    ) -> usize {
        let mut budget = 100;
        let inside = |at| bounds?.overlap(Bounds::new(at, at)?).and(read(at));
        drawn.update(bounds, [CHUNK].into_iter(), &mut budget, inside);
        100 - budget
    }

    #[test]
    fn only_the_shell_of_a_solid_cube_is_drawn() {
        let mut drawn = DrawnBlocks::default();
        assert_eq!(update(&mut drawn, cube(4), stone), 1);
        assert_eq!(drawn.iter().count(), 64 - 8);
        assert!(drawn.iter().all(|(place, _)| place != at([1, 1, 1])));
    }

    #[test]
    fn a_block_behind_glass_is_drawn() {
        let mut drawn = DrawnBlocks::default();
        let glass_side = |place| {
            let opaque = place != at([0, 1, 1]);
            Some(Block { state: 'x', opaque })
        };
        update(&mut drawn, cube(3), glass_side);
        assert_eq!(drawn.iter().count(), 27);
    }

    #[test]
    fn sections_are_read_once_until_something_changes() {
        let mut drawn = DrawnBlocks::default();
        // y is 64 to 95, so two sections.
        let tall = Bounds::new(CORNER, at([15, 31, 15]));
        assert_eq!(update(&mut drawn, tall, stone), 2);
        assert_eq!(update(&mut drawn, tall, stone), 0);
        drawn.block_changed(at([5, 5, 5]));
        assert_eq!(update(&mut drawn, tall, stone), 1);
        // This one touches both.
        drawn.block_changed(at([5, 15, 5]));
        assert_eq!(update(&mut drawn, tall, stone), 2);
        drawn.chunk_changed((CHUNK.0 + 1, CHUNK.1));
        assert_eq!(update(&mut drawn, tall, stone), 2);
        drawn.chunk_changed((CHUNK.0 + 2, CHUNK.1));
        assert_eq!(update(&mut drawn, tall, stone), 0);
    }

    #[test]
    fn it_follows_the_bounds() {
        let mut drawn = DrawnBlocks::default();
        update(&mut drawn, cube(2), stone);
        assert_eq!(drawn.iter().count(), 8);
        assert_eq!(update(&mut drawn, cube(3), stone), 1);
        assert_eq!(drawn.iter().count(), 26);
        update(&mut drawn, None, stone);
        assert_eq!(drawn.iter().count(), 0);
    }

    #[test]
    fn a_large_sub_level_is_read_over_several_ticks() {
        let mut drawn = DrawnBlocks::default();
        let tall = Bounds::new(CORNER, at([0, 47, 0]));
        let pole = |at: [i32; 3]| (at[0] == CORNER[0]).then_some(at).and_then(stone);
        for expected in [16, 32, 48, 48] {
            drawn.update(tall, [CHUNK].into_iter(), &mut 1, pole);
            assert_eq!(drawn.iter().count(), expected);
        }
    }

    #[test]
    fn bounds_outside_the_world_cost_nothing() {
        let absurd = Bounds::new([i32::MIN; 3], [i32::MAX; 3]);
        assert_eq!(areas(absurd, [CHUNK].into_iter()).len(), 254);
    }
}
