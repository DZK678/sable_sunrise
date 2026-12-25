fn rain_stops_at_sub_levels(top: i32, x: i32, z: i32) -> i32 {
    mod_sable_sunrise::places::roof(x, z).map_or(top, |roof| roof.max(top))
}
