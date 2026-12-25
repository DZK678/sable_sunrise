//! The sub-levels of one dimension, and where each one is.
//!
//! Java: `api/sublevel/ClientSubLevelContainer.java` and `sublevel/ClientSubLevel.java`.

use crate::playback::PlaybackClock;
use crate::plot::{Bounds, PlotCoord};
use crate::pose::Pose;
use crate::snapshot::SnapshotBuffer;
use std::collections::{HashMap, HashSet};
use std::fmt;

/// A `java.util.UUID`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Uuid(pub u128);

/// The server named a sub-level that this client does not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownSubLevel;

impl fmt::Display for UnknownSubLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("it is for a sub-level that is not here")
    }
}

impl std::error::Error for UnknownSubLevel {}

/// One sub-level.
#[derive(Clone, Debug)]
pub struct SubLevel {
    /// Its identity. The plot is used again after the sub-level is gone.
    pub id: Uuid,
    /// The name a player gave it.
    pub name: Option<String>,
    /// The blocks it fills, or `None` when it has none.
    pub bounds: Option<Bounds>,
    /// Whether the server has sent all of its chunks.
    pub finalized: bool,
    last_pose: Pose,
    pose: Pose,
    snapshots: SnapshotBuffer,
    chunks: HashSet<(i32, i32)>,
}

impl SubLevel {
    /// A sub-level that was at `last_pose` one server tick before `tick`, and at `pose` then.
    pub fn new(id: Uuid, last_pose: Pose, pose: Pose, tick: i32) -> Self {
        let mut snapshots = SnapshotBuffer::default();
        snapshots.insert(tick.saturating_sub(1), last_pose);
        snapshots.insert(tick, pose);
        Self {
            id,
            name: None,
            bounds: None,
            finalized: false,
            last_pose,
            pose: last_pose,
            snapshots,
            chunks: HashSet::new(),
        }
    }

    /// Where it is at this client tick, for collision.
    pub fn pose(&self) -> &Pose {
        &self.pose
    }

    /// Where it was at the client tick before.
    pub fn last_pose(&self) -> &Pose {
        &self.last_pose
    }

    /// Where to draw it, a fraction of the way from the tick before to this one.
    pub fn render_pose(&self, partial_tick: f64) -> Pose {
        self.last_pose.slerp(&self.pose, partial_tick)
    }

    /// The chunks that are here, as `(x, z)`.
    pub fn chunks(&self) -> impl Iterator<Item = (i32, i32)> {
        self.chunks.iter().copied()
    }

    /// Goes to where playback has it, as if it had been here all along.
    fn catch_up(&mut self, clock: &PlaybackClock) {
        if clock.is_stopped() {
            return;
        }
        let sample = |tick| self.snapshots.sample(tick);
        if let (Some(last_pose), Some(pose)) = (
            sample(clock.last_playback_tick()),
            sample(clock.playback_tick()),
        ) {
            self.last_pose = last_pose;
            self.pose = pose;
        }
    }
}

/// Every sub-level the server has sent, by the plot its blocks are in.
#[derive(Clone, Debug, Default)]
pub struct SubLevels {
    by_plot: HashMap<PlotCoord, SubLevel>,
    clock: PlaybackClock,
    released: Vec<(i32, i32)>,
}

impl SubLevels {
    /// The sub-level whose blocks are in this plot.
    pub fn get(&self, plot: PlotCoord) -> Option<&SubLevel> {
        self.by_plot.get(&plot)
    }

    /// The sub-level with this identity.
    pub fn by_id(&self, id: Uuid) -> Option<&SubLevel> {
        self.by_plot.values().find(|it| it.id == id)
    }

    /// Every sub-level with its plot, in no particular order.
    pub fn iter(&self) -> impl Iterator<Item = (PlotCoord, &SubLevel)> {
        self.by_plot
            .iter()
            .map(|(plot, sub_level)| (*plot, sub_level))
    }

    /// Adds a sub-level. One that is still in the plot is replaced, because the server is right.
    pub fn start(&mut self, plot: PlotCoord, mut sub_level: SubLevel) {
        sub_level.catch_up(&self.clock);
        if let Some(replaced) = self.by_plot.insert(plot, sub_level) {
            self.released.extend(replaced.chunks);
        }
    }

    /// Removes a sub-level.
    pub fn stop(&mut self, plot: PlotCoord) -> Result<(), UnknownSubLevel> {
        let gone = self.by_plot.remove(&plot).ok_or(UnknownSubLevel)?;
        self.released.extend(gone.chunks);
        Ok(())
    }

    /// Removes every sub-level and stops the clock, for a new dimension.
    pub fn clear(&mut self) {
        let gone = self.by_plot.drain();
        self.released.extend(gone.flat_map(|(_, gone)| gone.chunks));
        self.clock = PlaybackClock::default();
    }

    /// Gives a chunk that has arrived to the sub-level in whose plot it is. False if there is none.
    ///
    /// Java: `replaceWithPacketData` in `mixin/plot/ClientChunkCacheMixin.java`.
    pub fn own_chunk(&mut self, x: i32, z: i32) -> bool {
        let plot = PlotCoord::from_chunk(x, z);
        let Some(sub_level) = plot.and_then(|plot| self.by_plot.get_mut(&plot)) else {
            return false;
        };
        sub_level.chunks.insert((x, z));
        true
    }

    /// The chunks whose sub-level has gone since the last call.
    pub fn take_released(&mut self) -> Vec<(i32, i32)> {
        std::mem::take(&mut self.released)
    }

    /// All of a sub-level's chunks are here.
    pub fn finalize(&mut self, plot: PlotCoord) -> Result<(), UnknownSubLevel> {
        self.by_plot_mut(plot)?.finalized = true;
        Ok(())
    }

    /// A sub-level's blocks fill other bounds now.
    pub fn set_bounds(
        &mut self,
        plot: PlotCoord,
        bounds: Option<Bounds>,
    ) -> Result<(), UnknownSubLevel> {
        self.by_plot_mut(plot)?.bounds = bounds;
        Ok(())
    }

    /// A sub-level has another name now, or none.
    pub fn set_name(&mut self, id: Uuid, name: Option<String>) -> Result<(), UnknownSubLevel> {
        self.by_id_mut(id)?.name = name;
        Ok(())
    }

    /// Gives a sub-level that broke off another the movement it had as a part of it. `pose` is in
    /// the plot space of `from`.
    pub fn split(&mut self, id: Uuid, from: Uuid, pose: &Pose) -> Result<(), UnknownSubLevel> {
        let parent = self.by_id_mut(from)?.snapshots.clone();
        let clock = self.clock.clone();
        let child = self.by_id_mut(id)?;
        child.snapshots.split_from(&parent, pose);
        child.catch_up(&clock);
        Ok(())
    }

    /// A sub-level has come to rest.
    pub fn stop_moving(&mut self, plot: PlotCoord) -> Result<(), UnknownSubLevel> {
        self.by_plot_mut(plot)?.snapshots.stop();
        Ok(())
    }

    /// Where a sub-level is at a server tick.
    pub fn move_to(
        &mut self,
        plot: PlotCoord,
        tick: i32,
        pose: Pose,
    ) -> Result<(), UnknownSubLevel> {
        self.by_plot_mut(plot)?.snapshots.insert(tick, pose);
        Ok(())
    }

    /// The clock that decides which server tick to show.
    pub fn clock(&self) -> &PlaybackClock {
        &self.clock
    }

    /// The same clock, to tell it about the server's ticks.
    pub fn clock_mut(&mut self) -> &mut PlaybackClock {
        &mut self.clock
    }

    /// Moves everything on by one client tick. `ms_per_tick` is how long a server tick should take.
    pub fn tick(&mut self, ms_per_tick: f64) {
        self.clock.advance(ms_per_tick);
        let playback = self.clock.playback_tick();
        for sub_level in self.by_plot.values_mut() {
            sub_level.last_pose = sub_level.pose;
            sub_level.snapshots.forget_before(playback);
            // With no poses left it has rested for a while, and stays where it is.
            if let Some(pose) = sub_level.snapshots.sample(playback) {
                sub_level.pose = pose;
            }
        }
    }

    fn by_plot_mut(&mut self, plot: PlotCoord) -> Result<&mut SubLevel, UnknownSubLevel> {
        self.by_plot.get_mut(&plot).ok_or(UnknownSubLevel)
    }

    fn by_id_mut(&mut self, id: Uuid) -> Result<&mut SubLevel, UnknownSubLevel> {
        self.by_plot
            .values_mut()
            .find(|sub_level| sub_level.id == id)
            .ok_or(UnknownSubLevel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plot::PLOT_CHUNKS;

    const MS_PER_TICK: f64 = 50.0;
    const SHIP: Uuid = Uuid(1);

    fn plot(x: i32) -> PlotCoord {
        PlotCoord::new(x, 0).unwrap()
    }

    fn at(x: f64) -> Pose {
        Pose {
            position: [x, 0.0, 0.0],
            ..Pose::IDENTITY
        }
    }

    /// One sub-level in plot 0 that reaches x = 1 at tick 100.
    fn one_ship() -> SubLevels {
        let mut levels = SubLevels::default();
        levels.start(plot(0), SubLevel::new(SHIP, at(0.0), at(1.0), 100));
        levels
    }

    fn x(levels: &SubLevels, in_plot: i32) -> f64 {
        levels.get(plot(in_plot)).unwrap().pose().position[0]
    }

    #[test]
    fn a_new_sub_level_starts_at_its_last_pose_and_is_not_finalized() {
        let mut levels = one_ship();
        let ship = levels.get(plot(0)).unwrap();
        assert_eq!((ship.pose(), ship.last_pose()), (&at(0.0), &at(0.0)));
        assert!(!ship.finalized);
        levels.finalize(plot(0)).unwrap();
        assert!(levels.get(plot(0)).unwrap().finalized);
        assert_eq!(levels.iter().count(), 1);
    }

    #[test]
    fn it_follows_the_snapshots_one_and_a_half_ticks_behind() {
        let mut levels = one_ship();
        // It moves a block a tick, and is at x = tick - 99.
        for tick in 100..120 {
            levels.clock_mut().receive(50, tick, false);
            levels
                .move_to(plot(0), tick, at(f64::from(tick - 99)))
                .unwrap();
            levels.tick(MS_PER_TICK);
        }
        // Playback is at 119 + 1 - 1.5.
        assert!((x(&levels, 0) - 19.5).abs() < 1e-9);
        let ship = levels.get(plot(0)).unwrap();
        assert!((ship.last_pose().position[0] - 18.5).abs() < 1e-9);
        assert!((ship.render_pose(0.25).position[0] - 18.75).abs() < 1e-9);
    }

    #[test]
    fn one_at_rest_stays_while_others_move() {
        let mut levels = one_ship();
        levels.stop_moving(plot(0)).unwrap();
        for tick in 100..200 {
            levels.clock_mut().receive(50, tick, false);
            levels.tick(MS_PER_TICK);
        }
        assert_eq!(x(&levels, 0), 1.0);
        assert_eq!(levels.get(plot(0)).unwrap().last_pose(), &at(1.0));
    }

    #[test]
    fn a_plot_that_is_used_again_keeps_nothing() {
        let mut levels = one_ship();
        levels.set_name(SHIP, Some("Barge".to_owned())).unwrap();
        levels.finalize(plot(0)).unwrap();
        levels.stop(plot(0)).unwrap();
        assert!(levels.get(plot(0)).is_none());
        assert_eq!(levels.set_name(SHIP, None), Err(UnknownSubLevel));

        levels.start(plot(0), SubLevel::new(Uuid(2), at(5.0), at(5.0), 300));
        let next = levels.get(plot(0)).unwrap();
        assert_eq!((next.id, &next.name), (Uuid(2), &None));
        assert!(!next.finalized);
        assert_eq!(x(&levels, 0), 5.0);
    }

    #[test]
    fn one_that_appears_while_others_move_is_where_playback_has_it() {
        let mut levels = SubLevels::default();
        for tick in 100..110 {
            levels.clock_mut().receive(50, tick, false);
            levels.tick(MS_PER_TICK);
        }
        // Playback went from 107.5, before the first pose, to 108.5, half way to the second.
        levels.start(plot(0), SubLevel::new(SHIP, at(0.0), at(1.0), 109));
        let ship = levels.get(plot(0)).unwrap();
        assert_eq!((ship.last_pose(), ship.pose()), (&at(0.0), &at(0.5)));
    }

    #[test]
    fn a_split_sub_level_shares_its_parents_past() {
        let mut levels = SubLevels::default();
        levels.start(plot(0), SubLevel::new(SHIP, at(6.0), at(7.0), 107));
        for tick in 107..110 {
            levels.clock_mut().receive(50, tick, false);
            levels
                .move_to(plot(0), tick, at(f64::from(tick - 100)))
                .unwrap();
            levels.tick(MS_PER_TICK);
        }
        // It breaks off three blocks along at tick 109. Playback is still at 108.5.
        let piece = Uuid(2);
        levels.start(plot(1), SubLevel::new(piece, at(12.0), at(12.0), 110));
        levels.split(piece, SHIP, &at(3.0)).unwrap();
        assert!((x(&levels, 1) - 11.5).abs() < 1e-9);
        let unknown = Err(UnknownSubLevel);
        assert_eq!(levels.split(piece, Uuid(9), &at(3.0)), unknown);
        assert_eq!(levels.split(Uuid(9), SHIP, &at(3.0)), unknown);
    }

    #[test]
    fn a_message_for_an_unknown_plot_is_an_error_and_changes_nothing() {
        let mut levels = one_ship();
        let unknown = Err(UnknownSubLevel);
        assert_eq!(levels.stop(plot(1)), unknown);
        assert_eq!(levels.finalize(plot(1)), unknown);
        assert_eq!(levels.set_bounds(plot(1), None), unknown);
        assert_eq!(levels.stop_moving(plot(1)), unknown);
        assert_eq!(levels.move_to(plot(1), 5, at(0.0)), unknown);
        assert_eq!(levels.iter().count(), 1);
    }

    #[test]
    fn bounds_change() {
        let mut levels = one_ship();
        let bounds = Bounds::new([0, 0, 0], [3, 4, 5]);
        levels.set_bounds(plot(0), bounds).unwrap();
        assert_eq!(levels.get(plot(0)).unwrap().bounds, bounds);
    }

    /// The lowest chunk of a plot.
    fn corner(x: i32) -> (i32, i32) {
        plot(x).min_chunk().into()
    }

    #[test]
    fn a_chunk_belongs_to_the_sub_level_in_whose_plot_it_is() {
        let mut levels = one_ship();
        let (x, z) = corner(0);
        let last = PLOT_CHUNKS - 1;
        assert!(levels.own_chunk(x, z));
        assert!(levels.own_chunk(x + last, z + last));
        // Outside the grid, in a plot with no sub-level, and in the world.
        assert!(!levels.own_chunk(x - 1, z));
        assert!(!levels.own_chunk(x + PLOT_CHUNKS, z));
        assert!(!levels.own_chunk(x, z + PLOT_CHUNKS));
        assert!(!levels.own_chunk(0, 0));
    }

    #[test]
    fn chunks_go_with_their_sub_level() {
        let mut levels = one_ship();
        levels.start(plot(1), SubLevel::new(Uuid(2), at(0.0), at(0.0), 100));
        let (first, second) = (corner(0), corner(1));
        for (x, z) in [first, first, second] {
            assert!(levels.own_chunk(x, z));
        }
        assert_eq!(levels.take_released(), []);
        levels.stop(plot(0)).unwrap();
        assert_eq!(levels.take_released(), [first]);
        assert_eq!(levels.take_released(), []);
        assert!(!levels.own_chunk(first.0, first.1));

        // Another sub-level in the same plot does not get the chunks of the last.
        levels.start(plot(1), SubLevel::new(Uuid(3), at(0.0), at(0.0), 100));
        assert_eq!(levels.take_released(), [second]);
    }

    #[test]
    fn a_new_dimension_starts_with_nothing() {
        let mut levels = one_ship();
        levels.clock_mut().receive(50, 100, false);
        levels.tick(MS_PER_TICK);
        let (x, z) = corner(0);
        assert!(levels.own_chunk(x, z));
        levels.clear();
        assert_eq!(levels.iter().count(), 0);
        assert_eq!(levels.take_released(), [(x, z)]);
        // The clock has no time from the last dimension.
        assert!(levels.clock_mut().is_stopped());
    }
}
