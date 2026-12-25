//! Where sub-levels are, for the parts of the game that give no access to the connection.

use sable_core::camera;
use sable_core::picked::Picked;
use sable_core::plot::PlotCoord;
use sable_core::pose::Pose;
use sable_core::rider::plot_at;
use sable_core::roofs::Column;
use sable_core::sublevel::SubLevels;
use sable_core::vec3::Vec3;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

// The pose of every sub-level in this tick.
static PLACES: Mutex<BTreeMap<PlotCoord, Pose>> = Mutex::new(BTreeMap::new());

// Where sub-levels keep the rain off around the camera. Empty when it does not rain.
static ROOFS: Mutex<BTreeMap<Column, i32>> = Mutex::new(BTreeMap::new());

// Where the crosshair was. The thread of the network reads it.
static PICKED: Mutex<Picked> = Mutex::new(Picked::new());

// The pose of the sub-level that the player sits on, as it was last drawn. The thread of the
// network reads it.
static SEAT: Mutex<Option<Pose>> = Mutex::new(None);

fn places() -> MutexGuard<'static, BTreeMap<PlotCoord, Pose>> {
    PLACES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn roofs() -> MutexGuard<'static, BTreeMap<Column, i32>> {
    ROOFS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn picked() -> MutexGuard<'static, Picked> {
    PICKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The sub-levels have moved, or there are others now.
pub(crate) fn update(levels: &SubLevels) {
    let now = levels.iter().map(|(plot, it)| (plot, *it.pose()));
    *places() = now.collect();
}

/// The pose of the sub-level in whose plot this point is. `None` for a point in the world.
pub fn pose_at(point: Vec3) -> Option<Pose> {
    places().get(&plot_at(point)?).copied()
}

/// These are the roofs from now on.
pub(crate) fn set_roofs(now: BTreeMap<Column, i32>) {
    *roofs() = now;
}

/// The y above the highest block of a sub-level in a column of the world.
pub fn roof(x: i32, z: i32) -> Option<i32> {
    roofs().get(&[x, z]).copied()
}

/// The crosshair is on a block of a sub-level, at a point in plot space.
pub(crate) fn pick(block: [i32; 3], point: Vec3) {
    picked().add(block, point);
}

/// Where the crosshair was on a block, from its lowest corner. `None` for a block of the world.
pub fn point_on(block: [i32; 3]) -> Option<[f32; 3]> {
    picked().point_on(block)
}

/// The player sits on something in the plot of a sub-level with this pose, or not.
pub(crate) fn set_seat(pose: Option<Pose>) {
    *SEAT.lock().unwrap_or_else(PoisonError::into_inner) = pose;
}

/// The yaw and pitch that the server has to know from the player. `None` if it is their own.
pub fn look_in_seat(look: [f32; 2]) -> Option<[f32; 2]> {
    let seat = *SEAT.lock().unwrap_or_else(PoisonError::into_inner);
    seat.map(|pose| camera::look_in_seat(look, &pose))
}
