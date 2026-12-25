fn announce_plot_chunks(
    received: Vec<ingress::OwnedReceipt<Event>>,
    session: &Session,
) -> Vec<ingress::OwnedReceipt<Event>> {
    let connection = session.serial();
    // The message a Sunrise server sends to keep chunks outside the view, and to drop them.
    let message = |keep: &[(i32, i32)], drop: &[(i32, i32)]| {
        let body = sunrise_protocol::viewed_levels::far(keep, drop);
        let mut reader = Reader::new(&body);
        let id = reader.varint().ok()?;
        let packet = play::Clientbound::decode(id, reader.rest()).ok()?;
        // The only way to get a receipt is to receive something.
        let (sender, receiver) = event_channel();
        sender.send(Event::Packet(Box::new(packet))).ok()?;
        receiver.take_turn().pop()
    };
    let position = |packet: &play::Clientbound| match packet {
        play::Clientbound::LevelChunkWithLight(chunk) => Some((chunk.x, chunk.z)),
        _ => None,
    };

    // The full path is needed once: the module imports `ingress` through `crate::raw_payloads`, and
    // the tool keeps only the imports of the crate that a helper names.
    let mut events: Vec<crate::raw_payloads::ingress::OwnedReceipt<Event>> =
        Vec::with_capacity(received.len());
    let dropped = mod_sable_sunrise::chunks::take_dropped(connection);
    if !dropped.is_empty() {
        events.extend(message(&[], &dropped));
    }
    for receipt in received {
        let chunks = match receipt.value() {
            Event::Packet(packet) => position(packet).into_iter().collect(),
            Event::Bundle(bundle) => {
                let packets = bundle.packets.iter().filter_map(|member| match member {
                    BundleMember::Packet(packet) => position(packet),
                    _ => None,
                });
                packets.collect()
            }
            _ => Vec::new(),
        };
        let kept = mod_sable_sunrise::chunks::expect(connection, chunks);
        if !kept.is_empty() {
            events.extend(message(&kept, &[]));
        }
        events.push(receipt);
    }
    events
}
