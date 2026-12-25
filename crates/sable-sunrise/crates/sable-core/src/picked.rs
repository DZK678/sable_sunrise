//! Which points of blocks the crosshair was on.
//!
//! A packet about a block leaves a little later than the crosshair found it, and on another thread.

use crate::plot::PlotCoord;
use crate::vec3::{Vec3, sub};
use std::collections::VecDeque;

/// More blocks than the crosshair passes before a packet leaves.
const KEPT: usize = 16;

/// The blocks of sub-levels that the crosshair was on last, each with the last point on it.
#[derive(Clone, Debug, Default)]
pub struct Picked {
    points: VecDeque<([i32; 3], [f32; 3])>,
}

impl Picked {
    /// Starts with no blocks.
    pub const fn new() -> Self {
        Self {
            points: VecDeque::new(),
        }
    }

    /// The crosshair is on this block, at a point in plot space.
    pub fn add(&mut self, block: [i32; 3], point: Vec3) {
        self.points.retain(|(known, _)| *known != block);
        if self.points.len() == KEPT {
            self.points.pop_front();
        }
        let point = sub(point, block.map(f64::from)).map(|axis| axis as f32);
        self.points.push_back((block, point));
    }

    /// The last point on a block, from its lowest corner. It is the middle for a block of a plot
    /// that the crosshair was not on, and `None` for a block of the world.
    pub fn point_on(&self, block: [i32; 3]) -> Option<[f32; 3]> {
        PlotCoord::from_chunk(block[0] >> 4, block[2] >> 4)?;
        let known = self.points.iter().find(|(known, _)| *known == block);
        Some(known.map_or([0.5; 3], |(_, point)| *point))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: [i32; 3] = [20_480_002, 100, 20_480_003];

    fn beside(x: i32) -> [i32; 3] {
        [BLOCK[0] + x, BLOCK[1], BLOCK[2]]
    }

    #[test]
    fn it_knows_the_last_point_on_each_block() {
        let mut picked = Picked::new();
        picked.add(BLOCK, [20_480_002.25, 101.0, 20_480_003.75]);
        picked.add(beside(1), [20_480_003.0, 100.5, 20_480_003.5]);
        assert_eq!(picked.point_on(BLOCK), Some([0.25, 1.0, 0.75]));
        assert_eq!(picked.point_on(beside(1)), Some([0.0, 0.5, 0.5]));
        picked.add(BLOCK, [20_480_002.5, 101.0, 20_480_003.75]);
        assert_eq!(picked.point_on(BLOCK), Some([0.5, 1.0, 0.75]));
    }

    #[test]
    fn it_forgets_old_blocks() {
        let mut picked = Picked::new();
        for x in 0..=16 {
            let block = beside(x);
            picked.add(block, block.map(f64::from));
        }
        assert_eq!(picked.point_on(beside(0)), Some([0.5; 3]));
        assert_eq!(picked.point_on(beside(1)), Some([0.0; 3]));
    }

    #[test]
    fn blocks_of_the_world_are_left_alone() {
        assert_eq!(Picked::new().point_on([2, 100, 3]), None);
    }
}
