//! Moves the entities that the server has in a plot to where they are in the world.

use mod_api::{ClientHost, EntityRef};
use sable_core::plot::PlotCoord;
use sable_core::rider::Rider;
use sable_core::sublevel::SubLevels;
use sable_core::vec3::{Vec3, add, sub};
use std::collections::HashMap;
use std::ops::ControlFlow;

/// How far outside a sub-level's blocks an entity can be and still be found, in blocks.
const MARGIN: f64 = 16.0;

/// Every entity that the server has in a plot.
#[derive(Default)]
pub struct Entities {
    riders: HashMap<EntityRef, Rider>,
}

impl Entities {
    /// The plot that the entity is in, if the server has it in one.
    pub fn plot_of(&self, entity: EntityRef) -> Option<PlotCoord> {
        self.riders.get(&entity).map(Rider::plot)
    }

    /// Moves each entity to where it is this tick. It goes after the game has moved them.
    pub fn update(&mut self, levels: &SubLevels, dimension: &str, host: &mut dyn ClientHost) {
        self.riders.retain(|entity, rider| {
            // The game puts passengers onto their vehicle.
            let position = entity.position(host).filter(|_| !rides(*entity, host));
            position.is_some_and(|position| rider.follow(position))
        });
        self.find(levels, dimension, host);
        self.riders.retain(|entity, rider| {
            let (Some(before), Some(place)) = (entity.position(host), rider.place(levels)) else {
                return false;
            };
            // Sunrise refuses item frames and paintings (BLOCKERS.md, B-10). They are found again
            // each tick and stay in the plot, where nobody sees them.
            let is_moved = entity.set_pos(host, place).is_ok();
            if is_moved {
                carry_passengers(*entity, sub(place, before), host);
            }
            is_moved
        });
    }

    /// Finds the entities that are in a plot since the last tick.
    fn find(&mut self, levels: &SubLevels, dimension: &str, host: &dyn ClientHost) {
        let Some(level) = host.level(dimension) else {
            return;
        };
        for (_, sub_level) in levels.iter() {
            let Some(bounds) = sub_level.bounds else {
                continue;
            };
            let min = bounds.min().map(|axis| f64::from(axis) - MARGIN);
            let max = bounds.max().map(|axis| f64::from(axis) + 1.0 + MARGIN);
            // It fails only for a level that is gone.
            let _ = level.visit_entities_in(host, min, max, &mut |entity| {
                let position = entity.position(host).filter(|_| !rides(entity, host));
                if let Some(rider) = position.and_then(Rider::new) {
                    self.riders.insert(entity, rider);
                }
                ControlFlow::Continue(())
            });
        }
    }
}

fn rides(entity: EntityRef, host: &dyn ClientHost) -> bool {
    entity.is_passenger(host) == Some(true)
}

/// Moves who rides an entity as far as the entity has moved, because the game has already seated
/// them. The player's turn comes later in the tick, so the game seats them again.
fn carry_passengers(vehicle: EntityRef, way: Vec3, host: &mut dyn ClientHost) {
    let player = host.local_player().map(|player| player.entity());
    let mut passengers = Vec::new();
    // It fails only for an entity that is gone.
    let _ = vehicle.visit_passengers(host, &mut |passenger| {
        if Some(passenger) != player {
            passengers.push(passenger);
        }
        ControlFlow::Continue(())
    });
    for passenger in passengers {
        if let Some(position) = passenger.position(host) {
            let _ = passenger.set_pos(host, add(position, way));
        }
    }
}
