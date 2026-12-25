//! What a sub-level does to the view of the player who rides it.
//!
//! Java: `mixin/entity/entities_turn_with_sub_levels/GameRendererMixin.java`, and the `CameraMixin`
//! in `mixin/entity/entity_sublevel_collision/` and in `mixin/camera/camera_zoom/`.

use crate::pose::Pose;
use crate::raycast::{Shapes, cast_among, look_angles, look_direction};
use crate::sublevel::{SubLevel, SubLevels, Uuid};
use crate::vec3::{Vec3, add, distance, scale, sub};

/// How far the corners of the view are from its middle, in blocks.
const VIEW_CORNER: f64 = 0.1;

/// Turns the player along with their sub-level, from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct Turning {
    last: Option<(Uuid, [f64; 4])>,
}

impl Turning {
    /// How much to add to the player's yaw in this frame, in degrees. `ridden` is their sub-level
    /// and where it is drawn.
    pub fn turn(&mut self, ridden: Option<(Uuid, Pose)>) -> f32 {
        let now = ridden.map(|(id, pose)| (id, pose.orientation));
        let last = std::mem::replace(&mut self.last, now);
        let (Some((from, before)), Some((id, now))) = (last, now) else {
            return 0.0;
        };
        if from == id {
            yaw_between(before, now) as f32
        } else {
            0.0
        }
    }
}

/// How far a turn goes about the vertical axis, as the change of yaw in degrees. It leaves a tilt
/// out.
fn yaw_between([ax, ay, az, aw]: [f64; 4], [bx, by, bz, bw]: [f64; 4]) -> f64 {
    // Two parts of the quaternion `b * a⁻¹`.
    let y = by * aw - bw * ay - bz * ax + bx * az;
    let w = bw * aw + bx * ax + by * ay + bz * az;
    // The same turn has two quaternions. This takes the one that is less than half a turn.
    let (y, w) = if w < 0.0 { (-y, -w) } else { (y, w) };
    // Yaw goes the other way round.
    -2.0 * y.atan2(w).to_degrees()
}

/// The yaw and pitch that the server has to know from a player who sits on something in a plot.
///
/// To the server they look out of the plot, and it turns that by the sub-level's pose. Java:
/// `EntityMixin.java` in `mixin/camera/camera_rotation/`.
pub fn look_in_seat(look: [f32; 2], pose: &Pose) -> [f32; 2] {
    let way = pose.direction_to_local(look_direction(look));
    look_angles(way, look[0])
}

/// How far to move the eye of a player who rides `ridden`, for a frame between two ticks.
///
/// The game moves the eye in a straight line from `before` to `now`. The sub-level turns, so it
/// carries the eye along a bend, and without this the view shakes against the deck.
///
/// `above` is how far the eye is from what they sit on, or zero for who stands. The game has the
/// eye straight above the seat, but it belongs above it on the deck. Java:
/// `EntityRidingSubLevelVehicleHelper.java` in `mixinhelpers/entity/`.
pub fn shift(ridden: &SubLevel, before: Vec3, now: Vec3, above: Vec3, partial_tick: f64) -> Vec3 {
    let between = |from: Vec3, to: Vec3| add(from, scale(sub(to, from), partial_tick));
    let on_deck = |pose: &Pose, eye: Vec3| add(pose.point_to_local(sub(eye, above)), above);
    let from = on_deck(ridden.last_pose(), before);
    let to = on_deck(ridden.pose(), now);
    let carried = ridden.render_pose(partial_tick);
    sub(
        carried.point_to_world(between(from, to)),
        between(before, now),
    )
}

/// How far the camera can go back from the eye, at most `most`, before something is in the way.
/// `hit` finds that between two points.
pub fn room_behind(
    eye: Vec3,
    way: Vec3,
    most: f64,
    hit: impl Fn(Vec3, Vec3) -> Option<Vec3>,
) -> f64 {
    let mut room = most;
    for corner in 0..8 {
        let offset = [0, 1, 2].map(|axis| {
            let far = (corner >> axis) & 1 == 1;
            if far { VIEW_CORNER } else { -VIEW_CORNER }
        });
        let from = add(eye, offset);
        let to = add(from, scale(way, room));
        if let Some(point) = hit(from, to) {
            room = room.min(distance(eye, point));
        }
    }
    room
}

/// Where a line between two points in the world first meets a sub-level other than `except`.
pub fn hit_sub_level(
    from: Vec3,
    to: Vec3,
    levels: &SubLevels,
    except: Option<Uuid>,
    partial_tick: f64,
    shapes: &impl Shapes,
) -> Option<Vec3> {
    let pose = |sub_level: &SubLevel| sub_level.render_pose(partial_tick);
    let others = levels.iter().filter(|(_, it)| Some(it.id) != except);
    let (plot, hit) = cast_among(from, to, f64::INFINITY, others, pose, shapes)?;
    Some(pose(levels.get(plot)?).point_to_world(hit.point))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plot::{Bounds, PlotCoord};
    use crate::raycast::Corners;
    use crate::vec3::length;

    const SHIP: Uuid = Uuid(1);
    /// The corner of the first plot, which the ship turns about.
    const PLOT: i32 = 20_480_000;

    /// A turn about y, after a tilt about x, in degrees.
    fn turned(yaw: f64, tilt: f64) -> Pose {
        let (y, x) = (yaw.to_radians() / 2.0, tilt.to_radians() / 2.0);
        Pose {
            position: [100.0, 70.0, -40.0],
            orientation: [
                y.cos() * x.sin(),
                y.sin() * x.cos(),
                -y.sin() * x.sin(),
                y.cos() * x.cos(),
            ],
            rotation_point: [f64::from(PLOT), 0.0, f64::from(PLOT)],
        }
    }

    #[test]
    fn the_player_goes_on_looking_at_the_same_place_on_the_deck() {
        let mut turning = Turning::default();
        let mut yaw = 25.0;
        let mut place = None;
        for frame in 0..200 {
            let pose = turned(f64::from(frame) * 7.0, 0.0);
            yaw += turning.turn(Some((SHIP, pose)));
            let seen = pose.direction_to_local(look_direction([yaw, 10.0]));
            let off = length(sub(seen, *place.get_or_insert(seen)));
            assert!(off < 1e-3, "{off} in frame {frame}");
        }
    }

    #[test]
    fn a_tilt_does_not_turn_the_player() {
        let mut turning = Turning::default();
        turning.turn(Some((SHIP, turned(0.0, 0.0))));
        assert_eq!(turning.turn(Some((SHIP, turned(0.0, 30.0)))), 0.0);
    }

    #[test]
    fn the_same_turn_written_another_way_is_no_turn() {
        let mut turning = Turning::default();
        let pose = turned(40.0, 5.0);
        turning.turn(Some((SHIP, pose)));
        let same = Pose {
            orientation: pose.orientation.map(|part| -part),
            ..pose
        };
        let turn = turning.turn(Some((SHIP, same)));
        assert!(turn.abs() < 1e-6, "{turn}");
    }

    #[test]
    fn who_changes_ships_is_not_turned_by_the_difference() {
        let mut turning = Turning::default();
        assert_eq!(turning.turn(Some((SHIP, turned(10.0, 0.0)))), 0.0);
        assert_eq!(turning.turn(Some((Uuid(2), turned(50.0, 0.0)))), 0.0);
        assert_eq!(turning.turn(None), 0.0);
        assert_eq!(turning.turn(Some((Uuid(2), turned(90.0, 0.0)))), 0.0);
    }

    #[test]
    fn the_eye_keeps_its_place_on_a_turning_deck() {
        the_eye_keeps_its_place([0.0; 3]);
    }

    #[test]
    fn who_sits_has_their_eye_above_the_seat_on_a_tilted_deck() {
        the_eye_keeps_its_place([0.0, 1.62, 0.0]);
    }

    #[track_caller]
    fn the_eye_keeps_its_place(above: Vec3) {
        let (last, now) = (turned(0.0, 0.0), turned(20.0, 3.0));
        let mut ship = SubLevel::new(SHIP, last, last, 0);
        let mut levels = SubLevels::default();
        let plot = PlotCoord::new(0, 0).unwrap();
        ship.bounds = Bounds::new([PLOT, 0, PLOT], [PLOT, 0, PLOT]);
        levels.start(plot, ship);
        levels.clock_mut().receive(50, 0, false);
        for tick in 1..4 {
            levels.move_to(plot, tick, now).unwrap();
            levels.clock_mut().receive(50, tick, false);
            levels.tick(50.0);
            let ship = levels.get(plot).unwrap();
            let place = [f64::from(PLOT) + 9.0, 2.6, f64::from(PLOT) - 4.0];
            let before = add(ship.last_pose().point_to_world(place), above);
            let after = add(ship.pose().point_to_world(place), above);
            for part in [0.0, 0.25, 0.5, 1.0] {
                let straight = add(before, scale(sub(after, before), part));
                let eye = add(straight, shift(ship, before, after, above, part));
                let seen = ship.render_pose(part).point_to_local(eye);
                assert!(length(sub(seen, add(place, above))) < 1e-6, "{seen:?}");
            }
        }
    }

    /// A wall from x = 0 to x = 1.
    struct Wall;

    impl Shapes for Wall {
        fn boxes(&self, [x, _, _]: [i32; 3]) -> Vec<Corners> {
            if x == PLOT {
                vec![[[0.0; 3], [1.0; 3]]]
            } else {
                Vec::new()
            }
        }
    }

    #[test]
    fn the_camera_stops_at_a_wall_of_a_sub_level() {
        let pose = turned(0.0, 0.0);
        let mut ship = SubLevel::new(SHIP, pose, pose, 0);
        ship.bounds = Bounds::new([PLOT, 0, PLOT - 9], [PLOT, 9, PLOT + 9]);
        let mut levels = SubLevels::default();
        levels.start(PlotCoord::new(0, 0).unwrap(), ship);
        let eye = pose.point_to_world([f64::from(PLOT) + 3.0, 4.5, f64::from(PLOT) + 0.5]);
        let room = |way: Vec3, except| {
            room_behind(eye, way, 4.0, |from, to| {
                hit_sub_level(from, to, &levels, except, 1.0, &Wall)
            })
        };
        let wall = room([-1.0, 0.0, 0.0], None);
        assert!((wall - 2.0).abs() < 0.01, "{wall}");
        assert_eq!(room([1.0, 0.0, 0.0], None), 4.0);
        // The view of a ship from outside goes through the ship itself, and stops at others.
        assert_eq!(room([-1.0, 0.0, 0.0], Some(SHIP)), 4.0);
        assert_eq!(room([-1.0, 0.0, 0.0], Some(Uuid(2))), wall);
    }

    #[test]
    fn who_sits_looks_out_of_the_plot() {
        let assert_near = |look: [f32; 2], expected: [f32; 2]| {
            let near = |axis: usize| (look[axis] - expected[axis]).abs() < 1e-3;
            assert!(near(0) && near(1), "{look:?} is not {expected:?}");
        };
        // A turn about y by 30 degrees takes 30 off the yaw.
        let look = look_in_seat([50.0, 20.0], &turned(30.0, 0.0));
        assert_near(look, [80.0, 20.0]);
        // The server turns it back into the way that the player looks.
        for look in [[10.0, 0.0], [-120.0, 45.0], [179.0, -80.0]] {
            let pose = turned(70.0, 25.0);
            let way = pose.direction_to_world(look_direction(look_in_seat(look, &pose)));
            assert!(distance(way, look_direction(look)) < 1e-5);
        }
        // Straight down has no yaw, so it stays.
        let look = look_in_seat([50.0, 90.0], &turned(0.0, 0.0));
        assert_near(look, [50.0, 90.0]);
    }
}
