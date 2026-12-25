//! A bounds-checked cursor over one payload, in Netty's big-endian order.

use sable_core::plot::{Bounds, PlotCoord};
use sable_core::pose::Pose;
use sable_core::sublevel::Uuid;
use std::fmt;

/// `FriendlyByteBuf.readUtf()` allows this many UTF-16 units when no limit is given.
pub const DEFAULT_UTF_LIMIT: usize = 32_767;

/// Why a payload was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// The payload ended inside a field.
    UnexpectedEnd,
    /// This many bytes were left after the last field.
    TrailingBytes(usize),
    /// A `VarInt` went on after its fifth byte.
    VarIntTooLong,
    /// A string or list length is negative, over its limit, or more than the payload holds.
    BadLength(i32),
    /// A string is not UTF-8.
    BadUtf8,
    /// A coordinate is infinite or not a number, or a rotation is all zeros.
    BadNumber,
    /// The plot is not in the grid.
    OutsidePlotGrid(i64),
    /// The server does not send datagrams of this type.
    BadType(u8),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEnd => f.write_str("the payload ended inside a field"),
            Self::TrailingBytes(count) => write!(f, "{count} bytes left after the last field"),
            Self::VarIntTooLong => f.write_str("a VarInt is longer than five bytes"),
            Self::BadLength(length) => write!(f, "a length of {length} is not possible"),
            Self::BadUtf8 => f.write_str("a string is not UTF-8"),
            Self::BadNumber => f.write_str("a coordinate or rotation is not usable"),
            Self::OutsidePlotGrid(plot) => write!(f, "plot {plot:#x} is outside the grid"),
            Self::BadType(kind) => write!(f, "a datagram of type {kind} is not expected"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Reads fields from the front of a payload.
#[derive(Clone, Debug)]
pub struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    /// Starts at the payload's first byte.
    pub fn new(payload: &'a [u8]) -> Self {
        Self { rest: payload }
    }

    /// Decodes a whole payload with `read`, and refuses one with bytes left over, as the vanilla
    /// packet decoder does.
    pub fn whole<T>(
        payload: &'a [u8],
        read: impl FnOnce(&mut Self) -> Result<T, DecodeError>,
    ) -> Result<T, DecodeError> {
        let mut reader = Self::new(payload);
        let value = read(&mut reader)?;
        match reader.rest.len() {
            0 => Ok(value),
            count => Err(DecodeError::TrailingBytes(count)),
        }
    }

    /// How many bytes are left.
    pub fn len(&self) -> usize {
        self.rest.len()
    }

    /// Whether nothing is left.
    pub fn is_empty(&self) -> bool {
        self.rest.is_empty()
    }

    /// Passes over everything that is left.
    pub fn skip_rest(&mut self) {
        self.rest = &[];
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], DecodeError> {
        let (head, rest) = self
            .rest
            .split_first_chunk::<N>()
            .ok_or(DecodeError::UnexpectedEnd)?;
        self.rest = rest;
        Ok(*head)
    }

    /// `ByteBuf.readBoolean`: any byte but zero is true.
    pub fn bool(&mut self) -> Result<bool, DecodeError> {
        self.array::<1>().map(|[byte]| byte != 0)
    }

    /// `ByteBuf.readInt`.
    pub fn i32(&mut self) -> Result<i32, DecodeError> {
        self.array().map(i32::from_be_bytes)
    }

    /// `ByteBuf.readLong`.
    pub fn i64(&mut self) -> Result<i64, DecodeError> {
        self.array().map(i64::from_be_bytes)
    }

    /// `ByteBuf.readFloat`, refusing NaN and infinity.
    pub fn f32(&mut self) -> Result<f32, DecodeError> {
        let value = self.array().map(f32::from_be_bytes)?;
        if value.is_finite() {
            Ok(value)
        } else {
            Err(DecodeError::BadNumber)
        }
    }

    /// `ByteBuf.readDouble`, refusing NaN and infinity.
    pub fn f64(&mut self) -> Result<f64, DecodeError> {
        let value = self.array().map(f64::from_be_bytes)?;
        if value.is_finite() {
            Ok(value)
        } else {
            Err(DecodeError::BadNumber)
        }
    }

    /// `FriendlyByteBuf.readVarInt`: seven bits to a byte, lowest first.
    pub fn var_int(&mut self) -> Result<i32, DecodeError> {
        let mut value = 0;
        for shift in [0, 7, 14, 21, 28] {
            let [byte] = self.array()?;
            value |= i32::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(DecodeError::VarIntTooLong)
    }

    /// The length of a list whose entries take at least `entry_size` bytes. A length that cannot
    /// fit in what is left is refused, so it is safe to allocate for.
    pub fn list_length(&mut self, entry_size: usize) -> Result<usize, DecodeError> {
        let length = self.var_int()?;
        usize::try_from(length)
            .ok()
            .filter(|entries| {
                entries
                    .checked_mul(entry_size)
                    .is_some_and(|bytes| bytes <= self.rest.len())
            })
            .ok_or(DecodeError::BadLength(length))
    }

    /// `FriendlyByteBuf.readUtf(limit)`: the length in bytes, then UTF-8. The limit is in UTF-16
    /// units, as Java counts characters.
    pub fn utf(&mut self, limit: usize) -> Result<String, DecodeError> {
        let length = self.var_int()?;
        let bad_length = DecodeError::BadLength(length);
        let bytes = usize::try_from(length).map_err(|_| bad_length)?;
        // Three bytes is the most that UTF-8 needs for one UTF-16 unit.
        if bytes > limit.saturating_mul(3) {
            return Err(bad_length);
        }
        let (text, rest) = self
            .rest
            .split_at_checked(bytes)
            .ok_or(DecodeError::UnexpectedEnd)?;
        self.rest = rest;
        let text = std::str::from_utf8(text).map_err(|_| DecodeError::BadUtf8)?;
        if text.encode_utf16().count() > limit {
            return Err(bad_length);
        }
        Ok(text.to_owned())
    }

    /// A `bool`, then a value if it is true.
    pub fn optional<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<T, DecodeError>,
    ) -> Result<Option<T>, DecodeError> {
        if self.bool()? {
            read(self).map(Some)
        } else {
            Ok(None)
        }
    }

    /// `FriendlyByteBuf.readUUID`: the high half first.
    pub fn uuid(&mut self) -> Result<Uuid, DecodeError> {
        self.array().map(|bytes| Uuid(u128::from_be_bytes(bytes)))
    }

    // The rest are `util/SableBufferUtils.java`.

    /// `Vector3d`.
    pub fn vector3d(&mut self) -> Result<[f64; 3], DecodeError> {
        Ok([self.f64()?, self.f64()?, self.f64()?])
    }

    /// `Vector3f`.
    pub fn vector3f(&mut self) -> Result<[f32; 3], DecodeError> {
        Ok([self.f32()?, self.f32()?, self.f32()?])
    }

    /// `Quaterniondc`, sent as four `f32` with `w` last. All zeros is no rotation and is refused.
    pub fn quaternion(&mut self) -> Result<[f64; 4], DecodeError> {
        let parts = [self.f32()?, self.f32()?, self.f32()?, self.f32()?];
        if parts == [0.0; 4] {
            return Err(DecodeError::BadNumber);
        }
        Ok(parts.map(f64::from))
    }

    /// `Pose3dc`, without its scale.
    pub fn pose(&mut self) -> Result<Pose, DecodeError> {
        Ok(Pose {
            position: self.vector3d()?,
            orientation: self.quaternion()?,
            rotation_point: self.vector3d()?,
        })
    }

    /// `BoundingBox3ic`. `None` is a sub-level with no blocks.
    pub fn bounds(&mut self) -> Result<Option<Bounds>, DecodeError> {
        let min = [self.i32()?, self.i32()?, self.i32()?];
        let max = [self.i32()?, self.i32()?, self.i32()?];
        Ok(Bounds::new(min, max))
    }

    /// A plot's place in the grid, as `ChunkPos.asLong` packs it
    /// (`sublevel/system/SubLevelTrackingSystem.java`).
    pub fn plot(&mut self) -> Result<PlotCoord, DecodeError> {
        let packed = self.i64()?;
        PlotCoord::from_wire(packed).ok_or(DecodeError::OutsidePlotGrid(packed))
    }
}
