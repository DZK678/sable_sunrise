//! Where sub-levels keep the rain off.
//!
//! Java: `mixin/stop_rain/LevelRenderMixin.java`.

use crate::sublevel::SubLevels;
use crate::vec3::{Vec3, add, scale};
use std::collections::BTreeMap;

/// How far from the camera to look, in blocks. The game draws rain up to 15 blocks away.
const RADIUS: f64 = 16.0;

/// Most blocks to look down through one sub-level, so that wrong bounds cost little time.
const DEEPEST: f64 = 512.0;

/// A column of blocks in the world: its x and its z.
pub type Column = [i32; 2];

/// The y above the highest block that stops rain, for each column with such a block near `centre`.
/// `stops_rain` reads a block in plot space.
pub fn roofs(
    levels: &SubLevels,
    centre: Vec3,
    mut stops_rain: impl FnMut([i32; 3]) -> bool,
) -> BTreeMap<Column, i32> {
    let mut roofs = BTreeMap::new();
    for (_, sub_level) in levels.iter() {
        let Some(bounds) = sub_level.bounds else {
            continue;
        };
        let pose = sub_level.pose();
        let [min, max] = pose.world_box(bounds);
        let near = |axis: usize| {
            let low = min[axis].max(centre[axis] - RADIUS).floor();
            let high = max[axis].min(centre[axis] + RADIUS).ceil();
            low as i32..high as i32
        };
        let depth = max[1] - min[1].max(centre[1] - RADIUS);
        let steps = depth.min(DEEPEST).ceil() as i32;
        let down = pose.direction_to_local([0.0, -1.0, 0.0]);
        for x in near(0) {
            for z in near(2) {
                // The middle of each block, counted from the top.
                let top = [f64::from(x) + 0.5, max[1] - 0.5, f64::from(z) + 0.5];
                let start = pose.point_to_local(top);
                let hit = (0..steps).find(|step| {
                    let point = add(start, scale(down, f64::from(*step)));
                    stops_rain(point.map(|axis| axis.floor() as i32))
                });
                if let Some(step) = hit {
                    // A little higher, or rounding could put a level deck a block too low.
                    let height = (max[1] + 0.01).floor() as i32 - step;
                    let roof = roofs.entry([x, z]).or_insert(height);
                    *roof = height.max(*roof);
                }
            }
        }
    }
    roofs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plot::{Bounds, PlotCoord};
    use crate::pose::Pose;
    use crate::sublevel::{SubLevel, Uuid};

    /// The lowest block of the first plot.
    const CORNER: [i32; 3] = [20_480_000, 64, 20_480_000];

    /// A deck of 3 × 3 with nothing on it, whose bounds go two blocks further up. Its lowest corner
    /// is at `position`.
    fn ship(position: Vec3, orientation: [f64; 4]) -> SubLevels {
        let pose = Pose {
            position,
            orientation,
            rotation_point: CORNER.map(f64::from),
        };
        let mut ship = SubLevel::new(Uuid(1), pose, pose, 0);
        ship.bounds = Bounds::new(CORNER, [0, 1, 2].map(|axis| CORNER[axis] + 2));
        let mut levels = SubLevels::default();
        levels.start(PlotCoord::new(0, 0).unwrap(), ship);
        levels
    }

    fn deck([x, y, z]: [i32; 3]) -> bool {
        let across = |at: i32, corner: i32| (0..3).contains(&(at - corner));
        y == CORNER[1] && across(x, CORNER[0]) && across(z, CORNER[2])
    }

    const LEVEL: [f64; 4] = [0.0, 0.0, 0.0, 1.0];

    #[test]
    fn rain_stops_on_top_of_a_deck() {
        let level = ship([10.0, 100.0, 10.0], LEVEL);
        let roofs = roofs(&level, [11.0, 101.0, 11.0], deck);
        assert_eq!(roofs.len(), 9);
        assert!(roofs.values().all(|height| *height == 101));
        assert!(roofs.contains_key(&[12, 12]) && !roofs.contains_key(&[13, 12]));
    }

    #[test]
    fn a_deck_on_its_side_covers_one_row() {
        // A quarter turn around x: up in the plot is south in the world.
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let turned = ship([10.0, 100.0, 10.0], [half, 0.0, 0.0, half]);
        let roofs = roofs(&turned, [11.0, 101.0, 11.0], deck);
        assert_eq!(roofs.len(), 3);
        assert!(roofs.keys().all(|[_, z]| *z == 10));
    }

    #[test]
    fn nothing_far_away_or_far_below_is_looked_at() {
        let here = ship([10.0, 100.0, 10.0], LEVEL);
        for centre in [[60.0, 101.0, 11.0], [11.0, 200.0, 11.0]] {
            let roofs = roofs(&here, centre, |_| panic!("it is out of reach"));
            assert!(roofs.is_empty());
        }
    }
}
