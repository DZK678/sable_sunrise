//! What to tell the server when the player hits a block, so that it can push a sub-level.
//!
//! Java: `network/client/ClientSubLevelPunchHelper.java`.

use crate::plot::PlotCoord;
use crate::sublevel::{SubLevels, Uuid};
use crate::vec3::{Vec3, sub};

/// A hit as the server wants to know it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Punch {
    /// The way from the centre of the sub-level to the hit, along the axes of the world. For a
    /// block of the world, the place of the hit.
    pub offset: Vec3,
    /// Where the player looks, as seen from the sub-level that they ride.
    pub direction: Vec3,
}

/// The player hits a block at `point` in the world. `None` if no sub-level is to be pushed.
///
/// Who stands on a sub-level and hits something else is pushed away together with it. Nobody can
/// push what they stand on by hitting it.
pub fn punch(
    block: [i32; 3],
    point: Vec3,
    look: Vec3,
    riding: Option<Uuid>,
    levels: &SubLevels,
) -> Option<Punch> {
    let [x, _, z] = block;
    let plot = PlotCoord::from_chunk(x >> 4, z >> 4);
    let hit = plot.and_then(|plot| levels.get(plot));
    let ridden = riding.and_then(|id| levels.by_id(id));
    if hit.map(|level| level.id) == ridden.map(|level| level.id) {
        return None;
    }
    let offset = hit.map_or(point, |hit| {
        let pose = hit.last_pose();
        let mut local = pose.point_to_local(point);
        // The sub-level has moved since the player aimed, but they did hit this block.
        for (axis, low) in local.iter_mut().zip(block.map(f64::from)) {
            *axis = axis.clamp(low, low + 1.0);
        }
        pose.direction_to_world(sub(local, pose.rotation_point))
    });
    let direction = ridden.map_or(look, |it| it.last_pose().direction_to_local(look));
    Some(Punch { offset, direction })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pose::Pose;
    use crate::sublevel::SubLevel;
    use crate::vec3::{add, distance};

    const RAFT: Uuid = Uuid(1);
    const SHIP: Uuid = Uuid(2);
    const EAST: Vec3 = [1.0, 0.0, 0.0];

    fn plot(x: i32) -> PlotCoord {
        PlotCoord::new(x, 0).unwrap()
    }

    /// Adds a sub-level that turns about the lowest corner of its plot. Returns that corner.
    fn add_level(levels: &mut SubLevels, plot: PlotCoord, id: Uuid, pose: Pose) -> [i32; 3] {
        let [x, z] = plot.min_chunk();
        let corner = [x * 16, 0, z * 16];
        let pose = Pose {
            rotation_point: corner.map(f64::from),
            ..pose
        };
        levels.start(plot, SubLevel::new(id, pose, pose, 0));
        corner
    }

    #[track_caller]
    fn assert_near(actual: Vec3, expected: Vec3) {
        let far = distance(actual, expected);
        assert!(far < 1e-6, "{actual:?} is not {expected:?}");
    }

    /// A quarter turn to the left, which takes east to north.
    fn turned_at(position: Vec3) -> Pose {
        let half = 0.5_f64.sqrt();
        Pose {
            position,
            orientation: [0.0, half, 0.0, half],
            ..Pose::IDENTITY
        }
    }

    #[test]
    fn from_the_ground_the_hit_is_seen_from_the_centre() {
        let mut levels = SubLevels::default();
        let centre = [100.0, 64.0, 200.0];
        let block = add_level(&mut levels, plot(0), RAFT, turned_at(centre));
        // After the turn the block reaches east and north from the centre.
        let hit = [0.5, 0.25, -0.75];
        let punch = punch(block, add(centre, hit), EAST, None, &levels).expect("it is hit");
        assert_near(punch.offset, hit);
        assert_eq!(punch.direction, EAST);
    }

    #[test]
    fn the_hit_stays_in_its_block_when_the_sub_level_moves() {
        let mut levels = SubLevels::default();
        let pose = Pose::IDENTITY;
        let block = add_level(&mut levels, plot(0), RAFT, pose);
        let punch = punch(block, [-0.5, 0.5, 1.5], EAST, None, &levels).expect("it is hit");
        assert_near(punch.offset, [0.0, 0.5, 1.0]);
    }

    #[test]
    fn from_a_sub_level_the_look_is_seen_from_there() {
        let mut levels = SubLevels::default();
        let raft = add_level(&mut levels, plot(0), RAFT, turned_at([0.0; 3]));
        let at = [5.0, 0.0, 0.0];
        let ship = Pose {
            position: at,
            ..Pose::IDENTITY
        };
        let ship = add_level(&mut levels, plot(1), SHIP, ship);
        let hit = punch(ship, at, EAST, Some(RAFT), &levels).expect("it is hit");
        assert_near(hit.offset, [0.0; 3]);
        // East in the world is south on the raft.
        assert_near(hit.direction, [0.0, 0.0, 1.0]);

        let ground = punch([5, 63, 0], [5.5, 64.0, 0.5], EAST, Some(RAFT), &levels);
        let ground = ground.expect("the raft is pushed away");
        assert_eq!(ground.offset, [5.5, 64.0, 0.5]);
        assert_near(ground.direction, [0.0, 0.0, 1.0]);

        assert_eq!(punch(raft, [0.0; 3], EAST, Some(RAFT), &levels), None);
    }

    #[test]
    fn hitting_the_ground_from_the_ground_does_nothing() {
        let levels = SubLevels::default();
        assert_eq!(punch([0; 3], [0.5; 3], EAST, None, &levels), None);
        // A sub-level that is gone does not count.
        assert_eq!(punch([0; 3], [0.5; 3], EAST, Some(SHIP), &levels), None);
    }
}
