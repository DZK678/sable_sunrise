//! The boundary with `sunrise_neoforge_bridge`.

use crate::udp;
use sable_protocol::channel::{self, Channel, Flow};
use std::sync::Once;
use sunrise_neoforge_bridge::api::{self, ChannelFlow, ChannelSpec, PayloadAction};

/// A Sable channel as the bridge offers it to the server. No Sable channel is optional.
pub fn channel_spec(channel: Channel) -> ChannelSpec {
    let flow = match channel.flow {
        Flow::Clientbound => ChannelFlow::Clientbound,
        Flow::Serverbound => ChannelFlow::Serverbound,
    };
    ChannelSpec::new(channel.id, channel::VERSION, flow, false)
}

/// Offers every Sable channel to NeoForge servers. Later calls do nothing.
///
/// The handler runs on the bridge's proxy thread, so it only passes the payload on. The game then
/// receives it in packet order (DECISIONS.md, D-11).
pub fn register_channels() {
    static REGISTERED: Once = Once::new();
    REGISTERED.call_once(|| {
        for channel in channel::ALL {
            api::register_play_channel(channel_spec(channel), move |session, payload, _| {
                if channel == channel::UDP_ACTIVATION {
                    udp::invited(payload, &session.server_address);
                }
                PayloadAction::PassThrough
            });
        }
    });
}
