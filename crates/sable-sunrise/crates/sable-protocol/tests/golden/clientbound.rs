//! Payloads from the server. Java paths are under `network/packets/`.

use crate::wire_types::{BOUNDS_BYTES, PLOT_BYTES, POSE, POSE_BYTES, bounds, plot};
use sable_core::plot::PlotCoord;
use sable_protocol::channel::{self, Channel};
use sable_protocol::packet::{
    Clientbound, RecentlySplit, Snapshot, SnapshotEntry, SnapshotInfo, StartTracking,
};
use sable_protocol::{DecodeError, Uuid};

/// `writeUUID`: the most significant half, then the least significant.
const ID_BYTES: [u8; 16] = [
    0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, // most significant
    0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32, 0x10, // least significant
];
const ID: Uuid = Uuid(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210);

/// A `writeBoolean` of true, then `writeUtf`: a `VarInt` length and the text.
const NAME_BYTES: &[u8] = b"\x01\x05Barge";

/// Checks the vector, then that it fails when cut anywhere and with a byte too many.
#[track_caller]
fn check(channel: Channel, payload: &[u8], expected: Clientbound) {
    assert_eq!(Clientbound::decode(channel, payload), Ok(Some(expected)));
    for end in 0..payload.len() {
        let cut = Clientbound::decode(channel, &payload[..end]);
        assert_eq!(cut, Err(DecodeError::UnexpectedEnd), "cut at {end}");
    }
    let mut longer = payload.to_vec();
    longer.push(0);
    let trailing = Err(DecodeError::TrailingBytes(1));
    assert_eq!(Clientbound::decode(channel, &longer), trailing);
}

/// `tcp/ClientboundStartTrackingSubLevelPacket.write`.
#[test]
fn start_tracking() {
    // The last pose differs from the pose in its first coordinate: 2.0 instead of 100.5.
    let mut last_pose_bytes = POSE_BYTES;
    last_pose_bytes[..8].copy_from_slice(&[0x40, 0, 0, 0, 0, 0, 0, 0]);
    let mut last_pose = POSE;
    last_pose.position[0] = 2.0;

    let head = [
        &PLOT_BYTES[..],
        &ID_BYTES,
        &last_pose_bytes,
        &POSE_BYTES,
        &BOUNDS_BYTES,
    ]
    .concat();
    let game_tick = [0x00, 0x01, 0xe2, 0x40]; // 123456
    let mut expected = StartTracking {
        plot: plot(),
        id: ID,
        last_pose,
        pose: POSE,
        bounds: bounds(),
        name: Some("Barge".to_owned()),
        game_tick: 123_456,
    };
    check(
        channel::START_TRACKING,
        &[&head[..], NAME_BYTES, &game_tick].concat(),
        Clientbound::StartTracking(Box::new(expected.clone())),
    );
    expected.name = None;
    check(
        channel::START_TRACKING,
        &[&head[..], &[0], &game_tick].concat(),
        Clientbound::StartTracking(Box::new(expected)),
    );
}

/// `tcp/ClientboundFinalizeSubLevelPacket.write`, and two more that are only a plot.
#[test]
fn payloads_that_are_only_a_plot() {
    for (channel, expected) in [
        (channel::FINALIZE, Clientbound::Finalize(plot())),
        (channel::STOP_TRACKING, Clientbound::StopTracking(plot())),
        (channel::STOP_MOVING, Clientbound::StopMoving(plot())),
    ] {
        check(channel, &PLOT_BYTES, expected);
    }
}

/// `tcp/ClientboundChangeBoundsSubLevelPacket.write`.
#[test]
fn change_bounds() {
    check(
        channel::CHANGE_BOUNDS,
        &[&PLOT_BYTES[..], &BOUNDS_BYTES].concat(),
        Clientbound::ChangeBounds(plot(), bounds()),
    );
}

/// `tcp/ClientboundChangeSubLevelNamePacket.CODEC`.
#[test]
fn change_name() {
    check(
        channel::CHANGE_NAME,
        &[&ID_BYTES[..], NAME_BYTES].concat(),
        Clientbound::ChangeName(ID, Some("Barge".to_owned())),
    );
    check(
        channel::CHANGE_NAME,
        &[&ID_BYTES[..], &[0]].concat(),
        Clientbound::ChangeName(ID, None),
    );
}

/// `tcp/ClientboundRecentlySplitSubLevelPacket.CODEC`: the new sub-level comes first.
#[test]
fn recently_split() {
    let from = [&[0; 15][..], &[7]].concat();
    check(
        channel::RECENTLY_SPLIT,
        &[&ID_BYTES[..], &from[..], &POSE_BYTES].concat(),
        Clientbound::RecentlySplit(RecentlySplit {
            id: ID,
            from: Uuid(7),
            pose: POSE,
        }),
    );
}

/// `tcp/ClientboundFreezePlayerPacket.write`.
#[test]
fn freeze_player() {
    check(
        channel::FREEZE_PLAYER,
        &[&ID_BYTES[..], &POSE_BYTES[..24]].concat(),
        Clientbound::FreezePlayer(ID, POSE.position),
    );
}

/// `ClientboundSableSnapshotDualPacket.encode`: writeInt, writeVarInt, then each entry.
#[test]
fn snapshot() {
    const TICK: [u8; 4] = [0x00, 0x01, 0xe2, 0x40]; // 123456
    const VELOCITIES: [u8; 24] = [
        0x3f, 0x80, 0x00, 0x00, // linear x = 1
        0x00, 0x00, 0x00, 0x00, // linear y = 0
        0xc0, 0x00, 0x00, 0x00, // linear z = -2
        0x00, 0x00, 0x00, 0x00, // angular x = 0
        0x3f, 0x00, 0x00, 0x00, // angular y = 0.5
        0x00, 0x00, 0x00, 0x00, // angular z = 0
    ];
    let first = SnapshotEntry {
        plot: plot(),
        pose: POSE,
        linear_velocity: [1.0, 0.0, -2.0],
        angular_velocity: [0.0, 0.5, 0.0],
    };
    // The second entry is in plot (0, 0), so entries are not read from the same place twice.
    let second = SnapshotEntry {
        plot: PlotCoord::new(0, 0).unwrap(),
        ..first
    };
    let first_bytes = [&PLOT_BYTES[..], &POSE_BYTES, &VELOCITIES].concat();
    let second_bytes = [&[0; 8][..], &POSE_BYTES, &VELOCITIES].concat();

    for (bytes, entries) in [
        (vec![0], vec![]),
        ([&[1][..], &first_bytes].concat(), vec![first]),
        (
            [&[2][..], &first_bytes, &second_bytes].concat(),
            vec![first, second],
        ),
    ] {
        let payload = [&TICK[..], &bytes].concat();
        let game_tick = 123_456;
        let expected = Clientbound::Snapshot(Snapshot { game_tick, entries });
        let decoded = Clientbound::decode(channel::SNAPSHOT, &payload);
        assert_eq!(decoded, Ok(Some(expected)));
        for end in 0..payload.len() {
            assert!(Clientbound::decode(channel::SNAPSHOT, &payload[..end]).is_err());
        }
        let longer = [&payload[..], &[0]].concat();
        let trailing = Err(DecodeError::TrailingBytes(1));
        assert_eq!(Clientbound::decode(channel::SNAPSHOT, &longer), trailing);
    }
}

#[test]
fn a_snapshot_that_claims_too_many_entries_is_refused_at_the_count() {
    // The largest int, with one entry's worth of bytes after it.
    let mut payload = vec![0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0x07];
    payload.extend([0; 96]);
    let refused = Err(DecodeError::BadLength(i32::MAX));
    assert_eq!(Clientbound::decode(channel::SNAPSHOT, &payload), refused);
}

/// `ClientboundSableSnapshotInfoDualPacket.encode`: writeInt, writeInt, writeBoolean.
#[test]
fn snapshot_info() {
    let payload = [
        0x00, 0x00, 0x00, 0x32, // msSinceLast = 50
        0x00, 0x01, 0xe2, 0x40, // gameTick = 123456
        0x01, // stopped
    ];
    let expected = SnapshotInfo {
        ms_since_last: 50,
        game_tick: 123_456,
        stopped: true,
    };
    let expected = Clientbound::SnapshotInfo(expected);
    check(channel::SNAPSHOT_INFO, &payload, expected);
}

/// `tcp/ClientboundSableUDPActivationPacket.write`.
#[test]
fn udp_activation() {
    let expected = Clientbound::UdpActivation(ID);
    check(channel::UDP_ACTIVATION, &ID_BYTES, expected);
}

/// `tcp/ClientboundEnterGizmoPacket.write` writes nothing.
#[test]
fn enter_gizmo() {
    check(channel::ENTER_GIZMO, &[], Clientbound::EnterGizmo);
}

/// Only server physics reads these (DECISIONS.md, D-17).
#[test]
fn physics_settings_are_passed_over_unread() {
    for id in ["physics_property", "floating_material", "dimension_physics"] {
        let channel = channel::by_id(&format!("sable:{id}")).unwrap();
        assert_eq!(Clientbound::decode(channel, &[0xff; 9]), Ok(None));
    }
}
