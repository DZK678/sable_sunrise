fn report_plot_position(
    sender: &mut PositionSender,
    position: [f64; 3],
    rotation: (f32, f32),
    on_ground: bool,
    collision: bool,
) -> ::core::ops::ControlFlow<Option<S>> {
    // `update` comes back here. Then there is no other position any more, and the game's own code
    // runs. So it also decides in the plot whether the player has moved.
    let place = mod_sable_sunrise::player::to_report(position);
    place.map_or(::core::ops::ControlFlow::Continue(()), |place| {
        ::core::ops::ControlFlow::Break(sender.update(place, rotation, on_ground, collision))
    })
}
