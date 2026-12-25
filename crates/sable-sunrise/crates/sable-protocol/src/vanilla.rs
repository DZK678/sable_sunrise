//! The packet of Minecraft 1.21.1 that has to be changed for Sable.

use crate::reader::{DecodeError, Reader};

/// The number of the serverbound packet Use Item On.
pub const USE_ITEM_ON: i32 = 0x38;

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
    let end = payload.len() - reader.len();
    let Some(point) = point(block) else {
        return Ok(None);
    };
    let mut changed = payload.to_vec();
    let bytes = point.into_iter().flat_map(f32::to_be_bytes);
    drop(changed.splice(start..end, bytes));
    Ok(Some(changed))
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
}
