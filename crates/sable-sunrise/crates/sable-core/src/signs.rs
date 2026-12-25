//! Where the writing on signs goes, and in which colours.
//!
//! Sable lets the game draw signs, so these are the numbers of the game itself.

use crate::pose::Pose;
use crate::vec3::{Vec3, add, scale};

/// How close the camera must be to see the outline of glowing text, in blocks.
pub const OUTLINE_DISTANCE: f64 = 16.0;
/// How close the camera must be to see any text, in blocks.
pub const TEXT_DISTANCE: f64 = 64.0;

/// The names of the dyes and the colours that text gets from them.
const DYES: [(&str, u32); 16] = [
    ("white", 0xFF_FFFF),
    ("orange", 0xFF_681F),
    ("magenta", 0xFF_00FF),
    ("light_blue", 0x9A_C0CD),
    ("yellow", 0xFF_FF00),
    ("lime", 0xBF_FF00),
    ("pink", 0xFF_69B4),
    ("gray", 0x80_8080),
    ("light_gray", 0xD3_D3D3),
    ("cyan", 0x00_FFFF),
    ("purple", 0xA0_20F0),
    ("blue", 0x00_00FF),
    ("brown", 0x8B_4513),
    ("green", 0x00_FF00),
    ("red", 0xFF_0000),
    ("black", 0x00_0000),
];

/// How a sign stands in its block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SignBoard {
    hanging: bool,
    /// On the side of a block, which moves only signs that do not hang.
    wall: bool,
    /// How far it is turned from facing south, clockwise from above.
    degrees: f64,
}

impl SignBoard {
    /// Reads the properties of the sign's block state. `None` if it has none that turn it.
    pub fn of<'a>(hanging: bool, property: impl Fn(&str) -> Option<&'a str>) -> Option<Self> {
        let rotation = property("rotation").and_then(|it| it.parse::<u8>().ok());
        let degrees = match (rotation, property("facing")) {
            (Some(rotation), _) => f64::from(rotation) * 22.5,
            (_, Some("south")) => 0.0,
            (_, Some("west")) => 90.0,
            (_, Some("north")) => 180.0,
            (_, Some("east")) => 270.0,
            _ => return None,
        };
        Some(Self {
            hanging,
            wall: rotation.is_none(),
            degrees,
        })
    }

    /// Where the text on the front or the back is in the world, if the sign is in this block.
    pub fn text_place(&self, front: bool, block: [i32; 3], pose: &Pose) -> TextPlace {
        let (sin, cos) = self.degrees.to_radians().sin_cos();
        let ahead = [-sin, 0.0, cos];
        let side = if front { 1.0 } else { -1.0 };
        let out = scale(ahead, side);
        let right = scale([cos, 0.0, sin], side);
        let (height, back, before, size) = match (self.hanging, self.wall) {
            (true, _) => (0.305, 0.0, 0.073, 0.014_062_5),
            (_, true) => (0.5 - 0.3125 + 1.0 / 3.0, 0.4375, 0.7 / 15.0, 1.0 / 96.0),
            (_, false) => (0.5 + 1.0 / 3.0, 0.0, 0.7 / 15.0, 1.0 / 96.0),
        };
        let middle = add([0.5, height, 0.5], scale(ahead, -back));
        let middle = add(middle, scale(out, before));
        let [x, y, z] = [right, [0.0, -1.0, 0.0], out].map(|axis| {
            let axis = pose.direction_to_world(scale(axis, size));
            axis.map(|part| part as f32)
        });
        TextPlace {
            origin: pose.point_to_world(add(block.map(f64::from), middle)),
            transform: [
                x[0], y[0], z[0], 0.0, //
                x[1], y[1], z[1], 0.0, //
                x[2], y[2], z[2], 0.0,
            ],
        }
    }

    /// Where a line starts, in pixels of the font from the middle of the text.
    pub fn line_start(&self, line: u8, width: f32) -> [f32; 2] {
        let height = if self.hanging { 9.0 } else { 10.0 };
        [
            -(width.ceil() / 2.0).trunc(),
            (f32::from(line) - 2.0) * height,
        ]
    }
}

/// Where the text of one side of a sign is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextPlace {
    /// The middle of the text in the world.
    pub origin: Vec3,
    /// From pixels of the font, with y down, to blocks: the top three rows, row by row.
    pub transform: [f32; 12],
}

/// The colours of one side of a sign, `0xAARRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink {
    /// The colour of the letters.
    pub text: u32,
    /// The colour around them.
    pub outline: Option<u32>,
}

impl Ink {
    /// The colours that a dye gives. `near` says that the camera is within `OUTLINE_DISTANCE`.
    pub fn of(dye: &str, glowing: bool, near: bool) -> Self {
        let dye = DYES.into_iter().find(|(name, _)| *name == dye);
        let color = dye.map_or(0, |(_, color)| color);
        let part = |shift: u32| {
            let part = ((color >> shift) & 0xFF) as f32 * 0.4;
            (part as u32) << shift
        };
        let dark = if color == 0 && glowing {
            0xFFF0_EBCC
        } else {
            0xFF00_0000 | part(16) | part(8) | part(0)
        };
        if glowing {
            Self {
                text: 0xFF00_0000 | color,
                // One could not read black text without it.
                outline: (near || color == 0).then_some(dark),
            }
        } else {
            Self {
                text: dark,
                outline: None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(hanging: bool, name: &str, value: &'static str) -> SignBoard {
        SignBoard::of(hanging, |it| (it == name).then_some(value)).unwrap()
    }

    /// Where a pixel of the font is in the world.
    fn pixel(place: &TextPlace, x: f64, y: f64) -> Vec3 {
        let row = |row: usize| {
            let [a, b] = [place.transform[4 * row], place.transform[4 * row + 1]];
            place.origin[row] + f64::from(a) * x + f64::from(b) * y
        };
        [row(0), row(1), row(2)]
    }

    fn assert_near(a: Vec3, b: Vec3) {
        let near = a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
        assert!(near, "{a:?} is not {b:?}");
    }

    #[test]
    fn a_wall_sign_has_its_text_just_before_the_wall() {
        // The text reads from left to right for who looks at the front: to the east on a sign that
        // faces south, to the north on one that faces east.
        let south = board(false, "facing", "south").text_place(true, [0, 0, 0], &Pose::IDENTITY);
        assert_near(south.origin, [0.5, 0.520_833, 0.109_167]);
        assert_near(pixel(&south, 48.0, 0.0), [1.0, 0.520_833, 0.109_167]);
        assert_near(pixel(&south, 0.0, 9.6), [0.5, 0.420_833, 0.109_167]);

        let east = board(false, "facing", "east").text_place(true, [0, 0, 0], &Pose::IDENTITY);
        assert_near(east.origin, [0.109_167, 0.520_833, 0.5]);
        assert_near(pixel(&east, 48.0, 0.0), [0.109_167, 0.520_833, 0.0]);
    }

    #[test]
    fn the_back_reads_the_other_way() {
        let sign = board(false, "rotation", "0");
        let place = |front| sign.text_place(front, [0, 0, 0], &Pose::IDENTITY);
        let [front, back] = [place(true), place(false)];
        assert_near(front.origin, [0.5, 0.833_333, 0.546_667]);
        assert_near(back.origin, [0.5, 0.833_333, 0.453_333]);
        assert_near(pixel(&front, 48.0, 0.0), [1.0, 0.833_333, 0.546_667]);
        assert_near(pixel(&back, 48.0, 0.0), [0.0, 0.833_333, 0.453_333]);
    }

    #[test]
    fn hanging_signs_have_larger_text_further_down() {
        // Rotation 4 is west.
        for sign in [board(true, "rotation", "4"), board(true, "facing", "west")] {
            let place = sign.text_place(true, [0, 0, 0], &Pose::IDENTITY);
            assert_near(place.origin, [0.427, 0.305, 0.5]);
            assert_near(pixel(&place, 32.0, 0.0), [0.427, 0.305, 0.95]);
        }
    }

    #[test]
    fn text_moves_with_its_sub_level() {
        // A quarter turn to the left, seen from above, turns south into east.
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let pose = Pose {
            position: [100.0, 64.0, 0.0],
            orientation: [0.0, half, 0.0, half],
            rotation_point: [20_480_000.5, 0.0, 20_480_000.5],
        };
        let sign = board(false, "facing", "south");
        let place = sign.text_place(true, [20_480_000, 0, 20_480_000], &pose);
        assert_near(place.origin, [99.609_167, 64.520_833, 0.0]);
        assert_near(pixel(&place, 48.0, 0.0), [99.609_167, 64.520_833, -0.5]);
    }

    #[test]
    fn a_block_that_does_not_turn_is_no_sign() {
        assert_eq!(SignBoard::of(false, |_| None), None);
        assert_eq!(SignBoard::of(false, |_| Some("up")), None);
    }

    #[test]
    fn lines_are_centred() {
        let sign = board(false, "rotation", "0");
        assert_eq!(sign.line_start(0, 40.2), [-20.0, -20.0]);
        assert_eq!(sign.line_start(3, 0.0), [0.0, 10.0]);
        let hanging = board(true, "rotation", "0");
        assert_eq!(hanging.line_start(0, 10.0), [-5.0, -18.0]);
    }

    #[test]
    fn glowing_text_is_bright_with_a_dark_edge() {
        let ink = |text, outline| Ink { text, outline };
        assert_eq!(Ink::of("red", false, true), ink(0xFF66_0000, None));
        assert_eq!(
            Ink::of("red", true, true),
            ink(0xFFFF_0000, Some(0xFF66_0000))
        );
        assert_eq!(Ink::of("red", true, false), ink(0xFFFF_0000, None));
        // Black glows in a light edge, from any distance.
        assert_eq!(
            Ink::of("black", true, false),
            ink(0xFF00_0000, Some(0xFFF0_EBCC))
        );
        assert_eq!(Ink::of("no_dye", false, true), ink(0xFF00_0000, None));
    }
}
