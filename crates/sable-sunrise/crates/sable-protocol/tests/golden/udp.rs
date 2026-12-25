//! Datagrams. `SableUDPPacketEncoder.encode` writes the ordinal in `SableUDPPacketType` as a byte,
//! then the packet.

use sable_protocol::packet::{Clientbound, Snapshot, SnapshotInfo};
use sable_protocol::udp::{FromServer, ToServer};
use sable_protocol::{DecodeError, Uuid};

/// Checks the vector, then that it fails when cut anywhere and with a byte too many.
#[track_caller]
fn check(datagram: &[u8], expected: FromServer) {
    assert_eq!(FromServer::decode(datagram), Ok(expected));
    for end in 0..datagram.len() {
        let cut = FromServer::decode(&datagram[..end]);
        assert_eq!(cut, Err(DecodeError::UnexpectedEnd), "cut at {end}");
    }
    let longer = [datagram, &[0]].concat();
    let trailing = Err(DecodeError::TrailingBytes(1));
    assert_eq!(FromServer::decode(&longer), trailing);
}

/// `SableUDPEchoPacket`: writeUtf.
#[test]
fn ping() {
    check(b"\x00\x05Barge", FromServer::Ping("Barge".to_owned()));
}

/// The rest of the body is tested with `sable:snapshot_packet`, which is the same.
#[test]
fn snapshot() {
    let expected = Snapshot {
        game_tick: 123_456,
        entries: Vec::new(),
    };
    let expected = FromServer::State(Clientbound::Snapshot(expected));
    check(&[1, 0x00, 0x01, 0xe2, 0x40, 0], expected);
}

/// `ClientboundSableSnapshotInfoDualPacket.encode`: writeInt, writeInt, writeBoolean.
#[test]
fn snapshot_info() {
    let datagram = [
        2, // type
        0x00, 0x00, 0x00, 0x32, // msSinceLast = 50
        0x00, 0x01, 0xe2, 0x40, // gameTick = 123456
        0x00, // not stopped
    ];
    let expected = SnapshotInfo {
        ms_since_last: 50,
        game_tick: 123_456,
        stopped: false,
    };
    let expected = FromServer::State(Clientbound::SnapshotInfo(expected));
    check(&datagram, expected);
}

/// `SableUDPAuthenticationPacket`: writeUtf of `UUID.toString`.
#[test]
fn authentication() {
    let token = Uuid(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210);
    let expected = b"\x03\x2401234567-89ab-cdef-fedc-ba9876543210";
    assert_eq!(ToServer::Authentication(token).encode(), expected);
    // `UUID.fromString` also needs the zeros in front.
    let expected = b"\x03\x2400000000-0000-0000-0000-000000000007";
    assert_eq!(ToServer::Authentication(Uuid(7)).encode(), expected);
}

/// `SableUDPClientboundKeepAlivePacket` and `SableUDPServerboundAlivePacket` write nothing.
#[test]
fn keep_alive_and_alive() {
    check(&[4], FromServer::KeepAlive);
    assert_eq!(ToServer::Alive.encode(), [5]);
}

#[test]
fn other_types_do_not_come_from_the_server() {
    for kind in [3, 5, 6, 0xff] {
        let refused = Err(DecodeError::BadType(kind));
        assert_eq!(FromServer::decode(&[kind]), refused);
    }
}
