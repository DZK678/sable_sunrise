//! The flames and the smoke that blocks of sub-levels give off (DECISIONS.md, D-32).

use mod_api::{BlockState, ClientHost, HostBlockStates, ParticleKey, ParticleOptions, Registrar};
use sable_core::ambience::{EMITTERS, Emitter, Particle, Puff};
use std::collections::BTreeMap;
use std::sync::OnceLock;

const PARTICLES: [(Particle, &str); 6] = [
    (Particle::Flame, "minecraft:flame"),
    (Particle::SoulFlame, "minecraft:soul_fire_flame"),
    (Particle::Smoke, "minecraft:smoke"),
    (Particle::Redstone, "minecraft:dust"),
    (Particle::CampfireSmoke, "minecraft:campfire_cosy_smoke"),
    (Particle::SignalSmoke, "minecraft:campfire_signal_smoke"),
];

static KEYS: OnceLock<BTreeMap<Particle, ParticleKey>> = OnceLock::new();

/// Asks the game for the particles, which it allows only now.
pub fn register(registrar: &mut dyn Registrar) {
    let keys = PARTICLES.map(|(particle, id)| (particle, registrar.particle_key(id)));
    let _ = KEYS.set(keys.into());
}

/// What a block state gives off.
pub fn emitter(state: BlockState, host: &dyn ClientHost) -> Option<Emitter> {
    let is_block = |name: &&str| {
        let key = host.block_key(&format!("minecraft:{name}"));
        key == Some(state.block())
    };
    let name = EMITTERS.into_iter().find(is_block)?;
    let states = host.block_states();
    let property = |name: &str| state.property(&states, name).ok().flatten();
    Emitter::of(name, property)
}

/// Adds these particles to the world. The game leaves out those that are too many or too far.
pub fn add(host: &mut dyn ClientHost, puffs: &[Puff]) {
    let Some(keys) = KEYS.get() else {
        return;
    };
    for puff in puffs {
        let Some(key) = keys.get(&puff.particle) else {
            continue;
        };
        let options = match puff.particle {
            Particle::Redstone => ParticleOptions::dust(*key, [1.0, 0.0, 0.0], 1.0),
            _ => ParticleOptions::simple(*key),
        };
        host.add_particle(&options, puff.position, puff.velocity);
    }
}
