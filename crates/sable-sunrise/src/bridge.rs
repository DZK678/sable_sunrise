//! The boundary with `sunrise_neoforge_bridge`.

use sable_protocol::channel::{self, Channel, Flow};
use sunrise_neoforge_bridge::api::{ChannelFlow, ChannelSpec};

/// A Sable channel as the bridge offers it to the server. No Sable channel is optional.
pub fn channel_spec(channel: Channel) -> ChannelSpec {
    let flow = match channel.flow {
        Flow::Clientbound => ChannelFlow::Clientbound,
        Flow::Serverbound => ChannelFlow::Serverbound,
    };
    ChannelSpec::new(channel.id, channel::VERSION, flow, false)
}
