//! Moves the entities that the server has in a plot to where they are in the world.

use mod_api::{ClientHost, EntityRef};
use sable_core::rider::Rider;
use sable_core::sublevel::SubLevels;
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
    /// Moves each entity to where it is this tick. It goes after the game has moved them.
    pub fn update(&mut self, levels: &SubLevels, dimension: &str, host: &mut dyn ClientHost) {
        self.riders.retain(|entity, rider| {
            let position = entity.position(host);
            position.is_some_and(|position| rider.follow(position))
        });
        self.find(levels, dimension, host);
        self.riders.retain(|entity, rider| {
            let place = rider.place(levels);
            // Sunrise refuses item frames and paintings (BLOCKERS.md, B-10). They are found again
            // each tick and stay in the plot, where nobody sees them.
            place.is_some_and(|place| entity.set_pos(host, place).is_ok())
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
                if let Some(rider) = entity.position(host).and_then(Rider::new) {
                    self.riders.insert(entity, rider);
                }
                ControlFlow::Continue(())
            });
        }
    }
}
