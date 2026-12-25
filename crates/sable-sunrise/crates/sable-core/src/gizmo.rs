//! The gizmo that moves sub-levels: three arrows at each of them, to drag with the mouse.
//!
//! Java: `debug/SableClientGizmoHandler.java` and `debug/GizmoScreen.java`.

use crate::raycast::{Corners, enter_box};
use crate::sublevel::Uuid;
use crate::vec3::{Vec3, add, length, scale};

/// Half the size of the box at the centre.
const CENTRE: f64 = 0.1;
/// Half the thickness of an arrow.
const THICKNESS: f64 = 0.04;
/// Where along its axis an arrow starts, and where it ends.
const ARROW: [f64; 2] = [0.125, 2.125];
/// How far beside an arrow the mouse can be.
const MARGIN: f64 = 0.1;
/// How far away the mouse can take hold of something, and how far it can drag it.
const REACH: f64 = 100.0;

/// An arrow of a sub-level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handle {
    /// The sub-level.
    pub id: Uuid,
    /// 0, 1 or 2 for x, y or z. The arrows follow the world and not the sub-level.
    pub axis: usize,
}

/// The box at the centre of a gizmo, from there.
pub const fn centre() -> Corners {
    [[-CENTRE; 3], [CENTRE; 3]]
}

/// The box of an arrow, from the centre of the gizmo.
pub fn arrow(axis: usize) -> Corners {
    let mut arrow = [[-THICKNESS; 3], [THICKNESS; 3]];
    for (corner, along) in arrow.iter_mut().zip(ARROW) {
        corner[axis] += along;
    }
    arrow
}

/// The six sides of a box, each as its corners in order.
pub fn sides(ends: Corners) -> [[Vec3; 4]; 6] {
    std::array::from_fn(|side| {
        let (end, a) = (side % 2, side / 2);
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        [[0, 0], [0, 1], [1, 1], [1, 0]].map(|[i, j]| {
            let mut corner = [0.0; 3];
            (corner[a], corner[b], corner[c]) = (ends[end][a], ends[i][b], ends[j][c]);
            corner
        })
    })
}

/// The direction that a point on the screen shows, with a length of 1.
///
/// `mouse` goes from -1 at the left and the top to 1 at the right and the bottom. `focus` is how
/// much the projection stretches the width and the height. `camera` is where the camera has its
/// front, its left and its top.
pub fn direction_at(mouse: [f64; 2], focus: [f64; 2], camera: [Vec3; 3]) -> Vec3 {
    let [front, left, top] = camera;
    let aside = add(
        scale(left, -mouse[0] / focus[0]),
        scale(top, -mouse[1] / focus[1]),
    );
    let direction = add(front, aside);
    scale(direction, 1.0 / length(direction))
}

/// The nearest arrow that the mouse points at. `centres` has every sub-level and where it is.
pub fn pick(
    eye: Vec3,
    direction: Vec3,
    centres: impl IntoIterator<Item = (Uuid, Vec3)>,
) -> Option<Handle> {
    let to = add(eye, scale(direction, REACH));
    let mut nearest: Option<(f64, Handle)> = None;
    for (id, centre) in centres {
        for axis in 0..3 {
            let [min, max] = arrow(axis);
            let min = add(centre, min.map(|side| side - MARGIN));
            let max = add(centre, max.map(|side| side + MARGIN));
            if let Some(part) = enter_box(eye, to, [min, max])
                && nearest.is_none_or(|(nearest, _)| part < nearest)
            {
                nearest = Some((part, Handle { id, axis }));
            }
        }
    }
    nearest.map(|(_, handle)| handle)
}

/// Where a sub-level at `centre` goes when the mouse drags it along an axis. `None` if the mouse
/// points nowhere near.
pub fn drag(eye: Vec3, direction: Vec3, centre: Vec3, axis: usize) -> Option<Vec3> {
    // The mouse moves on a plane that has the axis in it.
    let across = (axis + 1) % 3;
    let away = (centre[across] - eye[across]) / direction[across];
    // Along the plane it is not a number, or endless.
    if !(0.0..=REACH).contains(&away) {
        return None;
    }
    let mut to = centre;
    to[axis] = eye[axis] + direction[axis] * away;
    Some(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: Uuid = Uuid(1);
    const THERE: Uuid = Uuid(2);
    /// South, with east at the left.
    const CAMERA: [Vec3; 3] = [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];

    fn assert_near(actual: Vec3, expected: Vec3) {
        let far = crate::vec3::distance(actual, expected);
        assert!(far < 1e-9, "{actual:?} is not {expected:?}");
    }

    #[test]
    fn an_arrow_starts_beside_the_centre() {
        let [min, max] = arrow(1);
        assert_near(min, [-0.04, 0.085, -0.04]);
        assert_near(max, [0.04, 2.165, 0.04]);
    }

    #[test]
    fn a_box_has_six_flat_sides() {
        let ends = [[1.0, 2.0, 3.0], [4.0, 6.0, 8.0]];
        for (side, corners) in sides(ends).into_iter().enumerate() {
            let axis = side / 2;
            let at = ends[side % 2][axis];
            assert!(corners.iter().all(|corner| corner[axis] == at));
            // Neighbours differ along one axis only, or the side would cross itself.
            for i in 0..4 {
                let (one, next) = (corners[i], corners[(i + 1) % 4]);
                let different = (0..3).filter(|axis| one[*axis] != next[*axis]);
                assert_eq!(different.count(), 1);
            }
        }
    }

    #[test]
    fn the_middle_of_the_screen_is_straight_ahead() {
        assert_near(direction_at([0.0; 2], [1.0; 2], CAMERA), CAMERA[0]);
    }

    #[test]
    fn the_edges_of_the_screen_are_at_the_field_of_view() {
        // 90 degrees high, and twice as wide as high.
        let focus = [0.5, 1.0];
        let half = 0.5_f64.sqrt();
        let top = direction_at([0.0, -1.0], focus, CAMERA);
        assert_near(top, [0.0, half, half]);
        let right = direction_at([1.0, 0.0], focus, CAMERA);
        assert_near(right, scale([-2.0, 0.0, 1.0], 0.2_f64.sqrt()));
    }

    #[test]
    fn the_nearest_arrow_is_picked() {
        let centres = [(THERE, [0.0, 0.0, 9.0]), (HERE, [0.0, 0.0, 5.0])];
        let look = |eye| pick(eye, CAMERA[0], centres);
        let handle = |id, axis| Some(Handle { id, axis });
        assert_eq!(look([1.0, 0.0, 0.0]), handle(HERE, 0));
        assert_eq!(look([0.0, 1.0, 0.0]), handle(HERE, 1));
        assert_eq!(look([1.0, 0.0, 6.0]), handle(THERE, 0));
        assert_eq!(look([1.0, 0.13, 0.0]), handle(HERE, 0));
        assert_eq!(look([1.0, 0.15, 0.0]), None);
        assert_eq!(look([1.0, 0.0, -101.0]), None);
    }

    #[test]
    fn dragging_changes_one_coordinate() {
        let centre = [10.0, 20.0, 5.0];
        // From above, for x and z, whose planes are the level one and the one across x.
        let eye = [11.0, 24.0, 5.5];
        let down = scale([-0.5, -1.0, 0.25], 1.3125_f64.sqrt().recip());
        let to = drag(eye, down, centre, 0).expect("the mouse points at it");
        assert_near(to, [9.0, 20.0, 5.0]);
        let to = drag(eye, down, centre, 2).expect("the mouse points at it");
        assert_near(to, [10.0, 20.0, 6.0]);
    }

    #[test]
    fn dragging_needs_the_mouse_to_point_at_the_plane() {
        let centre = [0.0, 0.0, 5.0];
        let eye = [0.0, 2.0, 0.0];
        // Up, level, and almost level.
        for y in [0.5, 0.0, -0.01] {
            assert_eq!(drag(eye, [0.0, y, 1.0], centre, 0), None);
        }
        // In the plane it could be anywhere.
        assert_eq!(drag([0.0; 3], [0.0, 0.0, 1.0], centre, 0), None);
    }
}
