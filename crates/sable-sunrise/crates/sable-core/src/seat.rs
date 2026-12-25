//! The view of a player who sits on something in a plot.
//!
//! They sit still on the deck, so their view turns and tilts with the sub-level. They can also see
//! it from outside. Java: `mixin/camera/`, and `mixin/camera_rotation/CameraMixin.java` of its
//! NeoForge part.

use crate::camera::look_in_seat;
use crate::plot::Bounds;
use crate::pose::Pose;
use crate::raycast::{look_angles, look_direction};
use crate::sublevel::Uuid;
use crate::vec3::{cross, distance, dot, length};

/// Degrees in one unit of the turns that the game makes for the mouse.
const TURN: f64 = 0.15;
/// Two directions that are nearer to each other than this are the same.
const SAME: f64 = 1e-3;
/// How far behind a player the game has the camera, in blocks.
const BEHIND: f64 = 4.0;
/// How far the view from outside is, in halves of the sub-level's size. Java: `CameraMixin.java` in
/// `mixin/camera/camera_zoom/`.
const NEAREST: f64 = 1.75;
/// How much farther the mouse wheel can take it. Java: the same file.
const MOST_ZOOM: f64 = 4.0;
/// The part of the way to the wanted zoom that is made in a tick. Java: the same file.
const ZOOM_EASING: f64 = 0.725;
/// The zoom for one step of the mouse wheel. Java: `ZOOM_SENSITIVITY` in `SableClientConfig.java`.
const ZOOM_STEP: f64 = 0.2;

/// How a seated player sees their sub-level from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outside {
    /// The view turns and tilts with the sub-level.
    Turning,
    /// The sub-level turns, and the view does not.
    Level,
}

/// What a seated player looks at.
#[derive(Clone, Copy, Debug)]
struct Seat {
    id: Uuid,
    pose: Pose,
    /// The yaw and pitch on the deck.
    local: [f32; 2],
    /// The yaw and pitch that the game has for the player.
    world: [f32; 2],
}

/// How far the mouse wheel has moved the view from outside away.
#[derive(Clone, Copy, Debug, Default)]
struct Zoom {
    wanted: f64,
    last: f64,
    now: f64,
}

/// The view of a player who sits on something in a plot.
#[derive(Clone, Debug, Default)]
pub struct SeatView {
    seat: Option<Seat>,
    outside: Option<Outside>,
    zoom: Zoom,
}

impl SeatView {
    /// Whether the view turns with the sub-level. `wanted` is what the player has set for the view
    /// from the seat.
    pub fn follows(&self, wanted: bool) -> bool {
        self.outside
            .map_or(wanted, |outside| outside == Outside::Turning)
    }

    /// The yaw and pitch to give the player in this frame, so that they go on looking at the same
    /// place on the deck. `seat` is their sub-level and where it is drawn, or `None` if the view
    /// does not follow one. `look` is the yaw and pitch that they have.
    pub fn frame(&mut self, seat: Option<(Uuid, Pose)>, look: [f32; 2]) -> Option<[f32; 2]> {
        let known = self.seat.take();
        let (id, pose) = seat?;
        // Anything else can turn the player too, such as the server.
        let known = known.filter(|seat| seat.id == id && is_same(seat.world, look));
        let local = known.map_or_else(|| look_in_seat(look, &pose), |seat| seat.local);
        let world = look_from_seat(local, &pose, look[0]);
        self.seat = Some(Seat {
            id,
            pose,
            local,
            world,
        });
        Some(world)
    }

    /// The game is about to turn the player by this much, which is the way of the mouse. Returns
    /// what turns them by as much on the deck.
    pub fn turn(&mut self, by: [f64; 2]) -> [f64; 2] {
        let Some(seat) = &mut self.seat else {
            return by;
        };
        let [x, y] = by.map(|way| (way * TURN) as f32);
        if !(x.is_finite() && y.is_finite()) {
            return by;
        }
        let [yaw, pitch] = seat.local;
        seat.local = [yaw + x, (pitch + y).clamp(-90.0, 90.0)];
        let before = seat.world;
        seat.world = look_from_seat(seat.local, &seat.pose, before[0]);
        [0, 1].map(|axis| f64::from(seat.world[axis] - before[axis]) / TURN)
    }

    /// The yaw, pitch and roll of the camera, for a sub-level that is drawn here. `None` if the
    /// view does not follow one.
    pub fn angles(&self, pose: &Pose) -> Option<[f32; 3]> {
        self.seat.map(|seat| tilted(seat.local, pose))
    }

    /// How the player sees the sub-level from outside, if they do.
    pub fn outside(&self) -> Option<Outside> {
        self.outside
    }

    /// The player asks for the next camera. `behind` is whether it is behind them now, and `seated`
    /// whether they sit in a plot. Returns the view from outside that is next. For `None` the game
    /// goes on to its own next one.
    pub fn cycle(&mut self, behind: bool, seated: bool) -> Option<Outside> {
        let next = match self.outside {
            _ if !behind || !seated => None,
            None => Some(Outside::Turning),
            Some(Outside::Turning) => Some(Outside::Level),
            Some(Outside::Level) => None,
        };
        if next.is_none() {
            self.go_inside();
        }
        self.outside = next;
        next
    }

    /// Ends the view from outside.
    pub fn go_inside(&mut self) {
        self.outside = None;
        self.zoom = Zoom::default();
    }

    /// The player turns the mouse wheel by this many steps, up if positive.
    pub fn scroll(&mut self, steps: i32) {
        let wanted = self.zoom.wanted - f64::from(steps) * ZOOM_STEP;
        self.zoom.wanted = wanted.clamp(0.0, MOST_ZOOM);
    }

    /// Eases the zoom by one tick.
    pub fn tick(&mut self) {
        let Zoom { wanted, now, .. } = self.zoom;
        self.zoom.last = now;
        self.zoom.now = now + (wanted - now) * ZOOM_EASING;
    }

    /// How far the view from outside is from the middle of a sub-level that fills these blocks.
    pub fn distance(&self, bounds: Bounds, partial_tick: f64) -> f64 {
        let (min, max) = (bounds.min(), bounds.max());
        let size = [0, 1, 2].map(|axis| f64::from(max[axis]) - f64::from(min[axis]));
        let Zoom { last, now, .. } = self.zoom;
        let zoom = last + (now - last) * partial_tick;
        f64::max(length(size) / 2.0, BEHIND) * (NEAREST + zoom)
    }
}

fn is_same(a: [f32; 2], b: [f32; 2]) -> bool {
    distance(look_direction(a), look_direction(b)) < SAME
}

/// The yaw and pitch in the world of who looks this way on the deck. The yaw is the one of all that
/// mean the same that is the nearest to `yaw`, because the game would show a full turn.
fn look_from_seat(local: [f32; 2], pose: &Pose, yaw: f32) -> [f32; 2] {
    let way = pose.direction_to_world(look_direction(local));
    let [turned, pitch] = look_angles(way, yaw);
    let turn = (turned - yaw + 180.0).rem_euclid(360.0) - 180.0;
    [yaw + turn, pitch]
}

/// The yaw, pitch and roll in the world of a camera that has no roll on the deck.
fn tilted([yaw, pitch]: [f32; 2], pose: &Pose) -> [f32; 3] {
    let upwards = |[yaw, pitch]: [f32; 2]| look_direction([yaw, pitch - 90.0]);
    let up = pose.direction_to_world(upwards([yaw, pitch]));
    let look = look_angles(pose.direction_to_world(look_direction([yaw, pitch])), yaw);
    // Without a roll, this is up and right for the camera.
    let upright = upwards(look);
    let right = cross(look_direction(look), upright);
    let roll = dot(up, right).atan2(dot(up, upright)).to_degrees();
    [look[0], look[1], roll as f32]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vec3::Vec3;

    const SHIP: Uuid = Uuid(1);

    /// A turn about one axis, in degrees.
    fn about(axis: usize, degrees: f64) -> Pose {
        let half = degrees.to_radians() / 2.0;
        let mut orientation = [0.0, 0.0, 0.0, half.cos()];
        orientation[axis] = half.sin();
        Pose {
            orientation,
            ..Pose::IDENTITY
        }
    }

    /// A turn about y, after a tilt about x, in degrees.
    fn turned(yaw: f64, tilt: f64) -> Pose {
        let (y, x) = (yaw.to_radians() / 2.0, tilt.to_radians() / 2.0);
        Pose {
            orientation: [
                y.cos() * x.sin(),
                y.sin() * x.cos(),
                -y.sin() * x.sin(),
                y.cos() * x.cos(),
            ],
            ..Pose::IDENTITY
        }
    }

    #[track_caller]
    fn assert_near<const N: usize>(actual: [f32; N], expected: [f32; N]) {
        let mut pairs = actual.iter().zip(expected);
        let near = pairs.all(|(a, e)| (a - e).abs() < 1e-3);
        assert!(near, "{actual:?} is not {expected:?}");
    }

    /// What the game does with a turn.
    fn apply([yaw, pitch]: [f32; 2], by: [f64; 2]) -> [f32; 2] {
        let [x, y] = by.map(|way| way as f32 * 0.15);
        [yaw + x, (pitch + y).clamp(-90.0, 90.0)]
    }

    #[test]
    fn the_camera_tilts_with_the_deck() {
        // South is z, and west is on the right there. A turn about z by 30 degrees leans up to the
        // west.
        assert_near(tilted([0.0, 0.0], &about(2, 30.0)), [0.0, 0.0, 30.0]);
        // A turn about x by 20 degrees takes the south down. To the west that is a roll.
        assert_near(tilted([0.0, 0.0], &about(0, 20.0)), [0.0, 20.0, 0.0]);
        assert_near(tilted([90.0, 0.0], &about(0, 20.0)), [90.0, 0.0, -20.0]);
        // A turn about y is only another yaw.
        assert_near(tilted([50.0, 10.0], &about(1, 30.0)), [20.0, 10.0, 0.0]);
    }

    /// Sunrise turns its camera by the roll, then the pitch, then the yaw: `rotation_with_roll` in
    /// `crates/sunrise-level/src/camera_math.rs`.
    fn seen_by([yaw, pitch, roll]: [f32; 3], way: Vec3) -> Vec3 {
        let way = about(2, f64::from(-roll)).direction_to_world(way);
        let way = about(0, f64::from(-pitch)).direction_to_world(way);
        about(1, 180.0 - f64::from(yaw)).direction_to_world(way)
    }

    #[test]
    fn the_whole_view_is_that_of_the_deck() {
        for pose in [turned(0.0, 0.0), turned(70.0, 25.0), turned(-160.0, 95.0)] {
            for look in [
                [0.0, 0.0],
                [130.0, 40.0],
                [-75.0, -85.0],
                [20.0, 90.0],
                [20.0, -90.0],
            ] {
                let [yaw, pitch] = look;
                let camera = tilted(look, &pose);
                for way in [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]] {
                    let on_deck = seen_by([yaw, pitch, 0.0], way);
                    let off = distance(seen_by(camera, way), pose.direction_to_world(on_deck));
                    assert!(off < 1e-5, "{off} for {look:?} on {pose:?}");
                }
            }
        }
    }

    #[test]
    fn who_keeps_the_mouse_still_looks_at_the_same_place_on_the_deck() {
        let mut view = SeatView::default();
        let mut look = [25.0, 10.0];
        let place = look_direction(look);
        for frame in 0..200 {
            let turn = f64::from(frame) * 7.0;
            let pose = turned(turn, 20.0 * turn.to_radians().sin());
            let before = look[0];
            look = view.frame(Some((SHIP, pose)), look).unwrap();
            let seen = pose.direction_to_local(look_direction(look));
            let off = distance(seen, place);
            assert!(off < 1e-4, "{off} in frame {frame}");
            let turned = (look[0] - before).abs();
            assert!(turned < 30.0, "{turned} in frame {frame}");
        }
    }

    #[test]
    fn the_mouse_turns_the_view_on_the_deck() {
        let pose = about(0, 40.0);
        let mut view = SeatView::default();
        let look = view.frame(Some((SHIP, pose)), [0.0, 80.0]).unwrap();
        assert_near(look, [0.0, 80.0]);
        // 20 degrees down on the deck go past the point right below.
        let look = apply(look, view.turn([0.0, 20.0 / 0.15]));
        assert_near(look_in_seat(look, &pose), [0.0, 60.0]);
        assert_eq!(look[1].round(), 80.0);
        // 30 degrees to the right are that on the deck, not in the world.
        let look = apply(look, view.turn([30.0 / 0.15, 0.0]));
        assert_near(look_in_seat(look, &pose), [30.0, 60.0]);
        // It ends at the deck below, and the yaw is not lost there.
        let look = apply(look, view.turn([0.0, 1e4]));
        let look = view.frame(Some((SHIP, pose)), look).unwrap();
        let look = apply(look, view.turn([0.0, -45.0 / 0.15]));
        assert_near(look_in_seat(look, &pose), [30.0, 45.0]);
    }

    #[test]
    fn who_is_turned_by_the_server_looks_there() {
        let pose = turned(70.0, 25.0);
        let mut view = SeatView::default();
        view.frame(Some((SHIP, pose)), [10.0, 0.0]);
        let look = view.frame(Some((SHIP, pose)), [-60.0, 30.0]).unwrap();
        assert_near(look, [-60.0, 30.0]);
    }

    #[test]
    fn who_does_not_follow_is_left_alone() {
        let mut view = SeatView::default();
        assert_eq!(view.frame(None, [10.0, 0.0]), None);
        assert_eq!(view.turn([3.0, -4.0]), [3.0, -4.0]);
        assert_eq!(view.angles(&turned(70.0, 25.0)), None);
        view.frame(Some((SHIP, turned(70.0, 25.0))), [10.0, 0.0]);
        view.frame(None, [10.0, 0.0]);
        assert_eq!(view.turn([3.0, -4.0]), [3.0, -4.0]);
    }

    #[test]
    fn a_turn_that_is_no_number_changes_nothing() {
        let pose = turned(70.0, 25.0);
        let mut view = SeatView::default();
        let look = view.frame(Some((SHIP, pose)), [10.0, 0.0]).unwrap();
        assert!(view.turn([f64::NAN, 0.0])[0].is_nan());
        assert_near(view.frame(Some((SHIP, pose)), look).unwrap(), look);
    }

    #[test]
    fn the_views_from_outside_come_after_the_one_from_behind() {
        let mut view = SeatView::default();
        assert_eq!(view.cycle(false, true), None);
        assert!(view.follows(true) && !view.follows(false));
        assert_eq!(view.cycle(true, true), Some(Outside::Turning));
        assert!(view.follows(true) && view.follows(false));
        assert_eq!(view.cycle(true, true), Some(Outside::Level));
        assert!(!view.follows(true) && !view.follows(false));
        assert_eq!(view.cycle(true, true), None);
        assert_eq!(view.outside(), None);
        // Who does not sit in a plot has none.
        assert_eq!(view.cycle(true, false), None);
    }

    #[test]
    fn the_wheel_moves_the_view_from_outside() {
        let mut view = SeatView::default();
        let small = Bounds::new([0; 3], [6, 2, 3]).unwrap();
        let large = Bounds::new([0; 3], [12, 4, 6]).unwrap();
        let assert_far = |view: &SeatView, bounds, part, expected: f64| {
            let far = view.distance(bounds, part);
            assert!((far - expected).abs() < 1e-9, "{far} is not {expected}");
        };
        // Half of the large one's size is 7 blocks. The game's 4 are the least.
        assert_far(&view, small, 1.0, 7.0);
        assert_far(&view, large, 1.0, 12.25);
        view.scroll(1);
        view.tick();
        assert_far(&view, large, 1.0, 12.25);
        view.scroll(-1);
        view.tick();
        // 0.145 halves more after this tick.
        assert_far(&view, large, 0.0, 12.25);
        assert_far(&view, large, 0.5, 12.7575);
        assert_far(&view, large, 1.0, 13.265);
        view.scroll(-1000);
        for _ in 0..50 {
            view.tick();
        }
        assert_far(&view, large, 1.0, 40.25);
        view.go_inside();
        assert_far(&view, large, 1.0, 12.25);
    }
}
