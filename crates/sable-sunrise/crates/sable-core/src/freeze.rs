//! Holds the player still until the sub-level they should stand on is here.
//!
//! Java: `mixin/player_freezing/` and `ClientboundFreezePlayerPacket`.

use crate::sublevel::{SubLevels, Uuid};
use crate::vec3::Vec3;

/// The player falls after this many ticks, even if the sub-level has not come.
const LONGEST: u32 = 161;

/// Whether the player is held, and for which sub-level.
#[derive(Clone, Debug, Default)]
pub struct Freeze {
    held: Option<Held>,
}

#[derive(Clone, Debug)]
struct Held {
    sub_level: Uuid,
    /// Where on the sub-level to put the player, in plot space.
    anchor: Vec3,
    ticks: u32,
    /// Whether the sub-level has been tracked since.
    seen: bool,
}

/// What to do with the player in a tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Nothing.
    Free,
    /// Keep them where they are.
    Hold,
    /// Put them here in the world, at rest. They are free from now on.
    Place(Vec3),
}

impl Freeze {
    /// Holds the player until this sub-level can carry them.
    pub fn start(&mut self, sub_level: Uuid, anchor: Vec3) {
        self.held = Some(Held {
            sub_level,
            anchor,
            ticks: 0,
            seen: false,
        });
    }

    /// Whether the player is held.
    pub fn holds(&self) -> bool {
        self.held.is_some()
    }

    /// Decides one tick of the player, before they move.
    pub fn tick(&mut self, levels: &SubLevels) -> Step {
        let Some(held) = &mut self.held else {
            return Step::Free;
        };
        held.ticks += 1;
        let mut tracked = levels.iter().map(|(_, sub_level)| sub_level);
        let step = match tracked.find(|it| it.id == held.sub_level) {
            _ if held.ticks > LONGEST => Step::Free,
            Some(it) if it.finalized => Step::Place(it.last_pose().point_to_world(held.anchor)),
            Some(_) => {
                held.seen = true;
                Step::Hold
            }
            // It came and went, so it will not come again.
            None if held.seen => Step::Free,
            None => Step::Hold,
        };
        if step != Step::Hold {
            self.held = None;
        }
        step
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plot::PlotCoord;
    use crate::pose::Pose;
    use crate::sublevel::SubLevel;

    const ID: Uuid = Uuid(7);
    const ANCHOR: Vec3 = [20_480_010.0, 66.0, 20_480_010.0];

    fn plot() -> PlotCoord {
        PlotCoord::from_chunk(1_280_000, 1_280_000).unwrap()
    }

    /// Tracks a sub-level whose plot's (20480008, 64, 20480008) is at (100, 80, -50).
    fn track(levels: &mut SubLevels, id: Uuid) {
        let pose = Pose {
            position: [100.0, 80.0, -50.0],
            rotation_point: [20_480_008.0, 64.0, 20_480_008.0],
            ..Pose::IDENTITY
        };
        levels.start(plot(), SubLevel::new(id, pose, pose, 0));
    }

    fn frozen() -> Freeze {
        let mut freeze = Freeze::default();
        freeze.start(ID, ANCHOR);
        freeze
    }

    #[test]
    fn the_player_waits_until_the_sub_level_is_final() {
        let (mut freeze, mut levels) = (frozen(), SubLevels::default());
        assert_eq!(freeze.tick(&levels), Step::Hold);
        track(&mut levels, ID);
        assert_eq!(freeze.tick(&levels), Step::Hold);
        assert!(freeze.holds());
        levels.finalize(plot()).unwrap();
        assert_eq!(freeze.tick(&levels), Step::Place([102.0, 82.0, -48.0]));
        assert!(!freeze.holds());
        assert_eq!(freeze.tick(&levels), Step::Free);
    }

    #[test]
    fn another_sub_level_does_not_free_the_player() {
        let (mut freeze, mut levels) = (frozen(), SubLevels::default());
        track(&mut levels, Uuid(8));
        levels.finalize(plot()).unwrap();
        assert_eq!(freeze.tick(&levels), Step::Hold);
    }

    #[test]
    fn the_player_is_free_when_tracking_stops() {
        let (mut freeze, mut levels) = (frozen(), SubLevels::default());
        track(&mut levels, ID);
        assert_eq!(freeze.tick(&levels), Step::Hold);
        levels.stop(plot()).unwrap();
        assert_eq!(freeze.tick(&levels), Step::Free);
        assert!(!freeze.holds());
    }

    #[test]
    fn the_player_is_not_held_forever() {
        let (mut freeze, levels) = (frozen(), SubLevels::default());
        for _ in 0..LONGEST {
            assert_eq!(freeze.tick(&levels), Step::Hold);
        }
        assert_eq!(freeze.tick(&levels), Step::Free);
        // The next time is as long as the first.
        freeze.start(ID, ANCHOR);
        assert_eq!(freeze.tick(&levels), Step::Hold);
    }
}
