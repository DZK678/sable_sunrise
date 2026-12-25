//! The types payloads share: vanilla's `FriendlyByteBuf`, and Sable's `util/SableBufferUtils.java`.

use sable_core::plot::{Bounds, PlotCoord};
use sable_core::pose::Pose;
use sable_protocol::{DecodeError, Reader, Uuid};

/// `write(ByteBuf, Pose3dc)`: position, orientation as floats with w last, rotation point.
pub const POSE_BYTES: [u8; 64] = [
    0x40, 0x59, 0x20, 0x00, 0x00, 0x00, 0x00, 0x00, // position x = 100.5
    0x40, 0x50, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // position y = 64
    0xc0, 0x34, 0x40, 0x00, 0x00, 0x00, 0x00, 0x00, // position z = -20.25
    0x3f, 0x00, 0x00, 0x00, // orientation x = 0.5
    0xbf, 0x00, 0x00, 0x00, // orientation y = -0.5
    0x3e, 0x80, 0x00, 0x00, // orientation z = 0.25
    0x3f, 0x40, 0x00, 0x00, // orientation w = 0.75
    0x41, 0x73, 0x88, 0x00, 0x80, 0x00, 0x00, 0x00, // rotation point x = 20480008
    0x40, 0x60, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // rotation point y = 128
    0x41, 0x73, 0x88, 0x08, 0x88, 0x00, 0x00, 0x00, // rotation point z = 20480136.5
];

pub const POSE: Pose = Pose {
    position: [100.5, 64.0, -20.25],
    orientation: [0.5, -0.5, 0.25, 0.75],
    rotation_point: [20_480_008.0, 128.0, 20_480_136.5],
};

/// `write(ByteBuf, BoundingBox3ic)`: the lowest corner, then the highest.
pub const BOUNDS_BYTES: [u8; 24] = [
    0x01, 0x38, 0x80, 0x00, // minX = 20480000
    0xff, 0xff, 0xff, 0xc0, // minY = -64
    0x01, 0x38, 0x80, 0x01, // minZ = 20480001
    0x01, 0x38, 0x80, 0x0f, // maxX = 20480015
    0x00, 0x00, 0x00, 0x05, // maxY = 5
    0x01, 0x38, 0x80, 0x10, // maxZ = 20480016
];

pub fn bounds() -> Option<Bounds> {
    Bounds::new([20_480_000, -64, 20_480_001], [20_480_015, 5, 20_480_016])
}

/// `ChunkPos.asLong(5, 9)`: x in the low half.
pub const PLOT_BYTES: [u8; 8] = [0x00, 0x00, 0x00, 0x09, 0x00, 0x00, 0x00, 0x05];

pub fn plot() -> PlotCoord {
    PlotCoord::new(5, 9).unwrap()
}

fn read<'a, T>(
    bytes: &'a [u8],
    field: impl FnOnce(&mut Reader<'a>) -> Result<T, DecodeError>,
) -> Result<T, DecodeError> {
    Reader::whole(bytes, field)
}

#[test]
fn numbers_are_big_endian() {
    let bytes = [0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe];
    assert_eq!(read(&bytes, Reader::i64), Ok(-2));
    assert_eq!(read(&bytes[4..], Reader::i32), Ok(-2));
    assert_eq!(read(&[0x3f, 0xc0, 0, 0], Reader::f32), Ok(1.5));
    let bytes = [0x3f, 0xf8, 0, 0, 0, 0, 0, 0];
    assert_eq!(read(&bytes, Reader::f64), Ok(1.5));
}

#[test]
fn nan_and_infinity_are_refused() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let bad = Err(DecodeError::BadNumber);
        assert_eq!(read(&value.to_be_bytes(), Reader::f64), bad);
    }
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let bad = Err(DecodeError::BadNumber);
        assert_eq!(read(&value.to_be_bytes(), Reader::f32), bad);
    }
}

/// `VarInt.read` and `VarInt.write`.
#[test]
fn var_ints_hold_seven_bits_to_a_byte() {
    for (bytes, value) in [
        (&[0x00][..], 0),
        (&[0x7f], 127),
        (&[0x80, 0x01], 128),
        (&[0xac, 0x02], 300),
        (&[0xff, 0xff, 0xff, 0xff, 0x07], i32::MAX),
        (&[0xff, 0xff, 0xff, 0xff, 0x0f], -1),
    ] {
        assert_eq!(read(bytes, Reader::var_int), Ok(value));
    }
    let bytes = [0x80, 0x80, 0x80, 0x80, 0x80, 0x01];
    let too_long = Err(DecodeError::VarIntTooLong);
    assert_eq!(read(&bytes, Reader::var_int), too_long);
    let cut = Err(DecodeError::UnexpectedEnd);
    assert_eq!(read(&[0x80], Reader::var_int), cut);
}

#[test]
fn a_list_must_fit_in_the_bytes_left() {
    fn two_bytes_each(reader: &mut Reader<'_>) -> Result<usize, DecodeError> {
        let length = reader.list_length(2)?;
        reader.i32()?;
        Ok(length)
    }
    assert_eq!(read(&[2, 0, 0, 0, 0], two_bytes_each), Ok(2));
    let bad = Err(DecodeError::BadLength(3));
    assert_eq!(read(&[3, 0, 0, 0, 0], two_bytes_each), bad);
    let minus_one = [0xff, 0xff, 0xff, 0xff, 0x0f];
    let bad = Err(DecodeError::BadLength(-1));
    assert_eq!(read(&minus_one, two_bytes_each), bad);
}

/// `Utf8.read`.
#[test]
fn strings_have_their_length_in_bytes_in_front() {
    let text = |bytes: &[u8]| read(bytes, |reader| reader.utf(4));
    assert_eq!(text(&[0]), Ok(String::new()));
    assert_eq!(text(b"\x04Ship"), Ok("Ship".to_owned()));
    // Two bytes in UTF-8, one character.
    assert_eq!(text(&[2, 0xc3, 0xa9]), Ok("\u{e9}".to_owned()));
    assert_eq!(text(b"\x04Sh"), Err(DecodeError::UnexpectedEnd));
    assert_eq!(text(&[2, 0xff, 0xfe]), Err(DecodeError::BadUtf8));
}

#[test]
fn string_limits_count_utf_16_units() {
    let text = |bytes: &[u8]| read(bytes, |reader| reader.utf(4));
    assert_eq!(text(b"\x05Ships"), Err(DecodeError::BadLength(5)));
    // Over three bytes for each unit is refused without looking at the bytes.
    assert_eq!(text(&[13]), Err(DecodeError::BadLength(13)));
    let minus_one = [0xff, 0xff, 0xff, 0xff, 0x0f];
    assert_eq!(text(&minus_one), Err(DecodeError::BadLength(-1)));
    // Three characters outside the basic plane are six units.
    let mut wide = vec![12];
    wide.extend("\u{1f6a2}\u{1f6a2}\u{1f6a2}".bytes());
    assert_eq!(text(&wide), Err(DecodeError::BadLength(12)));
}

#[test]
fn an_optional_is_a_flag_then_the_value() {
    let optional = |bytes: &[u8]| read(bytes, |reader| reader.optional(Reader::bool));
    assert_eq!(optional(&[0]), Ok(None));
    assert_eq!(optional(&[1, 0]), Ok(Some(false)));
    assert_eq!(optional(&[1]), Err(DecodeError::UnexpectedEnd));
}

#[test]
fn a_uuid_is_its_sixteen_bytes() {
    let bytes = 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210_u128;
    let uuid = Ok(Uuid(bytes));
    assert_eq!(read(&bytes.to_be_bytes(), Reader::uuid), uuid);
}

#[test]
fn vectors_are_x_then_y_then_z() {
    let position = Ok(POSE.position);
    assert_eq!(read(&POSE_BYTES[..24], Reader::vector3d), position);
    let floats = Ok([0.5, -0.5, 0.25]);
    assert_eq!(read(&POSE_BYTES[24..36], Reader::vector3f), floats);
}

#[test]
fn a_pose_has_no_scale() {
    assert_eq!(read(&POSE_BYTES, Reader::pose), Ok(POSE));
}

#[test]
fn a_pose_that_cannot_be_used_is_refused() {
    let mut nan = POSE_BYTES;
    nan[..8].copy_from_slice(&f64::NAN.to_be_bytes());
    assert_eq!(read(&nan, Reader::pose), Err(DecodeError::BadNumber));
    let mut endless = POSE_BYTES;
    endless[24..28].copy_from_slice(&f32::INFINITY.to_be_bytes());
    assert_eq!(read(&endless, Reader::pose), Err(DecodeError::BadNumber));
    let mut no_rotation = POSE_BYTES;
    no_rotation[24..40].fill(0);
    let bad = Err(DecodeError::BadNumber);
    assert_eq!(read(&no_rotation, Reader::pose), bad);
}

#[test]
fn bounds_are_two_corners() {
    assert_eq!(read(&BOUNDS_BYTES, Reader::bounds), Ok(bounds()));
    // `BoundingBox3i.EMPTY`: every minimum is the largest int, every maximum the smallest.
    let mut empty = [0x7f, 0xff, 0xff, 0xff].repeat(3);
    empty.extend([0x80, 0, 0, 0].repeat(3));
    assert_eq!(read(&empty, Reader::bounds), Ok(None));
}

#[test]
fn a_plot_outside_the_grid_is_refused() {
    assert_eq!(read(&PLOT_BYTES, Reader::plot), Ok(plot()));
    let outside = 128_i64;
    let bad = Err(DecodeError::OutsidePlotGrid(outside));
    assert_eq!(read(&outside.to_be_bytes(), Reader::plot), bad);
}
