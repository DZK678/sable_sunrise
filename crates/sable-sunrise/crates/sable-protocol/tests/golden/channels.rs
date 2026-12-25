//! `network/tcp/SableTCPPackets.java`.

use sable_protocol::channel::{self, Flow};
use std::collections::HashSet;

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
