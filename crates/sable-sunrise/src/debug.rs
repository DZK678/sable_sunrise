//! What the game's own debug views show about sub-levels (DECISIONS.md, D-30).

use mod_api::{Identifier, WorldDepth, WorldDrawContext, WorldLine};
use sable_core::outline::edges;
use sable_core::pose::Pose;
use sable_core::raycast::{Corners, corners};
use sable_core::sublevel::SubLevels;
use sable_core::vec3::add;

/// The lines on the debug screen.
pub const TEXT: &str = "sable_sunrise:sub_levels";
/// The game's switch for the boxes of entities (F3 + B).
pub const HITBOXES: &str = "minecraft:entity_hitboxes";

/// The box in the world around all of a sub-level. Grey, 70% opaque.
const OUTER_COLOR: u32 = 0xB380_8080;
/// The point that a sub-level turns about.
const CENTRE_COLOR: u32 = 0xFFB3_B380;
/// The box around the blocks.
const BLOCKS_COLOR: u32 = 0xFFE6_8080;
const LINE_WIDTH: f32 = 2.5;
/// Half the size of the box at the centre.
const CENTRE: f64 = 0.125;

/// The group of lines that `TEXT` is in.
pub fn group() -> Option<Identifier> {
    Identifier::parse(TEXT).ok()
}

/// What Sable says on the debug screen.
pub fn lines(levels: &SubLevels, over_udp: bool) -> Vec<String> {
    let clock = levels.clock();
    let state = if clock.is_stopped() {
        "stopped"
    } else {
        "running"
    };
    let way = if over_udp { "UDP" } else { "TCP" };
    vec![
        "§nSable".to_owned(),
        format!("Sub-Levels: {}", levels.iter().count()),
        format!("Delay: {:.2}t", clock.behind()),
        format!("Estimated Send-rate: {:.2}t", clock.speed()),
        format!("Interpolation {state}"),
        format!("Networking through {way}"),
    ]
}

/// Draws the boxes of every sub-level.
pub fn draw_boxes(levels: &SubLevels, partial_tick: f64, draw: &mut dyn WorldDrawContext) {
    let mut lines = Vec::new();
    for (_, sub_level) in levels.iter() {
        let pose = sub_level.render_pose(partial_tick);
        let mut add_box = |pose: &Pose, ends: Corners, color| {
            lines.extend(edges(&[ends]).into_iter().map(|edge| {
                let [from, to] = edge.map(|point| pose.point_to_world(point));
                WorldLine::new(from, to, color, LINE_WIDTH, WorldDepth::Tested)
            }));
        };
        let centre = [-CENTRE, CENTRE].map(|side| add(pose.rotation_point, [side; 3]));
        add_box(&pose, centre, CENTRE_COLOR);
        if let Some(bounds) = sub_level.bounds {
            add_box(&pose, corners(bounds), BLOCKS_COLOR);
            add_box(&Pose::IDENTITY, pose.world_box(bounds), OUTER_COLOR);
        }
    }
    // It fails only for numbers that are not finite.
    let _ = draw.lines(&lines);
}
