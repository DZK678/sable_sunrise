//! Every play channel Sable registers.
//!
//! Java: `network/tcp/SableTCPPackets.java`.

/// The version string Sable registers all of its channels with.
pub const VERSION: &str = "1";

/// What every Sable channel's identifier starts with.
pub const NAMESPACE: &str = "sable:";

/// Which side sends on a channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Flow {
    /// Server to client.
    Clientbound,
    /// Client to server.
    Serverbound,
}

/// One play channel. All of them are mandatory: a server refuses a client that lacks any.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Channel {
    /// The namespaced identifier.
    pub id: &'static str,
    /// Which side sends on it.
    pub flow: Flow,
}

const fn clientbound(id: &'static str) -> Channel {
    Channel {
        id,
        flow: Flow::Clientbound,
    }
}

const fn serverbound(id: &'static str) -> Channel {
    Channel {
        id,
        flow: Flow::Serverbound,
    }
}

/// `ClientboundSableSnapshotInfoDualPacket`.
pub const SNAPSHOT_INFO: Channel = clientbound("sable:snapshot_info_packet");

/// `ClientboundSableUDPActivationPacket`.
pub const UDP_ACTIVATION: Channel = clientbound("sable:udp_activation");

/// Every channel a client must offer during negotiation.
pub const ALL: [Channel; 17] = [
    clientbound("sable:snapshot_packet"),
    SNAPSHOT_INFO,
    clientbound("sable:stop_moving_sub_level"),
    clientbound("sable:change_sub_level_name"),
    clientbound("sable:start_tracking_sub_level"),
    clientbound("sable:finalize_sub_level"),
    clientbound("sable:stop_tracking_sub_level"),
    clientbound("sable:change_bounds_sublevel"),
    clientbound("sable:freeze_player"),
    clientbound("sable:physics_property"),
    clientbound("sable:floating_material"),
    clientbound("sable:dimension_physics"),
    clientbound("sable:recently_split_sub_level"),
    UDP_ACTIVATION,
    clientbound("sable:enter_gizmo_mode"),
    serverbound("sable:punch_sub_level"),
    serverbound("sable:gizmo_move_sub_level"),
];

/// The channel with this identifier, or `None` when Sable 2.0.7 has no such channel.
pub fn by_id(id: &str) -> Option<Channel> {
    ALL.into_iter().find(|channel| channel.id == id)
}
