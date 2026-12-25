//! The flames and the smoke that some blocks give off.
//!
//! The game makes them only around the player, so blocks of a sub-level need this. Java:
//! `mixin/particle/ClientLevelMixin.java`.

use crate::pose::Pose;
use crate::vec3::{Vec3, add};

/// The names of the blocks that [`Emitter::of`] knows.
pub const EMITTERS: [&str; 11] = [
    "torch",
    "wall_torch",
    "soul_torch",
    "soul_wall_torch",
    "redstone_torch",
    "redstone_wall_torch",
    "furnace",
    "blast_furnace",
    "smoker",
    "campfire",
    "soul_campfire",
];

/// How far from the camera blocks give off something, along each axis of the plot.
const RANGE: f64 = 16.0;
/// Campfires can be seen from farther away.
const CAMPFIRE_RANGE: f64 = 32.0;
/// How likely a block is to be picked in a tick: the game picks 667 of 32 × 32 × 32 blocks.
const PICKED: f64 = 667.0 / 32768.0;
/// How likely a campfire is to smoke in a tick. The game does not pick these, but asks each.
const CAMPFIRE_SMOKES: f64 = 0.11;
/// How fast its smoke rises.
const RISING: Vec3 = [0.0, 0.07, 0.0];

/// A kind of particle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Particle {
    /// The flame of a torch or a furnace.
    Flame,
    /// The blue flame of a soul torch.
    SoulFlame,
    /// A little smoke.
    Smoke,
    /// Red dust.
    Redstone,
    /// The smoke of a campfire.
    CampfireSmoke,
    /// The smoke of a campfire on a hay bale, which rises higher.
    SignalSmoke,
}

/// A particle to add to the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Puff {
    /// What it is.
    pub particle: Particle,
    /// Where it starts.
    pub position: Vec3,
    /// How it moves, in blocks a tick.
    pub velocity: Vec3,
}

/// A block that gives something off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Emitter {
    source: Source,
    /// The way it faces along x and z. Zeros for a block that stands.
    facing: [i8; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Torch(Particle),
    RedstoneTorch,
    Furnace,
    BlastFurnace,
    Smoker,
    Campfire(Particle),
}

impl Emitter {
    /// What a block of the game gives off. `name` is one of [`EMITTERS`], and `property` reads the
    /// properties of its state.
    pub fn of<'a>(name: &str, property: impl Fn(&str) -> Option<&'a str>) -> Option<Self> {
        let is = |name| property(name) == Some("true");
        let source = match name {
            "torch" | "wall_torch" => Source::Torch(Particle::Flame),
            "soul_torch" | "soul_wall_torch" => Source::Torch(Particle::SoulFlame),
            _ if !is("lit") => return None,
            "redstone_torch" | "redstone_wall_torch" => Source::RedstoneTorch,
            "furnace" => Source::Furnace,
            "blast_furnace" => Source::BlastFurnace,
            "smoker" => Source::Smoker,
            "campfire" | "soul_campfire" if is("signal_fire") => {
                Source::Campfire(Particle::SignalSmoke)
            }
            "campfire" | "soul_campfire" => Source::Campfire(Particle::CampfireSmoke),
            _ => return None,
        };
        let facing = match property("facing") {
            Some("north") => [0, -1],
            Some("south") => [0, 1],
            Some("west") => [-1, 0],
            Some("east") => [1, 0],
            _ => [0, 0],
        };
        Some(Self { source, facing })
    }

    fn range(self) -> f64 {
        match self.source {
            Source::Campfire(_) => CAMPFIRE_RANGE,
            _ => RANGE,
        }
    }

    /// Calls `add` with each particle of this tick and its place in the block.
    fn emit(self, random: &mut Random, mut add: impl FnMut(Particle, Vec3)) {
        let chance = match self.source {
            Source::Campfire(_) => CAMPFIRE_SMOKES,
            _ => PICKED,
        };
        if random.draw() >= chance {
            return;
        }
        let [east, south] = self.facing.map(f64::from);
        // The head of a torch on a wall is higher, and nearer to the wall.
        let on_wall = if self.facing == [0, 0] { 0.0 } else { 0.22 };
        let head = [0.5 - 0.27 * east, 0.7 + on_wall, 0.5 - 0.27 * south];
        match self.source {
            Source::Torch(flame) => {
                add(Particle::Smoke, head);
                add(flame, head);
            }
            Source::RedstoneTorch => {
                let place = head.map(|axis| axis + random.around(0.1));
                add(Particle::Redstone, place);
            }
            Source::Furnace | Source::BlastFurnace => {
                let blast = self.source == Source::BlastFurnace;
                let aside = random.around(0.3);
                let height = if blast { 9.0 / 16.0 } else { 6.0 / 16.0 };
                // Just in front of the opening.
                let place = |way: f64| 0.5 + if way == 0.0 { aside } else { way * 0.52 };
                let fire = [place(east), random.draw() * height, place(south)];
                add(Particle::Smoke, fire);
                if !blast {
                    add(Particle::Flame, fire);
                }
            }
            Source::Smoker => add(Particle::Smoke, [0.5, 1.1, 0.5]),
            Source::Campfire(smoke) => {
                let puffs = if random.draw() < 0.5 { 2 } else { 3 };
                for _ in 0..puffs {
                    let height = random.draw() + random.draw();
                    let [x, z] = [(); 2].map(|()| 0.5 + random.around(1.0 / 3.0));
                    add(smoke, [x, height, z]);
                }
            }
        }
    }
}

/// What the blocks of one sub-level give off in this tick, as seen in the world. `blocks` has their
/// positions in plot space.
pub fn puffs(
    blocks: impl IntoIterator<Item = ([i32; 3], Emitter)>,
    pose: &Pose,
    camera: Vec3,
    random: &mut Random,
) -> Vec<Puff> {
    let camera = pose.point_to_local(camera);
    let mut puffs = Vec::new();
    for (block, emitter) in blocks {
        let block = block.map(f64::from);
        let range = emitter.range();
        if (0..3).any(|axis| (block[axis] + 0.5 - camera[axis]).abs() > range) {
            continue;
        }
        let velocity = match emitter.source {
            Source::Campfire(_) => pose.direction_to_world(RISING),
            _ => [0.0; 3],
        };
        emitter.emit(random, |particle, place| {
            puffs.push(Puff {
                particle,
                position: pose.point_to_world(add(block, place)),
                velocity,
            });
        });
    }
    puffs
}

/// Random numbers that are good enough for smoke (SplitMix64).
#[derive(Clone, Debug, Default)]
pub struct Random(u64);

impl Random {
    /// A number from 0 to 1, but never 1.
    fn draw(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let mixed = mixed ^ (mixed >> 31);
        (mixed >> 11) as f64 / (1_u64 << 53) as f64
    }

    /// A number that is at most this far from 0.
    fn around(&mut self, most: f64) -> f64 {
        (self.draw() * 2.0 - 1.0) * most
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vec3::distance;

    const BLOCK: [i32; 3] = [20_480_000, 64, 20_480_000];
    const TICKS: usize = 20_000;

    fn emitter(name: &str, properties: &[(&str, &'static str)]) -> Option<Emitter> {
        Emitter::of(name, |wanted| {
            let found = properties.iter().find(|(name, _)| *name == wanted);
            found.map(|(_, value)| *value)
        })
    }

    /// The pose of a sub-level whose block is at the origin of the world.
    fn at_origin() -> Pose {
        Pose {
            rotation_point: BLOCK.map(f64::from),
            ..Pose::IDENTITY
        }
    }

    /// Everything that a block gives off in many ticks.
    fn watch(emitter: Emitter, pose: &Pose, camera: Vec3) -> Vec<Puff> {
        let mut random = Random::default();
        let tick = |_| puffs([(BLOCK, emitter)], pose, camera, &mut random);
        (0..TICKS).flat_map(tick).collect()
    }

    fn count(puffs: &[Puff], particle: Particle) -> usize {
        let of_kind = puffs.iter().filter(|puff| puff.particle == particle);
        of_kind.count()
    }

    #[test]
    fn every_name_gives_something_off_when_it_burns() {
        for name in EMITTERS {
            assert!(emitter(name, &[("lit", "true")]).is_some(), "{name}");
        }
        assert_eq!(emitter("furnace", &[("lit", "false")]), None);
        assert_eq!(emitter("stone", &[("lit", "true")]), None);
    }

    #[test]
    fn a_torch_burns_at_its_head_as_often_as_the_game_picks_it() {
        let torch = emitter("torch", &[]).unwrap();
        let puffs = watch(torch, &at_origin(), [0.0; 3]);
        let expected = TICKS as f64 * PICKED;
        let flames = count(&puffs, Particle::Flame);
        let off = (flames as f64 - expected).abs();
        assert!(off < expected * 0.2, "{flames}");
        assert_eq!(count(&puffs, Particle::Smoke), flames);
        for puff in puffs {
            assert!(distance(puff.position, [0.5, 0.7, 0.5]) < 1e-6);
            assert_eq!(puff.velocity, [0.0; 3]);
        }
    }

    #[test]
    fn a_wall_torch_burns_near_its_wall() {
        let torch = emitter("soul_wall_torch", &[("facing", "east")]).unwrap();
        let puffs = watch(torch, &at_origin(), [0.0; 3]);
        let flame = puffs.iter().find(|it| it.particle == Particle::SoulFlame);
        let at = flame.expect("it burns").position;
        assert!(distance(at, [0.23, 0.92, 0.5]) < 1e-6, "{at:?}");
    }

    #[test]
    fn a_furnace_burns_in_front_of_its_opening() {
        let properties = [("lit", "true"), ("facing", "north")];
        for (name, height) in [("furnace", 0.375), ("blast_furnace", 0.5625)] {
            let furnace = emitter(name, &properties).unwrap();
            let puffs = watch(furnace, &at_origin(), [0.0; 3]);
            assert!(!puffs.is_empty());
            let burns = count(&puffs, Particle::Flame) > 0;
            assert_eq!(burns, name == "furnace");
            for Puff { position, .. } in puffs {
                assert!((position[2] + 0.02).abs() < 1e-6);
                assert!((0.2..=0.8).contains(&position[0]));
                assert!((0.0..=height).contains(&position[1]));
            }
        }
    }

    #[test]
    fn the_smoke_of_a_campfire_turns_with_the_sub_level() {
        let lit = [("lit", "true"), ("signal_fire", "true")];
        let campfire = emitter("campfire", &lit).unwrap();
        // It lies on its side: up is now west.
        let half = 0.5_f64.sqrt();
        let pose = Pose {
            orientation: [0.0, 0.0, half, half],
            ..at_origin()
        };
        let puffs = watch(campfire, &pose, [30.0, 0.0, 0.0]);
        let expected = TICKS as f64 * CAMPFIRE_SMOKES * 2.5;
        let smoke = count(&puffs, Particle::SignalSmoke);
        assert!((smoke as f64 - expected).abs() < expected * 0.1, "{smoke}");
        for puff in puffs {
            assert!((-2.0..=0.0).contains(&puff.position[0]));
            assert!((puff.velocity[0] + 0.07).abs() < 1e-9);
        }
    }

    #[test]
    fn nothing_burns_far_from_the_camera() {
        let torch = emitter("torch", &[]).unwrap();
        assert!(!watch(torch, &at_origin(), [0.0, 0.0, 16.0]).is_empty());
        assert!(watch(torch, &at_origin(), [0.0, 0.0, 17.0]).is_empty());
    }
}
