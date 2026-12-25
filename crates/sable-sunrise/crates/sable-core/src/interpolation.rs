//! Poses between two known poses.
//!
//! The snapshot buffer is the next M2 interpolation task in `TODO.md`.

use crate::pose::Pose;
use crate::vec3::{Vec3, add, scale, sub};

/// Above this cosine two orientations are too close for `slerp` to divide by the sine between them.
const NEARLY_EQUAL: f64 = 1.0 - 1e-6;

impl Pose {
    /// The pose a fraction `t` of the way to `next`, with the orientation by normalised lerp.
    ///
    /// Snapshots are interpolated with this. A `t` above one extends the movement past `next`.
    pub fn lerp(&self, next: &Self, t: f64) -> Self {
        self.between(next, t, nlerp)
    }

    /// The pose a fraction `t` of the way to `next`, with the orientation turning at an even rate.
    ///
    /// Frames between two ticks are drawn with this, as in Sable's `sublevel/ClientSubLevel.java`,
    /// `renderPose`.
    pub fn slerp(&self, next: &Self, t: f64) -> Self {
        self.between(next, t, slerp)
    }

    fn between(&self, next: &Self, t: f64, turn: fn([f64; 4], [f64; 4], f64) -> [f64; 4]) -> Self {
        Self {
            position: mix(self.position, next.position, t),
            orientation: turn(unit(self.orientation), unit(next.orientation), t),
            rotation_point: mix(self.rotation_point, next.rotation_point, t),
        }
    }
}

fn mix(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    // Not `a * (1 - t) + b * t`, which would move a rotation point that stays the same.
    add(a, scale(sub(b, a), t))
}

fn dot(a: [f64; 4], b: [f64; 4]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn unit(q: [f64; 4]) -> [f64; 4] {
    let length = dot(q, q).sqrt();
    q.map(|part| part / length)
}

/// `a * by_a + b * by_b` at unit length. `q` and `-q` are the same orientation, so `b` is negated
/// when that is the shorter way round.
fn blend(a: [f64; 4], by_a: f64, b: [f64; 4], by_b: f64) -> [f64; 4] {
    let by_b = if dot(a, b) < 0.0 { -by_b } else { by_b };
    let [ax, ay, az, aw] = a.map(|part| part * by_a);
    let [bx, by, bz, bw] = b.map(|part| part * by_b);
    unit([ax + bx, ay + by, az + bz, aw + bw])
}

fn nlerp(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    blend(a, 1.0 - t, b, t)
}

fn slerp(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    let cosine = dot(a, b).abs();
    if cosine > NEARLY_EQUAL {
        return nlerp(a, b, t);
    }
    let angle = cosine.acos();
    // Both weights share a divisor of `angle.sin()`, which `blend` makes irrelevant.
    blend(a, ((1.0 - t) * angle).sin(), b, (t * angle).sin())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A turn about y by this many degrees.
    fn about_y(degrees: f64) -> [f64; 4] {
        let half = degrees.to_radians() / 2.0;
        [0.0, half.sin(), 0.0, half.cos()]
    }

    fn degrees_about_y(q: [f64; 4]) -> f64 {
        (2.0 * q[1].atan2(q[3])).to_degrees()
    }

    fn pose(x: f64, orientation: [f64; 4]) -> Pose {
        Pose {
            position: [x, 64.0, 0.0],
            orientation,
            rotation_point: [20_480_008.1, 128.0, 20_480_008.1],
        }
    }

    #[track_caller]
    fn assert_turned(pose: Pose, degrees: f64) {
        let actual = degrees_about_y(pose.orientation);
        assert!((actual - degrees).abs() < 1e-6, "{actual} is not {degrees}");
        assert!((dot(pose.orientation, pose.orientation) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn both_ends_are_the_poses_themselves() {
        let (a, b) = (pose(0.0, about_y(0.0)), pose(8.0, about_y(90.0)));
        for between in [Pose::lerp, Pose::slerp] {
            assert_eq!(between(&a, &b, 0.0).position, a.position);
            assert_eq!(between(&a, &b, 1.0).position, b.position);
            assert_turned(between(&a, &b, 0.0), 0.0);
            assert_turned(between(&a, &b, 1.0), 90.0);
        }
    }

    #[test]
    fn the_middle_is_half_way() {
        let (a, b) = (pose(0.0, about_y(0.0)), pose(8.0, about_y(90.0)));
        for between in [Pose::lerp, Pose::slerp] {
            let middle = between(&a, &b, 0.5);
            assert_eq!(middle.position, [4.0, 64.0, 0.0]);
            assert_eq!(middle.rotation_point, a.rotation_point);
            assert_turned(middle, 45.0);
        }
    }

    /// At a quarter of the way, normalised lerp lags: half its angle has the tangent
    /// `0.25 sin 45° / (0.75 + 0.25 cos 45°)`.
    #[test]
    fn only_slerp_turns_at_an_even_rate() {
        let (a, b) = (pose(0.0, about_y(0.0)), pose(8.0, about_y(90.0)));
        let sine = std::f64::consts::FRAC_1_SQRT_2;
        let lagging = 2.0 * (0.25 * sine).atan2(0.75 + 0.25 * sine).to_degrees();
        assert!(lagging < 22.0);
        assert_turned(a.lerp(&b, 0.25), lagging);
        assert_turned(a.slerp(&b, 0.25), 22.5);
    }

    #[test]
    fn opposite_signs_take_the_shorter_way() {
        let a = pose(0.0, about_y(10.0));
        let b = pose(0.0, about_y(50.0).map(|part| -part));
        assert_turned(a.lerp(&b, 0.5), 30.0);
        assert_turned(a.slerp(&b, 0.5), 30.0);
    }

    #[test]
    fn nearly_equal_orientations_do_not_divide_by_zero() {
        let a = pose(0.0, about_y(10.0));
        for degrees in [10.0, 10.0 + 1e-9, 10.01, 10.5] {
            let b = pose(0.0, about_y(degrees));
            assert_turned(a.slerp(&b, 0.5), f64::midpoint(10.0, degrees));
        }
    }

    #[test]
    fn lerp_extends_past_the_second_pose() {
        let (a, b) = (pose(0.0, about_y(0.0)), pose(8.0, about_y(1.0)));
        let beyond = a.lerp(&b, 1.5);
        assert_eq!(beyond.position, [12.0, 64.0, 0.0]);
        let actual = degrees_about_y(beyond.orientation);
        assert!((actual - 1.5).abs() < 1e-3, "{actual}");
    }

    #[test]
    fn the_length_of_a_quaternion_does_not_weigh_it() {
        let a = pose(0.0, about_y(0.0).map(|part| part * 1.01));
        let b = pose(0.0, about_y(90.0));
        assert_turned(a.lerp(&b, 0.5), 45.0);
        assert_turned(a.slerp(&b, 0.5), 45.0);
    }
}
