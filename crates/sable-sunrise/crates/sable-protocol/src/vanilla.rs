//! The packets of Minecraft 1.21.1 that have to be changed for Sable.

use crate::reader::{DecodeError, Reader};

/// The number of the serverbound packet Use Item On.
pub const USE_ITEM_ON: i32 = 0x38;
/// The number of the serverbound packet Use Item.
pub const USE_ITEM: i32 = 0x39;
/// The number of the serverbound packet Move Player Rot.
pub const MOVE_PLAYER_ROT: i32 = 0x1C;

/// Puts another hit point into a Use Item On packet: `point` gives it for the block that is used,
/// from the block's lowest corner. `Ok(None)` leaves the packet as it is.
pub fn with_hit_point(
    payload: &[u8],
    point: impl FnOnce([i32; 3]) -> Option<[f32; 3]>,
) -> Result<Option<Vec<u8>>, DecodeError> {
    let mut reader = Reader::new(payload);
    let _hand = reader.var_int()?;
    let block = block_at(reader.i64()?);
    let _face = reader.var_int()?;
    let start = payload.len() - reader.len();
    let _old = reader.vector3f()?;
    Ok(point(block).map(|point| with_numbers(payload, start, point)))
}

/// Puts another yaw and pitch into a Move Player Rot packet. `Ok(None)` leaves the packet as it is.
pub fn with_rotation(
    payload: &[u8],
    rotation: impl FnOnce([f32; 2]) -> Option<[f32; 2]>,
) -> Result<Option<Vec<u8>>, DecodeError> {
    with_look(payload, Reader::new(payload), rotation)
}

/// Puts another yaw and pitch into a Use Item packet. `Ok(None)` leaves the packet as it is.
pub fn with_use_rotation(
    payload: &[u8],
    rotation: impl FnOnce([f32; 2]) -> Option<[f32; 2]>,
) -> Result<Option<Vec<u8>>, DecodeError> {
    let mut reader = Reader::new(payload);
    let _hand = reader.var_int()?;
    let _sequence = reader.var_int()?;
    with_look(payload, reader, rotation)
}

/// `reader` is at the yaw.
fn with_look(
    payload: &[u8],
    mut reader: Reader<'_>,
    rotation: impl FnOnce([f32; 2]) -> Option<[f32; 2]>,
) -> Result<Option<Vec<u8>>, DecodeError> {
    let start = payload.len() - reader.len();
    let look = [reader.f32()?, reader.f32()?];
    Ok(rotation(look).map(|look| with_numbers(payload, start, look)))
}

/// The payload with other numbers from a byte on. They have to fit in.
fn with_numbers<const N: usize>(payload: &[u8], start: usize, numbers: [f32; N]) -> Vec<u8> {
    let bytes = numbers.into_iter().flat_map(f32::to_be_bytes);
    let after = payload.iter().skip(start + 4 * N);
    let before = payload.iter().take(start);
    let before = before.copied().chain(bytes);
    before.chain(after.copied()).collect()
}

/// Java: `BlockPos.of`.
fn block_at(packed: i64) -> [i32; 3] {
    let x = packed >> 38;
    let y = packed << 52 >> 52;
    let z = packed << 26 >> 38;
    // Each has 26 bits or fewer.
    [x, y, z].map(|axis| axis as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The main hand uses the block at 20480002, 100, -5 from above. Then an old hit point, not
    /// inside the block, and the sequence number 300.
    fn payload(hit: [f32; 3]) -> Vec<u8> {
        let block: i64 = (20_480_002 << 38) | ((-5_i64 & 0x3FF_FFFF) << 12) | 100;
        let mut payload = vec![0];
        payload.extend(block.to_be_bytes());
        payload.push(1);
        payload.extend(hit.into_iter().flat_map(f32::to_be_bytes));
        payload.extend([0, 0xAC, 0x02]);
        payload
    }

    #[test]
    fn the_hit_point_changes_and_nothing_else() {
        let changed = with_hit_point(&payload([-2e7, 3.0, 5.0]), |block| {
            assert_eq!(block, [20_480_002, 100, -5]);
            Some([0.25, 1.0, 0.75])
        });
        assert_eq!(changed, Ok(Some(payload([0.25, 1.0, 0.75]))));
    }

    #[test]
    fn a_block_of_the_world_keeps_its_packet() {
        assert_eq!(with_hit_point(&payload([0.5; 3]), |_| None), Ok(None));
    }

    #[test]
    fn a_short_packet_is_an_error() {
        let payload = payload([0.5; 3]);
        for length in 0..22 {
            let changed = with_hit_point(&payload[..length], |_| Some([0.0; 3]));
            assert_eq!(changed, Err(DecodeError::UnexpectedEnd));
        }
    }

    #[test]
    fn the_rotation_changes_and_nothing_else() {
        let turn = |[yaw, pitch]: [f32; 2]| Some([yaw + 90.0, -pitch]);
        let look = |start: &[u8], look: [f32; 2], end: &[u8]| {
            let look: Vec<u8> = look.into_iter().flat_map(f32::to_be_bytes).collect();
            [start, &look, end].concat()
        };
        // It ends with whether the player is on the ground.
        let moved = with_rotation(&look(&[], [10.0, 20.0], &[1]), turn);
        assert_eq!(moved, Ok(Some(look(&[], [100.0, -20.0], &[1]))));
        // It starts with the off hand and the sequence number 300.
        let start = [1, 0xAC, 0x02];
        let used = look(&start, [10.0, 20.0], &[]);
        let turned = look(&start, [100.0, -20.0], &[]);
        assert_eq!(with_use_rotation(&used, turn), Ok(Some(turned)));
        assert_eq!(with_use_rotation(&used, |_| None), Ok(None));
        let short = with_use_rotation(&used[..10], turn);
        assert_eq!(short, Err(DecodeError::UnexpectedEnd));
    }
}
