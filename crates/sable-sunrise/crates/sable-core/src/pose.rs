//! The six-degrees-of-freedom pose of a sub-level.
//!
//! The reference is `sable-companion` (MIT),
//! `common/src/main/java/dev/ryanhcode/sable/companion/math/Pose3dc.java`.

use crate::plot::Bounds;
use crate::vec3::{Vec3, add, cross, scale, sub};

/// Places a sub-level's plot-space blocks in the world.
///
/// `world = orientation * (local - rotation_point) + position`. Sable also has a scale, which its
/// pose codec never sends, so it is always one on a client.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// World position of `rotation_point`, in blocks.
    pub position: Vec3,
    /// Quaternion as `[x, y, z, w]`. It must not be zero. Its length is divided out, because it
    /// arrives as four `f32` and is never exactly one.
    pub orientation: [f64; 4],
    /// The plot-space point the sub-level turns about, in blocks.
    pub rotation_point: Vec3,
}

impl Pose {
    /// Leaves every point where it is.
    pub const IDENTITY: Self = Self {
        position: [0.0; 3],
        orientation: [0.0, 0.0, 0.0, 1.0],
        rotation_point: [0.0; 3],
    };

    /// Where a plot-space point is in the world.
    pub fn point_to_world(&self, local: Vec3) -> Vec3 {
        // The subtraction comes first, so what gets turned is small and keeps its precision.
        let offset = sub(local, self.rotation_point);
        add(self.direction_to_world(offset), self.position)
    }

    /// The plot-space point that is at this place in the world.
    pub fn point_to_local(&self, world: Vec3) -> Vec3 {
        let offset = sub(world, self.position);
        add(self.direction_to_local(offset), self.rotation_point)
    }

    /// Turns a plot-space direction, velocity or normal into the world. Its length stays the same.
    pub fn direction_to_world(&self, local: Vec3) -> Vec3 {
        rotate(self.orientation, local)
    }

    /// Turns a world direction, velocity or normal into plot space. Its length stays the same.
    pub fn direction_to_local(&self, world: Vec3) -> Vec3 {
        let [x, y, z, w] = self.orientation;
        rotate([-x, -y, -z, w], world)
    }

    /// The smallest and largest corner of the box in the world that holds these blocks.
    pub fn world_box(&self, bounds: Bounds) -> [Vec3; 2] {
        let low = bounds.min().map(f64::from);
        let high = bounds.max().map(|axis| f64::from(axis) + 1.0);
        let mut corners = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
        for x in [low[0], high[0]] {
            for y in [low[1], high[1]] {
                for z in [low[2], high[2]] {
                    let corner = self.point_to_world([x, y, z]);
                    for axis in 0..3 {
                        corners[0][axis] = corners[0][axis].min(corner[axis]);
                        corners[1][axis] = corners[1][axis].max(corner[axis]);
                    }
                }
            }
        }
        corners
    }

    /// How each block is turned: the top three rows of a transform, row by row. It moves nothing,
    /// because the place of a block needs `f64`. That is `point_to_world` of its lowest corner.
    pub fn block_transform(&self) -> [f32; 12] {
        let [x, y, z] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
            .map(|axis| self.direction_to_world(axis).map(|part| part as f32));
        [
            x[0], y[0], z[0], 0.0, //
            x[1], y[1], z[1], 0.0, //
            x[2], y[2], z[2], 0.0,
        ]
    }
}

/// `q * v * q⁻¹`, for a quaternion of any length but zero.
fn rotate([x, y, z, w]: [f64; 4], v: Vec3) -> Vec3 {
    let axis = [x, y, z];
    let turn = cross(axis, v);
    let both = add(scale(turn, w), cross(axis, turn));
    add(v, scale(both, 2.0 / (x * x + y * y + z * z + w * w)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_1_SQRT_2 as ROOT_HALF;

    const QUARTER_X: [f64; 4] = [ROOT_HALF, 0.0, 0.0, ROOT_HALF];
    const QUARTER_Y: [f64; 4] = [0.0, ROOT_HALF, 0.0, ROOT_HALF];
    const QUARTER_Z: [f64; 4] = [0.0, 0.0, ROOT_HALF, ROOT_HALF];

    fn turned(orientation: [f64; 4]) -> Pose {
        Pose {
            orientation,
            ..Pose::IDENTITY
        }
    }

    #[track_caller]
    fn assert_near(actual: Vec3, expected: Vec3, tolerance: f64) {
        let near = actual
            .iter()
            .zip(expected)
            .all(|(a, e)| (a - e).abs() <= tolerance);
        assert!(near, "{actual:?} is not {expected:?}");
    }

    #[test]
    fn the_identity_moves_nothing() {
        let point = [20_480_000.5, -64.0, 20_480_015.25];
        assert_eq!(Pose::IDENTITY.point_to_world(point), point);
        assert_eq!(Pose::IDENTITY.point_to_local(point), point);
        assert_eq!(Pose::IDENTITY.direction_to_world(point), point);
        assert_eq!(Pose::IDENTITY.direction_to_local(point), point);
    }

    /// Right-handed: about x, y goes to z; about y, z goes to x; about z, x goes to y.
    #[test]
    fn a_quarter_turn_on_each_axis() {
        let v = [1.0, 2.0, 3.0];
        for (orientation, expected) in [
            (QUARTER_X, [1.0, -3.0, 2.0]),
            (QUARTER_Y, [3.0, 2.0, -1.0]),
            (QUARTER_Z, [-2.0, 1.0, 3.0]),
        ] {
            let pose = turned(orientation);
            assert_near(pose.direction_to_world(v), expected, 1e-12);
            assert_near(pose.direction_to_local(expected), v, 1e-12);
            assert_near(pose.point_to_world(v), expected, 1e-12);
        }
    }

    #[test]
    fn the_rotation_point_goes_to_the_position_and_the_rest_turns_about_it() {
        let pose = Pose {
            position: [100.0, 64.0, -20.0],
            orientation: QUARTER_Y,
            rotation_point: [20_480_008.0, 128.0, 20_480_008.0],
        };
        assert_near(pose.point_to_world(pose.rotation_point), pose.position, 0.0);
        // Two blocks along x and one up from the rotation point: x turns to -z.
        let local = [20_480_010.0, 129.0, 20_480_008.0];
        assert_near(pose.point_to_world(local), [100.0, 65.0, -22.0], 1e-9);
        assert_near(pose.point_to_local([100.0, 65.0, -22.0]), local, 1e-8);
    }

    #[test]
    fn a_round_trip_at_plot_coordinates_keeps_the_point() {
        let pose = Pose {
            position: [-1234.567, 71.03, 9876.54],
            orientation: [0.1, -0.5, 0.3, 0.8],
            rotation_point: [20_480_064.37, 127.9, 22_577_151.12],
        };
        let local = [20_480_001.25, 319.0, 22_577_100.875];
        let back = pose.point_to_local(pose.point_to_world(local));
        assert_near(back, local, 1e-6);
    }

    #[test]
    fn the_length_of_the_quaternion_does_not_matter() {
        let v = [1.0, 2.0, 3.0];
        let exact = [0.1, -0.5, 0.3, 0.8];
        let longer = exact.map(|part| part * 1.0001);
        let expected = turned(exact).direction_to_world(v);
        assert_near(turned(longer).direction_to_world(v), expected, 1e-12);
        let length = |v: Vec3| v.iter().map(|axis| axis * axis).sum::<f64>();
        assert!((length(expected) - length(v)).abs() < 1e-12);
    }

    #[test]
    fn a_block_is_whole_after_the_transform() {
        let pose = Pose {
            position: [100.0, 64.0, -7.5],
            orientation: [0.1, -0.7, 0.3, 0.6],
            rotation_point: [20_480_008.0, 70.0, 20_480_008.0],
        };
        let block = [20_480_011.0, 72.0, 20_480_003.0];
        let origin = pose.point_to_world(block);
        let rows = pose.block_transform();
        for corner in [[1.0, 0.0, 0.0], [0.0, 1.0, 1.0], [1.0, 1.0, 1.0]] {
            let turned = [0, 4, 8].map(|row| {
                let parts = (0..3).map(|axis| f64::from(rows[row + axis]) * corner[axis]);
                parts.sum::<f64>()
            });
            let expected = pose.point_to_world(add(block, corner));
            assert_near(add(origin, turned), expected, 1e-6);
        }
    }

    #[test]
    fn the_box_of_a_turned_sub_level_holds_its_corners() {
        // One block, turned by 45° about its lowest edge.
        let eighth = std::f64::consts::FRAC_PI_8;
        let pose = turned([0.0, eighth.sin(), 0.0, eighth.cos()]);
        let [min, max] = pose.world_box(Bounds::new([0; 3], [0; 3]).unwrap());
        let root_2 = std::f64::consts::SQRT_2;
        assert_near(min, [0.0, 0.0, -root_2 / 2.0], 1e-12);
        assert_near(max, [root_2, 1.0, root_2 / 2.0], 1e-12);
    }
}
