//! What each payload does to the sub-levels.

use crate::Clientbound;
use sable_core::sublevel::{SubLevel, SubLevels, UnknownSubLevel};

impl Clientbound {
    /// Changes `levels` as the payload says. A payload that is not about the state of sub-levels
    /// does nothing here.
    ///
    /// Java: the `handle` method of each class in `network/packets/`.
    pub fn apply(self, levels: &mut SubLevels) -> Result<(), UnknownSubLevel> {
        match self {
            Self::StartTracking(start) => {
                let (last_pose, pose) = (start.last_pose, start.pose);
                let mut sub_level = SubLevel::new(start.id, last_pose, pose, start.game_tick);
                sub_level.bounds = start.bounds;
                sub_level.name = start.name;
                levels.start(start.plot, sub_level);
                Ok(())
            }
            Self::Finalize(plot) => levels.finalize(plot),
            Self::StopTracking(plot) => levels.stop(plot),
            Self::ChangeBounds(plot, bounds) => levels.set_bounds(plot, bounds),
            Self::StopMoving(plot) => levels.stop_moving(plot),
            Self::ChangeName(id, name) => levels.set_name(id, name),
            Self::RecentlySplit(split) => levels.split(split.id, split.from, &split.pose),
            Self::Snapshot(snapshot) => {
                let mut result = Ok(());
                for entry in snapshot.entries {
                    // One unknown sub-level does not keep the others from moving.
                    let moved = levels.move_to(entry.plot, snapshot.game_tick, entry.pose);
                    result = result.and(moved);
                }
                result
            }
            Self::SnapshotInfo(info) => {
                let clock = levels.clock_mut();
                clock.receive(info.ms_since_last, info.game_tick, info.stopped);
                Ok(())
            }
            Self::FreezePlayer(..) | Self::UdpActivation(_) | Self::EnterGizmo => Ok(()),
        }
    }
}
