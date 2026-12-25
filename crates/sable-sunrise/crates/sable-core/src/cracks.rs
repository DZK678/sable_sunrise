//! Which blocks are being broken, and how far.

use std::collections::{BTreeMap, HashMap};

/// Ticks after which a crack that is not told again goes away, as in the game.
const LIFETIME: u32 = 400;
/// The stages of a crack. Any other number takes the crack away.
const STAGES: std::ops::RangeInclusive<i32> = 0..=9;

/// The cracks in blocks. Everyone who breaks blocks has one at most.
#[derive(Debug, Default)]
pub struct Cracks {
    by_breaker: HashMap<i32, Crack>,
}

#[derive(Debug)]
struct Crack {
    block: [i32; 3],
    stage: u8,
    age: u32,
}

impl Cracks {
    /// The entity `breaker` has cracked `block` this far.
    pub fn set(&mut self, breaker: i32, block: [i32; 3], progress: i32) {
        match u8::try_from(progress) {
            Ok(stage) if STAGES.contains(&progress) => {
                let age = 0;
                self.by_breaker.insert(breaker, Crack { block, stage, age });
            }
            _ => {
                self.by_breaker.remove(&breaker);
            }
        }
    }

    /// Moves on by one client tick.
    pub fn tick(&mut self) {
        self.by_breaker.retain(|_, crack| {
            crack.age += 1;
            crack.age <= LIFETIME
        });
    }

    /// Each cracked block with its furthest stage, 0 to 9.
    pub fn stages(&self) -> BTreeMap<[i32; 3], u8> {
        let mut stages = BTreeMap::new();
        for crack in self.by_breaker.values() {
            let stage = stages.entry(crack.block).or_insert(crack.stage);
            *stage = crack.stage.max(*stage);
        }
        stages
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: [i32; 3] = [1, 2, 3];

    fn stages(cracks: &Cracks) -> Vec<([i32; 3], u8)> {
        cracks.stages().into_iter().collect()
    }

    #[test]
    fn a_crack_grows_and_goes_away() {
        let mut cracks = Cracks::default();
        cracks.set(7, HERE, 0);
        cracks.set(7, HERE, 4);
        assert_eq!(stages(&cracks), [(HERE, 4)]);
        cracks.set(7, HERE, -1);
        assert!(cracks.stages().is_empty());
        cracks.set(7, HERE, 9);
        cracks.set(7, HERE, 10);
        assert!(cracks.stages().is_empty());
    }

    #[test]
    fn who_starts_another_block_leaves_the_first() {
        let mut cracks = Cracks::default();
        cracks.set(7, HERE, 4);
        cracks.set(7, [0; 3], 1);
        assert_eq!(stages(&cracks), [([0; 3], 1)]);
    }

    #[test]
    fn two_on_one_block_show_the_furthest() {
        let mut cracks = Cracks::default();
        cracks.set(7, HERE, 6);
        cracks.set(8, HERE, 2);
        assert_eq!(stages(&cracks), [(HERE, 6)]);
    }

    #[test]
    fn a_crack_that_is_not_told_again_goes_away() {
        let mut cracks = Cracks::default();
        cracks.set(7, HERE, 6);
        (0..LIFETIME).for_each(|_| cracks.tick());
        assert_eq!(stages(&cracks), [(HERE, 6)]);
        cracks.tick();
        assert!(cracks.stages().is_empty());
    }
}
