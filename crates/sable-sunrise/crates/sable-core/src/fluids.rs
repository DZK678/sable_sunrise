//! Which faces of water and lava to draw.
//!
//! The surface in each block is flat, where the game slopes it from block to block.

use crate::blocks::{PlotView, light_around, neighbour};
use crate::light::Light;
use crate::vec3::Vec3;

/// How far a face is inside its block, so that it does not flicker against the block beside it.
const GAP: f64 = 0.001;

/// A fluid that can be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Liquid {
    /// Water.
    Water,
    /// Lava.
    Lava,
}

/// The fluid in a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fluid {
    /// Which one it is.
    pub liquid: Liquid,
    /// How high it stands when there is no more of it above.
    pub height: f64,
}

/// How a face lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Plane {
    /// Upright, across the x axis.
    X,
    /// Level.
    Y,
    /// Upright, across the z axis.
    Z,
}

/// A face to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FluidFace {
    /// The block it is in, in plot space.
    pub position: [i32; 3],
    /// Which fluid it is.
    pub liquid: Liquid,
    /// How it lies.
    pub plane: Plane,
    /// The light on the brightest side of its block.
    pub light: Light,
    // Where its lowest corner is in the block.
    offset: Vec3,
    // How tall an upright face is.
    height: f64,
}

impl FluidFace {
    /// Its lowest corner in plot space.
    pub fn corner(&self) -> Vec3 {
        [0, 1, 2].map(|axis| f64::from(self.position[axis]) + self.offset[axis])
    }

    /// Stretches the transform of a block, so that a face of 1 × 1 gets the height of this one.
    pub fn stretch(&self, mut transform: [f32; 12]) -> [f32; 12] {
        // The y column: the second number in each row of four.
        for at in [1, 5, 9] {
            transform[at] *= self.height as f32;
        }
        transform
    }
}

/// The fluid that a point in plot space is in. `read` gives the fluid of a block.
pub fn fluid_at(point: Vec3, mut read: impl FnMut([i32; 3]) -> Option<Fluid>) -> Option<Liquid> {
    let block = point.map(|axis| axis.floor() as i32);
    let Fluid { liquid, height } = read(block)?;
    let above = read(neighbour(block, [0, 1, 0]));
    let full = above.is_some_and(|it| it.liquid == liquid);
    let depth = point[1] - f64::from(block[1]);
    (full || depth < height).then_some(liquid)
}

/// The faces of the fluid at a position.
pub(crate) fn faces(position: [i32; 3], view: &mut impl PlotView) -> Vec<FluidFace> {
    let mut faces = Vec::new();
    let Some(Fluid { liquid, .. }) = view.fluid(position) else {
        return faces;
    };
    let surface = surface(position, liquid, view);
    let light = light_around(position, view);
    let mut add = |plane, offset, height| {
        faces.push(FluidFace {
            position,
            liquid,
            plane,
            light,
            offset,
            height,
        });
    };
    if surface < 1.0 {
        add(Plane::Y, [0.0, surface - GAP, 0.0], 1.0);
    }
    let below = neighbour(position, [0, -1, 0]);
    if surface_beside(below, liquid, view) == Some(0.0) {
        add(Plane::Y, [0.0, GAP, 0.0], 1.0);
    }
    for (step, inside) in [(-1, GAP), (1, 1.0 - GAP)] {
        for (plane, direction) in [(Plane::X, [step, 0, 0]), (Plane::Z, [0, 0, step])] {
            let beside = neighbour(position, direction);
            let Some(low) = surface_beside(beside, liquid, view) else {
                continue;
            };
            if low < surface {
                let offset = match plane {
                    Plane::X => [inside, low, 0.0],
                    _ => [0.0, low, inside],
                };
                add(plane, offset, surface - low);
            }
        }
    }
    faces
}

/// How high this fluid stands in a block, 0 where there is none.
fn surface(position: [i32; 3], liquid: Liquid, view: &mut impl PlotView) -> f64 {
    let mut height = |at| {
        let fluid = view.fluid(at).filter(|it| it.liquid == liquid);
        fluid.map_or(0.0, |it| it.height)
    };
    let here = height(position);
    if here > 0.0 && height(neighbour(position, [0, 1, 0])) > 0.0 {
        1.0
    } else {
        here
    }
}

/// The same for a block next to the fluid. `None` for one that hides the whole face.
fn surface_beside(at: [i32; 3], liquid: Liquid, view: &mut impl PlotView) -> Option<f64> {
    let opaque = view.block(at).is_some_and(|block| block.opaque);
    (!opaque).then(|| surface(at, liquid, view))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::Block;
    use std::collections::HashMap;

    const SOURCE: f64 = 8.0 / 9.0;

    /// Water of some height, or stone where there is `None`. There is air everywhere else.
    struct Pool(HashMap<[i32; 3], Option<f64>>);

    impl PlotView for Pool {
        type State = ();

        fn block(&mut self, position: [i32; 3]) -> Option<Block<()>> {
            let stone = self.0.get(&position)?.is_none();
            stone.then_some(Block {
                state: (),
                opaque: true,
            })
        }

        fn light(&mut self, _: [i32; 3]) -> Light {
            Light::default()
        }

        fn fluid(&mut self, position: [i32; 3]) -> Option<Fluid> {
            let height = (*self.0.get(&position)?)?;
            let liquid = Liquid::Water;
            Some(Fluid { liquid, height })
        }
    }

    /// The faces of the water at the origin: how each lies, its lowest corner and its height.
    fn seen(blocks: &[([i32; 3], Option<f64>)]) -> Vec<(Plane, Vec3, f64)> {
        let mut pool = Pool(blocks.iter().copied().collect());
        let faces = faces([0; 3], &mut pool);
        let seen = faces.iter().map(|it| (it.plane, it.corner(), it.height));
        seen.collect()
    }

    #[test]
    fn water_alone_has_six_faces() {
        let faces = seen(&[([0; 3], Some(SOURCE))]);
        assert_eq!(faces.len(), 6);
        assert_eq!(faces[0], (Plane::Y, [0.0, SOURCE - GAP, 0.0], 1.0));
        assert_eq!(faces[1], (Plane::Y, [0.0, GAP, 0.0], 1.0));
        assert_eq!(faces[2], (Plane::X, [GAP, 0.0, 0.0], SOURCE));
        assert_eq!(faces[5], (Plane::Z, [0.0, 0.0, 1.0 - GAP], SOURCE));
    }

    #[test]
    fn stone_hides_the_sides_and_the_bottom_but_not_the_surface() {
        let stone = [
            [1, 0, 0],
            [-1, 0, 0],
            [0, 1, 0],
            [0, -1, 0],
            [0, 0, 1],
            [0, 0, -1],
        ];
        let mut blocks = vec![([0; 3], Some(SOURCE))];
        blocks.extend(stone.map(|at| (at, None)));
        let faces = seen(&blocks);
        assert_eq!(faces, [(Plane::Y, [0.0, SOURCE - GAP, 0.0], 1.0)]);
    }

    #[test]
    fn only_the_step_between_two_surfaces_is_drawn() {
        let low = 0.5;
        let at_east = |faces: Vec<(Plane, Vec3, f64)>| {
            let mut faces = faces.into_iter();
            faces.find(|(plane, at, _)| *plane == Plane::X && at[0] > 0.5)
        };
        let step = seen(&[([0; 3], Some(SOURCE)), ([1, 0, 0], Some(low))]);
        let expected = (Plane::X, [1.0 - GAP, low, 0.0], SOURCE - low);
        assert_eq!(at_east(step), Some(expected));
        let level = seen(&[([0; 3], Some(SOURCE)), ([1, 0, 0], Some(SOURCE))]);
        assert_eq!(at_east(level), None);
    }

    #[test]
    fn water_under_water_fills_its_block() {
        let faces = seen(&[([0; 3], Some(0.5)), ([0, 1, 0], Some(0.5))]);
        // The bottom and the four sides.
        assert_eq!(faces.len(), 5);
        assert!(faces[1..].iter().all(|(_, _, height)| *height == 1.0));
    }

    #[test]
    fn a_point_is_in_the_water_up_to_its_surface() {
        let blocks = HashMap::from([([0; 3], Some(0.5)), ([0, 1, 0], Some(0.5))]);
        let mut pool = Pool(blocks);
        let mut at = |y| fluid_at([0.5, y, 0.5], |block| pool.fluid(block));
        // The lower block is full, because there is water above it.
        assert_eq!(at(0.9), Some(Liquid::Water));
        assert_eq!(at(1.4), Some(Liquid::Water));
        assert_eq!(at(1.6), None);
        assert_eq!(at(-0.1), None);
    }

    #[test]
    fn a_face_is_stretched_upwards_only() {
        let mut pool = Pool(HashMap::from([([0; 3], Some(0.5))]));
        let side = faces([0; 3], &mut pool)[2];
        let block = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let mut expected = block;
        expected[5] = 0.5;
        assert_eq!(side.stretch(block), expected);
    }
}
