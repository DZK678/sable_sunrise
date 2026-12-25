//! Entities that the server has in a plot.
//!
//! The server sends the position of an entity on a sub-level in plot space, and the game believes
//! it. So each tick the entity is moved to where that is in the world.

use crate::plot::PlotCoord;
use crate::sublevel::SubLevels;
use crate::vec3::Vec3;

/// More ticks than the game takes to ease any entity to a new position.
const MOST_STEPS: f64 = 100.0;
/// A shorter way than this is no movement, but rounding.
const STILL: f64 = 1e-6;

/// An entity that the server has in a plot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rider {
    plot: PlotCoord,
    local: Vec3,
    /// Where `place` put it last.
    world: Vec3,
}

impl Rider {
    /// An entity at a position that the server sent, if that is in a plot.
    pub fn new(position: Vec3) -> Option<Self> {
        Some(Self {
            plot: plot_at(position)?,
            local: position,
            world: position,
        })
    }

    /// The plot that it is in.
    pub fn plot(&self) -> PlotCoord {
        self.plot
    }

    /// The game has the entity here now. Returns whether it is still in a plot.
    ///
    /// The game eases an entity to a new position: with `n` ticks to go, it moves the entity by one
    /// part in `n` of the way. Here that way starts in the world, where `place` put the entity, and
    /// ends in a plot. That is millions of blocks, and only a few at the end are unknown. So the
    /// length of one step tells `n`, and then the end. The same step is then made in plot space.
    pub fn follow(&mut self, position: Vec3) -> bool {
        let axes = [0, 1, 2];
        let step = axes.map(|axis| position[axis] - self.world[axis]);
        if step.iter().all(|way| way.abs() < STILL) {
            return true;
        }
        let way = self.local[0] - self.world[0];
        let steps = (way / step[0]).round();
        if !(1.0..=MOST_STEPS).contains(&steps) {
            // It goes to some place in the world.
            return false;
        }
        let end = axes.map(|axis| self.world[axis] + step[axis] * steps);
        let Some(plot) = plot_at(end) else {
            return false;
        };
        if plot == self.plot {
            self.local = axes.map(|axis| self.local[axis] + (end[axis] - self.local[axis]) / steps);
        } else {
            (self.plot, self.local) = (plot, end);
        }
        true
    }

    /// Where to put the entity in the world, or `None` if its sub-level is not here.
    pub fn place(&mut self, levels: &SubLevels) -> Option<Vec3> {
        self.world = levels.get(self.plot)?.pose().point_to_world(self.local);
        Some(self.world)
    }
}

/// Where a point in the plot of a sub-level is in the world. `None` for any other point.
///
/// The server can put the player into a plot too. Java: `ClientPacketListenerMixin.java` in
/// `mixin/entity/entity_rotations_and_riding/`.
pub fn out_of_plot(position: Vec3, levels: &SubLevels) -> Option<Vec3> {
    let sub_level = levels.get(plot_at(position)?)?;
    Some(sub_level.pose().point_to_world(position))
}

/// The plot that a point is in. `None` for a point in the world.
pub fn plot_at(position: Vec3) -> Option<PlotCoord> {
    let [x, _, z] = position.map(|axis| axis.floor() as i32 >> 4);
    PlotCoord::from_chunk(x, z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pose::Pose;
    use crate::sublevel::{SubLevel, Uuid};

    #[test]
    fn a_point_in_a_plot_has_a_place_in_the_world() {
        let levels = levels([5.0, 70.0, -5.0]);
        let point = [MIDDLE[0] + 1.0, MIDDLE[1] + 2.0, MIDDLE[2]];
        assert_eq!(out_of_plot(point, &levels), Some([4.0, 72.0, -5.0]));
        assert_eq!(out_of_plot([4.0, 72.0, -5.0], &levels), None);
        assert_eq!(out_of_plot(point, &SubLevels::default()), None);
    }

    /// The point that the sub-level turns about.
    const MIDDLE: Vec3 = [20_481_000.0, 100.0, 20_481_000.0];

    /// A sub-level at this place, turned by 180° about y.
    fn levels(position: Vec3) -> SubLevels {
        let pose = Pose {
            position,
            orientation: [0.0, 1.0, 0.0, 0.0],
            rotation_point: MIDDLE,
        };
        let mut levels = SubLevels::default();
        let plot = plot_at(MIDDLE).unwrap();
        levels.start(plot, SubLevel::new(Uuid(1), pose, pose, 0));
        levels
    }

    fn beside(x: f64) -> Vec3 {
        [MIDDLE[0] + x, MIDDLE[1], MIDDLE[2]]
    }

    fn assert_near(actual: Vec3, expected: Vec3) {
        let near = |axis: usize| (actual[axis] - expected[axis]).abs() < 1e-5;
        assert!((0..3).all(near), "{actual:?} is not {expected:?}");
    }

    /// What the game does to an entity that has `steps` ticks to go to `end`.
    fn eased(from: Vec3, end: Vec3, steps: f64) -> Vec3 {
        [0, 1, 2].map(|axis| from[axis] + (end[axis] - from[axis]) / steps)
    }

    #[test]
    fn it_moves_with_its_sub_level() {
        let mut rider = Rider::new(beside(2.0)).unwrap();
        let world = rider.place(&levels([50.0, 70.0, 50.0])).unwrap();
        assert_near(world, [48.0, 70.0, 50.0]);
        // The server sends nothing, and the game leaves it where it was put.
        assert!(rider.follow(world));
        let world = rider.place(&levels([60.0, 71.0, 50.0])).unwrap();
        assert_near(world, [58.0, 71.0, 50.0]);
    }

    #[test]
    fn it_walks_in_plot_space_while_the_sub_level_moves() {
        let mut rider = Rider::new(beside(2.0)).unwrap();
        let mut x = 50.0;
        let mut world = rider.place(&levels([x, 70.0, 50.0])).unwrap();
        // It goes 0.9 blocks in three ticks.
        for (steps, walked) in [(3.0, 0.3), (2.0, 0.6), (1.0, 0.9)] {
            assert!(rider.follow(eased(world, beside(2.9), steps)));
            x += 5.0;
            world = rider.place(&levels([x, 70.0, 50.0])).unwrap();
            assert_near(world, [x - 2.0 - walked, 70.0, 50.0]);
        }
    }

    #[test]
    fn it_can_leave() {
        let mut rider = Rider::new(beside(2.0)).unwrap();
        let world = rider.place(&levels([50.0, 70.0, 50.0])).unwrap();
        let on_land = [40.0, 64.0, 50.0];
        let mut other = rider;
        assert!(!rider.follow(eased(world, on_land, 3.0)));
        assert!(!other.follow(on_land));
        assert_eq!(Rider::new(on_land), None);
    }

    #[test]
    fn it_can_change_to_another_sub_level() {
        let mut rider = Rider::new(beside(2.0)).unwrap();
        let world = rider.place(&levels([50.0, 70.0, 50.0])).unwrap();
        // The next plot is 2048 blocks on.
        assert!(rider.follow(eased(world, beside(2_050.0), 3.0)));
        assert_eq!(rider.place(&levels([50.0, 70.0, 50.0])), None);
    }
}
