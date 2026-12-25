fn stay_low_under_sub_levels(pose: Pose, player: i32) -> Pose {
    // The game takes the pose only where it fits among the blocks of the world.
    match (pose, mod_sable_sunrise::player::headroom(player)) {
        (Pose::Standing | Pose::Crouching, mod_sable_sunrise::player::Headroom::Crawl) => {
            Pose::Swimming
        }
        (Pose::Standing, mod_sable_sunrise::player::Headroom::Crouch) => Pose::Crouching,
        _ => pose,
    }
}
