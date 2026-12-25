//! Which block a ray hits, in the world and in each sub-level.
//!
//! A sub-level does not stretch anything, so distances in its plot are distances in the world.
//!
//! Java: `mixin/clip_overwrite/BlockGetterMixin.java`.

use crate::plot::{Bounds, PlotCoord};
use crate::pose::Pose;
use crate::sublevel::{SubLevel, SubLevels};
use crate::vec3::{Vec3, add, distance, scale, sub};

/// Coordinates past this are wrong. It also keeps block positions inside `i32`.
const FAR: f64 = 1e9;
/// A shorter ray than this has no direction.
const SHORTEST: f64 = 1e-6;

/// The lowest and the highest corner of a box.
pub type Corners = [Vec3; 2];

/// The shapes of blocks.
pub trait Shapes {
    /// The boxes of the block at a position, from its lowest corner. A ray finds only what lies
    /// between 0 and 1.
    fn boxes(&self, block: [i32; 3]) -> Vec<Corners>;
}

/// One of the six sides of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Face {
    /// 0, 1 or 2 for x, y or z.
    pub axis: usize,
    /// Whether it faces the way that this axis grows.
    pub positive: bool,
}

/// A block that a ray hits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// The block.
    pub block: [i32; 3],
    /// The side of its shape that the ray came through.
    pub face: Face,
    /// Where the ray meets the shape. In the same space as the block.
    pub point: Vec3,
    /// How far that is from the start of the ray.
    pub distance: f64,
    /// Whether the ray starts in the shape.
    pub inside: bool,
}

/// A ray from one point to another.
#[derive(Clone, Copy, Debug)]
struct Ray {
    from: Vec3,
    way: Vec3,
    length: f64,
}

impl Ray {
    /// `None` if it is too short to have a direction, or if a coordinate makes no sense.
    fn new(from: Vec3, to: Vec3) -> Option<Self> {
        let known = from.iter().chain(&to).all(|axis| axis.abs() < FAR);
        let way = sub(to, from);
        let length = distance(from, to);
        (known && length > SHORTEST).then_some(Self { from, way, length })
    }

    /// The part of the way at which it enters a box, and through which face. The face is `None` if
    /// it starts in the box.
    fn enter(&self, [min, max]: Corners) -> Option<(f64, Option<Face>)> {
        let (mut enter, mut leave, mut face) = (0.0, 1.0, None);
        for axis in 0..3 {
            let (from, way) = (self.from[axis], self.way[axis]);
            if way == 0.0 {
                // On the edge between two boxes it is in the higher one only.
                if from < min[axis] || from >= max[axis] {
                    return None;
                }
                continue;
            }
            let positive = way < 0.0;
            let (near, far) = if positive {
                (max[axis], min[axis])
            } else {
                (min[axis], max[axis])
            };
            let (near, far) = ((near - from) / way, (far - from) / way);
            if near >= enter {
                (enter, face) = (near, Some(Face { axis, positive }));
            }
            leave = f64::min(leave, far);
        }
        (enter < leave).then_some((enter, face))
    }

    /// The face that it would come through if it started outside.
    fn facing(&self) -> Face {
        let longest = |a: &usize, b: &usize| self.way[*a].abs().total_cmp(&self.way[*b].abs());
        let axis = (0..3).max_by(longest).unwrap_or(0);
        let positive = self.way[axis] < 0.0;
        Face { axis, positive }
    }
}

/// The first block that a ray hits. The blocks and both points are in the same space.
pub fn cast(from: Vec3, to: Vec3, shapes: &impl Shapes) -> Option<Hit> {
    let ray = Ray::new(from, to)?;
    let mut block = from.map(|axis| axis.floor() as i32);
    loop {
        let corner = block.map(f64::from);
        let shift = |[min, max]: Corners| [add(corner, min), add(corner, max)];
        let boxes = shapes.boxes(block).into_iter().map(shift);
        let entered = boxes.filter_map(|shape| ray.enter(shape));
        if let Some((part, face)) = entered.min_by(|(a, _), (b, _)| a.total_cmp(b)) {
            return Some(Hit {
                block,
                face: face.unwrap_or_else(|| ray.facing()),
                point: add(from, scale(ray.way, part)),
                distance: ray.length * part,
                inside: face.is_none(),
            });
        }
        // Goes on through the side of this block that is the nearest.
        let mut next = (f64::INFINITY, 0);
        for axis in 0..3 {
            let far_side = corner[axis] + if ray.way[axis] > 0.0 { 1.0 } else { 0.0 };
            let part = (far_side - from[axis]) / ray.way[axis];
            if ray.way[axis] != 0.0 && part < next.0 {
                next = (part, axis);
            }
        }
        let (part, axis) = next;
        if part > 1.0 {
            return None;
        }
        block[axis] += if ray.way[axis] > 0.0 { 1 } else { -1 };
    }
}

/// The first block of a sub-level that a ray in the world hits, with everything in plot space.
/// It has to be nearer than `limit`, which is how far away the ray hits the world.
///
/// `pose` says where a sub-level is, because the player sees it between two ticks.
pub fn cast_sub_levels(
    from: Vec3,
    to: Vec3,
    limit: f64,
    levels: &SubLevels,
    pose: impl Fn(&SubLevel) -> Pose,
    shapes: &impl Shapes,
) -> Option<(PlotCoord, Hit)> {
    cast_among(from, to, limit, levels.iter(), pose, shapes)
}

/// The same as `cast_sub_levels`, for some of the sub-levels only.
pub fn cast_among<'a>(
    from: Vec3,
    to: Vec3,
    limit: f64,
    levels: impl Iterator<Item = (PlotCoord, &'a SubLevel)>,
    pose: impl Fn(&SubLevel) -> Pose,
    shapes: &impl Shapes,
) -> Option<(PlotCoord, Hit)> {
    let hits = levels.filter_map(|(plot, sub_level)| {
        let pose = pose(sub_level);
        let (from, to) = (pose.point_to_local(from), pose.point_to_local(to));
        // Most sub-levels are far from the ray.
        Ray::new(from, to)?.enter(corners(sub_level.bounds?))?;
        cast(from, to, shapes).map(|hit| (plot, hit))
    });
    let near = hits.filter(|(_, hit)| hit.distance < limit);
    near.min_by(|(_, a), (_, b)| a.distance.total_cmp(&b.distance))
}

/// Where a player looks, from the yaw and pitch in degrees. Its length is 1.
pub fn look_direction([yaw, pitch]: [f32; 2]) -> Vec3 {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    let level = pitch.cos();
    [-yaw.sin() * level, -pitch.sin(), yaw.cos() * level]
}

/// The yaw and pitch in degrees of who looks this way. It is `yaw` for straight up or down, which has
/// none.
pub fn look_angles(way: Vec3, yaw: f32) -> [f32; 2] {
    let [x, y, z] = way;
    let level = x.hypot(z);
    let pitch = (-y).atan2(level).to_degrees() as f32;
    if level < 1e-6 {
        return [yaw, pitch];
    }
    [(-x).atan2(z).to_degrees() as f32, pitch]
}

/// The part of the way from one point to another at which it enters a box.
pub(crate) fn enter_box(from: Vec3, to: Vec3, corners: Corners) -> Option<f64> {
    let (part, _) = Ray::new(from, to)?.enter(corners)?;
    Some(part)
}

/// The box that holds these blocks.
pub fn corners(bounds: Bounds) -> Corners {
    let max = bounds.max().map(|axis| f64::from(axis) + 1.0);
    [bounds.min().map(f64::from), max]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sublevel::Uuid;

    const CUBE: Corners = [[0.0; 3], [1.0; 3]];
    const SLAB: Corners = [[0.0; 3], [1.0, 0.5, 1.0]];
    const UP: Face = Face {
        axis: 1,
        positive: true,
    };

    /// Some blocks, each with one box.
    struct World(Vec<([i32; 3], Corners)>);

    impl Shapes for World {
        fn boxes(&self, block: [i32; 3]) -> Vec<Corners> {
            let here = self.0.iter().filter(|(at, _)| *at == block);
            here.map(|(_, shape)| *shape).collect()
        }
    }

    fn assert_near(actual: Vec3, expected: Vec3) {
        let near = |axis: usize| (actual[axis] - expected[axis]).abs() < 1e-6;
        assert!((0..3).all(near), "{actual:?} is not {expected:?}");
    }

    #[test]
    fn it_hits_the_first_block_on_the_way() {
        let world = World(vec![([5, 0, 0], CUBE), ([3, 0, 0], CUBE)]);
        let hit = cast([0.5, 0.5, 0.5], [9.5, 0.5, 0.5], &world).unwrap();
        assert_eq!(hit.block, [3, 0, 0]);
        let west = Face {
            axis: 0,
            positive: false,
        };
        assert_eq!((hit.face, hit.inside), (west, false));
        assert_near(hit.point, [3.0, 0.5, 0.5]);
        assert!((hit.distance - 2.5).abs() < 1e-9);
    }

    #[test]
    fn it_goes_through_negative_coordinates_and_corners() {
        let world = World(vec![([-3, -3, -3], CUBE)]);
        let hit = cast([1.5; 3], [-5.0; 3], &world).unwrap();
        assert_eq!(hit.block, [-3, -3, -3]);
        assert_near(hit.point, [-2.0; 3]);
    }

    #[test]
    fn it_can_miss() {
        let world = World(vec![([3, 0, 0], SLAB)]);
        // Over the slab, beside it, and too short.
        assert_eq!(cast([0.5, 0.7, 0.5], [9.5, 0.7, 0.5], &world), None);
        assert_eq!(cast([0.5, 0.2, 1.5], [9.5, 0.2, 1.5], &world), None);
        assert_eq!(cast([0.5, 0.2, 0.5], [2.9, 0.2, 0.5], &world), None);
        // Down onto the slab.
        let hit = cast([3.5, 2.0, 0.5], [3.5, 0.0, 0.5], &world).unwrap();
        assert_eq!(hit.face, UP);
        assert_near(hit.point, [3.5, 0.5, 0.5]);
    }

    #[test]
    fn it_can_start_in_a_block() {
        let world = World(vec![([0, 0, 0], CUBE), ([0, -1, 0], CUBE)]);
        let hit = cast([0.5; 3], [0.6, -3.0, 0.5], &world).unwrap();
        assert_eq!((hit.block, hit.inside), ([0, 0, 0], true));
        assert_eq!((hit.face, hit.distance), (UP, 0.0));
        assert_near(hit.point, [0.5; 3]);
    }

    #[test]
    fn along_an_edge_it_hits_one_block() {
        // The ray is on the edge that four rows of blocks share.
        let along = |y, z| {
            let world = World(vec![([3, y, z], CUBE)]);
            cast([0.5, 1.0, 1.0], [9.5, 1.0, 1.0], &world).is_some()
        };
        let hits = [along(0, 0), along(0, 1), along(1, 0), along(1, 1)];
        assert_eq!(hits, [false, false, false, true]);
    }

    #[test]
    fn a_ray_without_a_direction_hits_nothing() {
        let world = World(vec![([0, 0, 0], CUBE)]);
        assert_eq!(cast([0.5; 3], [0.5; 3], &world), None);
        assert_eq!(cast([f64::NAN; 3], [0.5; 3], &world), None);
        assert_eq!(cast([0.5; 3], [f64::INFINITY; 3], &world), None);
    }

    /// The lowest corner of a plot.
    fn corner(plot: PlotCoord) -> [i32; 3] {
        let [x, z] = plot.min_chunk();
        [x * 16, 64, z * 16]
    }

    /// Adds a sub-level of one block that turns about the middle of the block.
    fn add_block(levels: &mut SubLevels, plot: PlotCoord, position: Vec3, turn: [f64; 4]) {
        let block = corner(plot);
        let pose = Pose {
            position,
            orientation: turn,
            rotation_point: add(block.map(f64::from), [0.5; 3]),
        };
        let mut sub_level = SubLevel::new(Uuid(1), pose, pose, 0);
        sub_level.bounds = Bounds::new(block, block);
        levels.start(plot, sub_level);
    }

    #[test]
    fn it_hits_a_turned_sub_level() {
        // Turned by 45° about y, so that an edge of the block points along x.
        let eighth = std::f64::consts::FRAC_PI_8;
        let plot = PlotCoord::new(0, 0).unwrap();
        let mut levels = SubLevels::default();
        let turn = [0.0, eighth.sin(), 0.0, eighth.cos()];
        add_block(&mut levels, plot, [10.0, 5.0, 0.0], turn);
        let world = World(vec![(corner(plot), CUBE)]);
        let look = |z: f64, limit: f64| {
            let (from, to) = ([0.0, 5.0, z], [20.0, 5.0, z]);
            cast_sub_levels(from, to, limit, &levels, |it| *it.pose(), &world)
        };
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let (hit_plot, hit) = look(0.1, 20.0).unwrap();
        assert_eq!((hit_plot, hit.block), (plot, corner(plot)));
        assert!((hit.distance - (10.0 - half + 0.1)).abs() < 1e-6);
        let in_world = levels.get(plot).unwrap().pose().point_to_world(hit.point);
        assert_near(in_world, [hit.distance, 5.0, 0.1]);
        // An unturned block would be 0.5 wide to each side.
        assert!(look(0.6, 20.0).is_some());
        assert!(look(0.8, 20.0).is_none());
        // The world is hit before it.
        assert!(look(0.1, 9.0).is_none());
    }

    #[test]
    fn the_nearest_of_overlapping_sub_levels_is_hit() {
        let plots = [0, 1].map(|x| PlotCoord::new(x, 0).unwrap());
        let mut levels = SubLevels::default();
        let straight = Pose::IDENTITY.orientation;
        add_block(&mut levels, plots[0], [10.3, 5.0, 0.0], straight);
        add_block(&mut levels, plots[1], [10.0, 5.0, 0.0], straight);
        let world = World(plots.map(|plot| (corner(plot), CUBE)).to_vec());
        let look = |from: Vec3, to: Vec3| {
            let hit = cast_sub_levels(from, to, 50.0, &levels, |it| *it.pose(), &world);
            hit.map(|(plot, _)| plot)
        };
        let ends = [[0.0, 5.0, 0.0], [20.0, 5.0, 0.0]];
        assert_eq!(look(ends[0], ends[1]), Some(plots[1]));
        assert_eq!(look(ends[1], ends[0]), Some(plots[0]));
    }

    #[test]
    fn the_player_looks_as_in_the_game() {
        assert_near(look_direction([0.0, 0.0]), [0.0, 0.0, 1.0]);
        assert_near(look_direction([90.0, 0.0]), [-1.0, 0.0, 0.0]);
        assert_near(look_direction([180.0, 0.0]), [0.0, 0.0, -1.0]);
        assert_near(look_direction([37.0, 90.0]), [0.0, -1.0, 0.0]);
        let half = std::f64::consts::FRAC_1_SQRT_2;
        assert_near(look_direction([-90.0, -45.0]), [half, half, 0.0]);
    }
}
