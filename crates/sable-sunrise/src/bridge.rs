//! The boundary with `sunrise_neoforge_bridge`.

use crate::udp;
use mod_api::{ClientHost, Identifier, ServerboundPlayPacket};
use sable_protocol::Serverbound;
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

/// Sends a payload to the server. `Err` says why it cannot.
///
/// The game knows nothing of Sable's channels, since only the bridge offers them. So this is a
/// plain `custom_payload` packet, which the bridge passes on as it is.
pub fn send(host: &mut dyn ClientHost, payload: &Serverbound) -> Result<(), String> {
    let id = Identifier::parse("minecraft:custom_payload").ok();
    let id = id.ok_or("the game does not know custom payloads")?;
    let packet = ServerboundPlayPacket::new(id, payload.packet_body());
    host.send_packet(packet)
        .map_err(|error| format!("{error:?}"))
}
