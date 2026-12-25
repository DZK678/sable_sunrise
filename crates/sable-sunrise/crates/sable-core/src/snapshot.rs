//! Turning the server's snapshots into smooth movement.
//!
//! Java: `network/client/SubLevelSnapshotInterpolator.java`.

use crate::pose::Pose;
use std::collections::VecDeque;

/// Poses this many ticks behind the playback point are dropped.
const KEPT_TICKS: f64 = 6.0;
/// How far past the last pose the movement is extended, in ticks.
const MAX_EXTENSION: f64 = 1.0;
/// Most poses kept. The Java has no limit. This is over three seconds of snapshots, so only a
/// server whose ticks run away from the playback point reaches it.
const MAX_POSES: usize = 64;

/// The latest poses of one sub-level, in order of their server tick.
#[derive(Clone, Debug, Default)]
pub struct SnapshotBuffer {
    poses: VecDeque<(i32, Pose)>,
    stopped: bool,
}

impl SnapshotBuffer {
    /// Adds the pose at a server tick, wherever it belongs. A tick that is already there keeps its
    /// first pose. Movement goes on.
    pub fn insert(&mut self, tick: i32, pose: Pose) {
        self.stopped = false;
        if let Err(index) = self.poses.binary_search_by_key(&tick, |(tick, _)| *tick) {
            self.poses.insert(index, (tick, pose));
            self.trim();
        }
    }

    fn trim(&mut self) {
        let excess = self.poses.len().saturating_sub(MAX_POSES);
        self.poses.drain(..excess);
    }

    /// The sub-level came to rest: do not extend its movement past the last pose.
    pub fn stop(&mut self) {
        self.stopped = true;
    }

    /// Gives a sub-level that broke off `parent` a past: where it was as a part of `parent`.
    ///
    /// `pose` is its pose in the plot space of `parent`. Without this it would stand still until
    /// playback reaches its first own pose.
    pub fn split_from(&mut self, parent: &Self, pose: &Pose) {
        let first = self.poses.front().map_or(i32::MAX, |(tick, _)| *tick);
        let past = parent.poses.iter().filter(|(tick, _)| *tick < first);
        let past: Vec<_> = past
            .map(|(tick, parent)| {
                let pose = Pose {
                    position: parent.point_to_world(pose.position),
                    orientation: parent.orientation,
                    rotation_point: pose.rotation_point,
                };
                (*tick, pose)
            })
            .collect();
        for entry in past.into_iter().rev() {
            self.poses.push_front(entry);
        }
        self.trim();
    }

    /// Drops the poses that are too old to matter at this playback point.
    pub fn forget_before(&mut self, playback_tick: f64) {
        // Whole ticks, as the Java's cast to `int` has it.
        let oldest = (playback_tick - KEPT_TICKS).trunc();
        while self
            .poses
            .front()
            .is_some_and(|(tick, _)| f64::from(*tick) < oldest)
        {
            self.poses.pop_front();
        }
    }

    /// The pose at a playback point, or `None` when there are no poses.
    ///
    /// Before the first pose, that is the first. After the last, the movement between the last two
    /// goes on for up to a tick, unless the sub-level has stopped.
    pub fn sample(&self, playback_tick: f64) -> Option<Pose> {
        let after = self
            .poses
            .partition_point(|(tick, _)| f64::from(*tick) <= playback_tick);
        let Some(before) = after.checked_sub(1) else {
            return self.poses.front().map(|(_, pose)| *pose);
        };
        let (tick, pose) = self.poses.get(before)?;
        if let Some((next_tick, next)) = self.poses.get(after) {
            let passed = playback_tick - f64::from(*tick);
            return Some(pose.lerp(next, passed / ticks_between(*tick, *next_tick)));
        }
        let previous = before.checked_sub(1).and_then(|at| self.poses.get(at));
        match previous {
            Some((previous_tick, previous)) if !self.stopped => {
                let passed = (playback_tick - f64::from(*tick)).min(MAX_EXTENSION);
                let extension = passed / ticks_between(*previous_tick, *tick);
                Some(previous.lerp(pose, 1.0 + extension))
            }
            _ => Some(*pose),
        }
    }
}

fn ticks_between(earlier: i32, later: i32) -> f64 {
    f64::from(later) - f64::from(earlier)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64) -> Pose {
        Pose {
            position: [x, 0.0, 0.0],
            ..Pose::IDENTITY
        }
    }

    fn buffer(poses: &[(i32, f64)]) -> SnapshotBuffer {
        let mut buffer = SnapshotBuffer::default();
        for (tick, x) in poses {
            buffer.insert(*tick, at(*x));
        }
        buffer
    }

    #[track_caller]
    fn assert_x(buffer: &SnapshotBuffer, playback_tick: f64, x: f64) {
        let actual = buffer.sample(playback_tick).unwrap().position[0];
        assert!((actual - x).abs() < 1e-9, "{actual} is not {x}");
    }

    #[test]
    fn an_empty_buffer_has_no_pose() {
        assert_eq!(SnapshotBuffer::default().sample(3.0), None);
    }

    #[test]
    fn a_point_between_two_poses_is_interpolated() {
        let buffer = buffer(&[(10, 0.0), (12, 8.0), (13, 9.0)]);
        assert_x(&buffer, 10.0, 0.0);
        assert_x(&buffer, 10.5, 2.0);
        assert_x(&buffer, 12.0, 8.0);
        assert_x(&buffer, 12.5, 8.5);
        assert_x(&buffer, 13.0, 9.0);
    }

    #[test]
    fn a_point_before_the_first_pose_gets_the_first() {
        assert_x(&buffer(&[(10, 1.0), (11, 2.0)]), 3.0, 1.0);
    }

    #[test]
    fn poses_out_of_order_are_put_in_order() {
        let buffer = buffer(&[(12, 8.0), (10, 0.0), (11, 1.0)]);
        assert_x(&buffer, 10.5, 0.5);
        assert_x(&buffer, 11.5, 4.5);
    }

    #[test]
    fn a_second_pose_for_a_tick_is_ignored() {
        let buffer = buffer(&[(10, 0.0), (11, 1.0), (11, 50.0), (10, 50.0)]);
        assert_x(&buffer, 10.0, 0.0);
        assert_x(&buffer, 11.0, 1.0);
    }

    #[test]
    fn movement_goes_on_for_one_tick_past_the_last_pose() {
        // Two blocks in two ticks, so a block a tick.
        let buffer = buffer(&[(10, 0.0), (12, 2.0)]);
        assert_x(&buffer, 12.5, 2.5);
        assert_x(&buffer, 13.0, 3.0);
        assert_x(&buffer, 40.0, 3.0);
    }

    #[test]
    fn one_pose_does_not_move() {
        assert_x(&buffer(&[(10, 4.0)]), 10.5, 4.0);
    }

    #[test]
    fn a_stopped_sub_level_rests_until_the_next_snapshot() {
        let mut buffer = buffer(&[(10, 0.0), (11, 1.0)]);
        buffer.stop();
        assert_x(&buffer, 10.5, 0.5);
        assert_x(&buffer, 11.5, 1.0);
        buffer.insert(12, at(2.0));
        assert_x(&buffer, 12.5, 2.5);
    }

    #[test]
    fn poses_over_six_ticks_old_are_forgotten() {
        let mut buffer = buffer(&[(10, 0.0), (11, 1.0), (12, 2.0)]);
        // 17.9 - 6 is 11.9, which counts as 11.
        buffer.forget_before(17.9);
        assert_x(&buffer, 0.0, 1.0);
        buffer.forget_before(18.0);
        assert_x(&buffer, 0.0, 2.0);
        buffer.forget_before(100.0);
        assert_eq!(buffer.sample(100.0), None);
    }

    #[test]
    fn a_split_sub_level_moves_with_its_parent_before_the_split() {
        let quarter_y = [0.0, 1.0, 0.0, 1.0];
        let mut parent = SnapshotBuffer::default();
        for tick in 8..12 {
            let pose = Pose {
                position: [f64::from(tick), 0.0, 0.0],
                orientation: quarter_y,
                rotation_point: [100.0, 0.0, 0.0],
            };
            parent.insert(tick, pose);
        }
        let mut child = buffer(&[(10, 50.0), (11, 51.0)]);
        let in_parent = Pose {
            position: [102.0, 0.0, 0.0],
            orientation: [0.0, 0.0, 0.0, 1.0],
            rotation_point: [7.0, 7.0, 7.0],
        };
        child.split_from(&parent, &in_parent);
        // Two blocks along the parent's x, which the quarter turn makes -z.
        let past = child.sample(8.0).unwrap();
        let expected = [8.0, 0.0, -2.0];
        for (actual, expected) in past.position.iter().zip(expected) {
            assert!((actual - expected).abs() < 1e-9, "{past:?}");
        }
        // It is turned like its parent: a quarter turn about y has equal y and w.
        let [x, y, z, w] = past.orientation;
        assert!(y > 0.7 && (y - w).abs() < 1e-12 && [x, z] == [0.0; 2]);
        assert_eq!(past.rotation_point, [7.0; 3]);
        // Its own poses are not replaced.
        assert_x(&child, 10.0, 50.0);
        assert_x(&child, 11.0, 51.0);
    }

    #[test]
    fn a_server_cannot_fill_the_memory() {
        let mut buffer = SnapshotBuffer::default();
        for tick in 0..1000 {
            buffer.insert(tick, at(0.0));
        }
        assert_eq!(buffer.poses.len(), MAX_POSES);
    }

    #[test]
    fn ticks_at_both_ends_of_the_range_do_not_overflow() {
        let buffer = buffer(&[(i32::MIN, 0.0), (i32::MAX, 1.0)]);
        assert_x(&buffer, -0.5, 0.5);
    }
}
