//! The lines around a block, and the faces that breaking cracks are drawn on.

use crate::raycast::Corners;
use crate::vec3::Vec3;

/// Coordinates closer than this are the same.
const SAME: f64 = 1e-7;
/// How far cracks are in front of the block, so that both do not fight for the same pixels.
const GAP: f64 = 1.0 / 512.0;

/// The edges of a shape made of boxes. Boxes that touch or overlap have no line between them.
pub fn edges(boxes: &[Corners]) -> Vec<Corners> {
    // The sides of the boxes cut space into cells, each of which is all inside or all outside.
    // Cell `n` of an axis is the one before line `n`.
    let lines: [Vec<f64>; 3] = std::array::from_fn(|axis| cuts(boxes, axis));
    let inside = |cell: [usize; 3]| {
        let mut middle = [0.0; 3];
        for axis in 0..3 {
            let (lines, cell) = (&lines[axis], cell[axis]);
            if cell == 0 || cell == lines.len() {
                return false;
            }
            middle[axis] = f64::midpoint(lines[cell - 1], lines[cell]);
        }
        boxes.iter().any(|[min, max]| {
            (0..3).all(|axis| min[axis] < middle[axis] && middle[axis] < max[axis])
        })
    };
    let mut edges = Vec::new();
    for axis in 0..3 {
        let (b, c) = ((axis + 1) % 3, (axis + 2) % 3);
        for i in 0..lines[b].len() {
            for j in 0..lines[c].len() {
                let point = |along: f64| {
                    let mut point = [along; 3];
                    (point[b], point[c]) = (lines[b][i], lines[c][j]);
                    point
                };
                let mut start = None;
                // The last cell is outside, so it ends every edge.
                for k in 1..=lines[axis].len() {
                    let around = [[0, 0], [0, 1], [1, 1], [1, 0]].map(|[di, dj]| {
                        let mut cell = [k; 3];
                        (cell[b], cell[c]) = (i + di, j + dj);
                        inside(cell)
                    });
                    let here = lines[axis][k - 1];
                    match (start, is_edge(around)) {
                        (None, true) => start = Some(here),
                        (Some(from), false) => {
                            edges.push([point(from), point(here)]);
                            start = None;
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    edges
}

/// Whether the surface bends where four cells meet. The cells are in order around the line.
fn is_edge(around: [bool; 4]) -> bool {
    match around.iter().filter(|inside| **inside).count() {
        1 | 3 => true,
        2 => around[0] == around[2],
        _ => false,
    }
}

/// Every coordinate where a box begins or ends.
fn cuts(boxes: &[Corners], axis: usize) -> Vec<f64> {
    let mut cuts: Vec<f64> = boxes.iter().flatten().map(|corner| corner[axis]).collect();
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < SAME);
    cuts
}

/// A face with a texture on it. The corners go top left, bottom left, bottom right, top right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TexturedFace {
    pub corners: [Vec3; 4],
    pub uv: [[f32; 2]; 4],
}

/// An axis, and whether to go up along it.
type Way = (usize, bool);

/// For each side of a box: where it looks, and which way is right and down in its texture.
const SIDES: [[Way; 3]; 6] = [
    [(0, false), (2, true), (1, false)],
    [(0, true), (2, false), (1, false)],
    [(1, false), (0, true), (2, false)],
    [(1, true), (0, true), (2, true)],
    [(2, false), (0, false), (1, false)],
    [(2, true), (0, true), (1, false)],
];

/// The faces to draw cracks on, for boxes inside a block of 1 by 1 by 1. The texture covers a whole
/// block, so a smaller box shows a part of it.
pub fn crack_faces(boxes: &[Corners]) -> Vec<TexturedFace> {
    let mut faces = Vec::with_capacity(boxes.len() * SIDES.len());
    for corners in boxes {
        for [(_, positive), right, down] in SIDES {
            let mut face = TexturedFace {
                corners: [[0.0; 3]; 4],
                uv: [[0.0; 2]; 4],
            };
            let ends = [[false, false], [false, true], [true, true], [true, false]];
            for (n, [at_right, at_bottom]) in ends.into_iter().enumerate() {
                let mut to_max = [positive; 3];
                to_max[right.0] = at_right == right.1;
                to_max[down.0] = at_bottom == down.1;
                let along = |(axis, up): Way| {
                    let at = corners[usize::from(to_max[axis])][axis];
                    (if up { at } else { 1.0 - at }) as f32
                };
                face.uv[n] = [along(right), along(down)];
                face.corners[n] = std::array::from_fn(|axis| {
                    let end = usize::from(to_max[axis]);
                    corners[end][axis] + if to_max[axis] { GAP } else { -GAP }
                });
            }
            faces.push(face);
        }
    }
    faces
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vec3::{cross, sub};

    const CUBE: Corners = [[0.0; 3], [1.0; 3]];
    const LOWER_HALF: Corners = [[0.0; 3], [1.0, 0.5, 1.0]];
    const UPPER_HALF: Corners = [[0.0, 0.5, 0.0], [1.0; 3]];

    #[test]
    fn a_box_has_twelve_edges() {
        let edges = edges(&[LOWER_HALF]);
        assert_eq!(edges.len(), 12);
        assert!(edges.contains(&[[0.0, 0.5, 1.0], [1.0, 0.5, 1.0]]));
        assert!(edges.contains(&[[1.0, 0.0, 0.0], [1.0, 0.5, 0.0]]));
    }

    #[test]
    fn boxes_that_touch_or_overlap_have_no_line_between_them() {
        let whole = edges(&[CUBE]);
        assert_eq!(edges(&[LOWER_HALF, UPPER_HALF]), whole);
        assert_eq!(edges(&[CUBE, LOWER_HALF]), whole);
    }

    #[test]
    fn stairs_have_the_edges_of_an_l() {
        let step = [[0.0, 0.5, 0.0], [1.0, 1.0, 0.5]];
        let edges = edges(&[LOWER_HALF, step]);
        assert_eq!(edges.len(), 18);
        // The inner corner is an edge too.
        assert!(edges.contains(&[[0.0, 0.5, 0.5], [1.0, 0.5, 0.5]]));
    }

    #[test]
    fn boxes_that_share_only_an_edge_draw_it_once() {
        let a = [[0.0; 3], [0.5, 0.5, 1.0]];
        let b = [[0.5, 0.5, 0.0], [1.0; 3]];
        let edges = edges(&[a, b]);
        let shared = [[0.5, 0.5, 0.0], [0.5, 0.5, 1.0]];
        assert_eq!(edges.iter().filter(|it| **it == shared).count(), 1);
        // Of the 24 edges two are that one, and four pairs go on in a straight line.
        assert_eq!(edges.len(), 19);
    }

    #[test]
    fn no_boxes_have_no_edges() {
        assert!(edges(&[]).is_empty());
        assert!(crack_faces(&[]).is_empty());
    }

    #[test]
    fn crack_faces_look_outwards_and_are_in_front_of_the_block() {
        let faces = crack_faces(&[CUBE]);
        assert_eq!(faces.len(), 6);
        for (face, [(axis, positive), ..]) in faces.iter().zip(SIDES) {
            let [top_left, bottom_left, _, top_right] = face.corners;
            let up = sub(top_left, bottom_left);
            let normal = cross(sub(top_right, top_left), up);
            for (other, length) in normal.into_iter().enumerate() {
                let outwards = if positive { length } else { -length };
                assert_eq!(outwards > 0.9, other == axis);
                assert!(other == axis || outwards.abs() < 1e-9);
            }
            let side = if positive { 1.0 + GAP } else { -GAP };
            assert!(face.corners.iter().all(|corner| corner[axis] == side));
            assert_eq!(face.uv, [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]);
        }
    }

    #[test]
    fn a_smaller_box_shows_its_part_of_the_texture() {
        let faces = crack_faces(&[LOWER_HALF]);
        // The side that looks along x: the lower half of the picture.
        assert_eq!(
            faces[1].uv,
            [[0.0, 0.5], [0.0, 1.0], [1.0, 1.0], [1.0, 0.5]]
        );
        // The top: all of it.
        assert_eq!(
            faces[3].uv,
            [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]
        );
    }
}
