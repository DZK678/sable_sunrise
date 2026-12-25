//! Moves the player among sub-levels (DECISIONS.md, D-23 and D-24).

use crate::pick::LevelShapes;
use mod_api::{BlockShapeKind, ClientHost, PlayerRef};
use sable_core::collision::Body;
use sable_core::pose::Pose;
use sable_core::sublevel::SubLevels;
use sable_core::vec3::Vec3;
pub use sable_core::walker::Headroom;
use sable_core::walker::{State, Walker};
use std::sync::{Mutex, PoisonError};

/// How high a player steps without a jump, if the game does not say.
const STEP_HEIGHT: f64 = 0.6;
/// How much of their speed a player has left who sneaks, if the game does not say.
const SNEAKING_SPEED: f64 = 0.3;

// What takes the player's position into a plot in this tick. A mixin can't reach the connection.
static REPORT_WITH: Mutex<Option<Pose>> = Mutex::new(None);

/// Sets what takes the position into a plot that the game sends next. `None` leaves it as it is.
pub(crate) fn report_with(pose: Option<Pose>) {
    *REPORT_WITH.lock().unwrap_or_else(PoisonError::into_inner) = pose;
}

/// The position to send to the server in place of this one, once in a tick.
///
/// `src/mixins/report_plot_position.rs` calls it.
pub fn to_report(position: Vec3) -> Option<Vec3> {
    let pose = REPORT_WITH
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()?;
    Some(pose.point_to_local(position))
}

// The player that ticks, and what the sub-levels leave them room for.
static HEADROOM: Mutex<Option<(u32, Headroom)>> = Mutex::new(None);

/// Sets what a player has room for in this tick. `None` means that nothing is in the way.
pub(crate) fn set_headroom(headroom: Option<(u32, Headroom)>) {
    *HEADROOM.lock().unwrap_or_else(PoisonError::into_inner) = headroom;
}

/// What the sub-levels leave a player room for.
///
/// `src/mixins/stay_low_under_sub_levels.rs` calls it.
pub fn headroom(player: i32) -> Headroom {
    let known = *HEADROOM.lock().unwrap_or_else(PoisonError::into_inner);
    let known = known.filter(|(id, _)| u32::try_from(player) == Ok(*id));
    known.map_or(Headroom::Stand, |(_, headroom)| headroom)
}

/// Whether the player moves on foot. Who flies is neither slowed down nor held at an edge.
pub fn walks(host: &dyn ClientHost) -> bool {
    let abilities = host.local_player().and_then(|it| it.abilities(host));
    abilities.is_some_and(|it| !it.flying)
}

/// How much of their speed the player has left who has to crouch below a sub-level. The game slows
/// them down only below blocks of the world. `None` if they fly, because that is not slowed down.
pub fn crouching_speed(host: &dyn ClientHost) -> Option<f32> {
    if !walks(host) {
        return None;
    }
    let player = host.local_player()?;
    let living = host.living(player.entity())?;
    let speed = living.attribute_value(host, "minecraft:sneaking_speed");
    Some(speed.unwrap_or(SNEAKING_SPEED) as f32)
}

/// Prepares for the move that the player is about to make.
pub fn begin(
    walker: &mut Walker,
    levels: &SubLevels,
    dimension: &str,
    host: &dyn ClientHost,
    player: PlayerRef,
) {
    let entity = player.entity();
    let walks = player.is_spectator(host) != Some(true) && entity.vehicle(host).is_none();
    let begun = walks.then(|| {
        let level = host.level(dimension)?;
        let [min, max] = entity.bounding_box(host)?;
        let living = host.living(entity)?;
        let step = living.attribute_value(host, "minecraft:step_height");
        let scale = living.attribute_value(host, "minecraft:scale");
        let velocity = entity.delta_movement(host)?;
        let body = Body {
            feet: entity.position(host)?,
            width: max[0] - min[0],
            height: max[1] - min[1],
            step: step.unwrap_or(STEP_HEIGHT),
            on_ground: entity.on_ground(host)?,
        };
        let kind = BlockShapeKind::Collision;
        let shapes = LevelShapes { host, level, kind };
        walker.begin(body, scale.unwrap_or(1.0), velocity, levels, &shapes);
        Some(())
    });
    if begun.flatten().is_none() {
        // A spectator or a passenger is not carried.
        *walker = Walker::default();
    }
}

/// How the player is after the move.
pub fn state(host: &dyn ClientHost, player: PlayerRef) -> State {
    let entity = player.entity();
    State {
        on_ground: entity.on_ground(host).unwrap_or(false),
        flying: player.abilities(host).is_some_and(|it| it.flying),
        in_water: entity.is_in_water(host).unwrap_or(false),
    }
}
