fn particle_leaves_the_plot(particle: Particle) -> Particle {
    let Some(pose) = mod_sable_sunrise::places::pose_at(particle.position) else {
        return particle;
    };
    let mut particle = particle;
    particle.position = pose.point_to_world(particle.position);
    particle.previous = pose.point_to_world(particle.previous);
    particle.velocity = pose.direction_to_world(particle.velocity);
    particle.bb = aabb_at(particle.position, particle.bb_width, particle.bb_height);
    particle
}
