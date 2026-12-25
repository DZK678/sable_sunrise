//! A bounds-checked cursor over one payload, in Netty's big-endian order.

use std::fmt;

/// A `java.util.UUID`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Uuid(pub u128);

/// Why a payload was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// The payload ended inside a field.
    UnexpectedEnd,
    /// This many bytes were left after the last field.
    TrailingBytes(usize),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEnd => f.write_str("the payload ended inside a field"),
            Self::TrailingBytes(count) => write!(f, "{count} bytes left after the last field"),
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

    /// `FriendlyByteBuf.readUUID`: the high half first.
    pub fn uuid(&mut self) -> Result<Uuid, DecodeError> {
        self.array().map(|bytes| Uuid(u128::from_be_bytes(bytes)))
    }

    /// Refuses a payload with bytes left over, as the vanilla packet decoder does.
    pub fn finish(self) -> Result<(), DecodeError> {
        match self.rest.len() {
            0 => Ok(()),
            count => Err(DecodeError::TrailingBytes(count)),
        }
    }
}
