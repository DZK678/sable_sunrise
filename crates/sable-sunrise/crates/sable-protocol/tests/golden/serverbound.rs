//! Payloads to the server. Java paths are under `network/packets/tcp/`.

use sable_protocol::{Serverbound, Uuid, channel};

const VECTOR: [f64; 3] = [1.5, -2.0, 0.0];
const VECTOR_BYTES: [u8; 24] = [
    0x3f, 0xf8, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // x = 1.5
    0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // y = -2
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // z = 0
];

/// `ServerboundPunchSubLevelPacket.write`: writeBlockPos, then two `Vector3d`.
#[test]
fn punch() {
    let punch = |block| Serverbound::Punch {
        block,
        offset: VECTOR,
        direction: [0.0, 0.0, 1.5],
    };
    let zero = &VECTOR_BYTES[16..];
    let direction = [zero, zero, &VECTOR_BYTES[..8]].concat();
    for (block, packed) in [
        ([0, 0, 0], [0; 8]),
        // x and z fill 26 bits each and y 12, so this is all ones.
        ([-1, -1, -1], [0xff; 8]),
        (
            [20_480_000, -1, -5],
            [0x4e, 0x20, 0x00, 0x3f, 0xff, 0xff, 0xbf, 0xff],
        ),
    ] {
        let expected = [&packed[..], &VECTOR_BYTES, &direction].concat();
        assert_eq!(punch(block).encode(), expected);
    }
    assert_eq!(punch([0; 3]).channel(), channel::PUNCH);
}

/// `ServerboundGizmoMoveSubLevelPacket.write`: writeUUID, then a `Vector3d`.
#[test]
fn gizmo_move() {
    let id = 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210_u128;
    let gizmo_move = Serverbound::GizmoMove {
        id: Uuid(id),
        position: VECTOR,
    };
    let expected = [&id.to_be_bytes()[..], &VECTOR_BYTES].concat();
    assert_eq!(gizmo_move.encode(), expected);
    assert_eq!(gizmo_move.channel(), channel::GIZMO_MOVE);

    let packet = [&b"\x1asable:gizmo_move_sub_level"[..], &expected].concat();
    assert_eq!(gizmo_move.packet_body(), packet);
}
