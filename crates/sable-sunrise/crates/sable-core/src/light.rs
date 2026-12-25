//! How bright a sub-level is.
//!
//! Its blocks light it in its plot, but the sky over a plot is always open. So the sky light comes
//! from the plot, and is then scaled by the sky light where the sub-level is in the world.

use crate::plot::Bounds;
use crate::pose::Pose;

/// Block light and sky light, each 0 to 15.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Light {
    /// From blocks.
    pub block: u8,
    /// From the sky.
    pub sky: u8,
}

impl Light {
    /// The brighter of each.
    pub fn brightest(self, other: Self) -> Self {
        Self {
            block: self.block.max(other.block),
            sky: self.sky.max(other.sky),
        }
    }

    /// This light on a sub-level that gets `sky` where it is.
    ///
    /// Java: `scaleSkyLight` in `sublevel/ClientSubLevel.java`.
    pub fn under_sky(self, sky: u8) -> Self {
        let scale = f32::from(sky) / 15.0;
        // It rounds down, as Java's cast does.
        let sky = (f32::from(self.sky) * scale) as u8;
        Self { sky, ..self }
    }
}

/// The sky light where a sub-level is. `sky` reads it at a block of the world.
///
/// Java: `computeSubLevelSkyLight` in `sublevel/ClientSubLevel.java`.
pub fn sky_over(pose: &Pose, bounds: Bounds, mut sky: impl FnMut([i32; 3]) -> u8) -> u8 {
    let mut sky_at = |x: f64, y: f64, z: f64| sky([x, y, z].map(|axis| axis.floor() as i32));
    let [min, max] = pose.world_box(bounds);
    let size: f64 = min.iter().zip(max).map(|(min, max)| max - min).product();
    if size < 9.0 {
        // So small that the point it turns about may be inside a block of the world.
        let [x, y, z] = pose.position;
        let near = [y, y + 1.0, y - 1.0].map(|y| sky_at(x, y, z));
        return near.into_iter().find(|light| *light > 0).unwrap_or(0);
    }
    let [x, y, z] = [0, 1, 2].map(|axis| f64::midpoint(min[axis], max[axis]));
    let places = [
        [x, z],
        [min[0], min[2]],
        [max[0], min[2]],
        [min[0], max[2]],
        [max[0], max[2]],
    ];
    let lights = places.map(|[x, z]| sky_at(x, y + 0.1, z));
    lights.into_iter().max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sub-level with a side of `side` blocks whose middle is at (0.5, 64.5, 0.5).
    fn cube(side: i32) -> (Pose, Bounds) {
        let corner = [20_480_000, 64, 20_480_000];
        let pose = Pose {
            position: [0.5, 64.5, 0.5],
            rotation_point: corner.map(|axis| f64::from(axis) + f64::from(side) / 2.0),
            ..Pose::IDENTITY
        };
        let bounds = Bounds::new(corner, corner.map(|axis| axis + side - 1));
        (pose, bounds.unwrap())
    }

    #[test]
    fn the_world_dims_the_sky_light_of_the_plot() {
        let light = |block, sky| Light { block, sky };
        assert_eq!(light(9, 15).under_sky(15), light(9, 15));
        assert_eq!(light(9, 15).under_sky(4), light(9, 4));
        assert_eq!(light(9, 15).under_sky(0), light(9, 0));
        // 7 × 10 / 15 is 4.67.
        assert_eq!(light(0, 7).under_sky(10), light(0, 4));
        assert_eq!(light(9, 2).brightest(light(3, 8)), light(9, 8));
    }

    #[test]
    fn one_lit_corner_lights_a_large_sub_level() {
        let (pose, bounds) = cube(4);
        // It reaches from -1.5 to 2.5.
        let corner = [2, 64, -2];
        let sky = |at| if at == corner { 12 } else { 3 };
        assert_eq!(sky_over(&pose, bounds, sky), 12);
        assert_eq!(sky_over(&pose, bounds, |_| 3), 3);
    }

    #[test]
    fn a_small_sub_level_looks_past_the_block_it_is_in() {
        let (pose, bounds) = cube(1);
        let above = |[_, y, _]: [i32; 3]| if y == 65 { 11 } else { 0 };
        assert_eq!(sky_over(&pose, bounds, above), 11);
        let here = |[_, y, _]: [i32; 3]| if y == 64 { 5 } else { 15 };
        assert_eq!(sky_over(&pose, bounds, here), 5);
        assert_eq!(sky_over(&pose, bounds, |_| 0), 0);
    }
}
