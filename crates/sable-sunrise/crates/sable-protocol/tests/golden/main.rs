//! Byte vectors derived by hand from Sable 2.0.7's Java codecs, not captured from a server
//! (DECISIONS.md, D-05). Each test names the Java it was derived from.

mod wire_types;

use sable_protocol::channel::{self, Flow};
use sable_protocol::packet::{SnapshotInfo, UdpActivation};
use sable_protocol::{DecodeError, Reader, Uuid};
use std::collections::HashSet;

/// `ClientboundSableSnapshotInfoDualPacket.encode`: writeInt, writeInt, writeBoolean.
const SNAPSHOT_INFO: [u8; 9] = [
    0x00, 0x00, 0x00, 0x32, // msSinceLast = 50
    0x00, 0x01, 0xe2, 0x40, // gameTick = 123456
    0x01, // stopped
];

#[test]
fn snapshot_info_matches_the_java_codec() {
    assert_eq!(
        SnapshotInfo::decode(&SNAPSHOT_INFO),
        Ok(SnapshotInfo {
            ms_since_last: 50,
            game_tick: 123_456,
            stopped: true,
        })
    );
}

#[test]
fn a_payload_cut_anywhere_is_an_error() {
    for end in 0..SNAPSHOT_INFO.len() {
        assert_eq!(
            SnapshotInfo::decode(&SNAPSHOT_INFO[..end]),
            Err(DecodeError::UnexpectedEnd)
        );
    }
}

#[test]
fn bytes_after_the_last_field_are_an_error() {
    let mut payload = SNAPSHOT_INFO.to_vec();
    payload.extend([0, 0]);
    assert_eq!(
        SnapshotInfo::decode(&payload),
        Err(DecodeError::TrailingBytes(2))
    );
}

#[test]
fn any_byte_but_zero_is_true() {
    assert_eq!(Reader::new(&[0]).bool(), Ok(false));
    assert_eq!(Reader::new(&[2]).bool(), Ok(true));
}

/// `SableTCPPackets.init`: fifteen `playToClient` and two `playToServer` registrations.
#[test]
fn the_channel_table_matches_the_java_registrations() {
    let ids: HashSet<_> = channel::ALL.iter().map(|channel| channel.id).collect();
    assert_eq!(ids.len(), channel::ALL.len());
    assert!(ids.iter().all(|id| id.starts_with(channel::NAMESPACE)));
    let serverbound: Vec<_> = channel::ALL
        .iter()
        .filter(|channel| channel.flow == Flow::Serverbound)
        .map(|channel| channel.id)
        .collect();
    assert_eq!(
        serverbound,
        ["sable:punch_sub_level", "sable:gizmo_move_sub_level"]
    );
}

#[test]
fn a_channel_is_found_by_its_identifier() {
    for channel in channel::ALL {
        assert_eq!(channel::by_id(channel.id), Some(channel));
    }
    assert_eq!(channel::by_id("sable:snapshot"), None);
    assert_eq!(channel::by_id("snapshot_packet"), None);
    assert_eq!(channel::by_id(""), None);
}

/// `ClientboundSableUDPActivationPacket.write`: writeUUID, which is writeLong of the most
/// significant bits, then of the least significant.
const UDP_ACTIVATION: [u8; 16] = [
    0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, // most significant
    0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32, 0x10, // least significant
];

#[test]
fn udp_activation_matches_the_java_codec() {
    let token = Uuid(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210);
    assert_eq!(
        UdpActivation::decode(&UDP_ACTIVATION),
        Ok(UdpActivation { token })
    );
    assert_eq!(
        UdpActivation::decode(&UDP_ACTIVATION[..15]),
        Err(DecodeError::UnexpectedEnd)
    );
    assert_eq!(
        UdpActivation::decode(&[0; 17]),
        Err(DecodeError::TrailingBytes(1))
    );
}
