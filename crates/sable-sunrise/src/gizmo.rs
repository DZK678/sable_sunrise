//! Gizmo mode: a see-through screen where the mouse drags sub-levels (DECISIONS.md, D-30).

use mod_api::{ClientHost, WorldDepth, WorldDrawContext, WorldQuad, WorldRenderView};
use sable_core::gizmo::{Handle, arrow, centre, direction_at, drag, pick, sides};
use sable_core::raycast::Corners;
use sable_core::sublevel::SubLevels;
use sable_core::vec3::{Vec3, add};
use sable_protocol::Serverbound;

/// The game knows the screen by the mod it belongs to.
pub const SCREEN: &str = "sable_sunrise";
/// White, 40% opaque.
const CENTRE_COLOR: u32 = 0x66FF_FFFF;

/// What the player does in gizmo mode.
#[derive(Default)]
pub struct Gizmo {
    /// Whether the server wants the screen to open.
    asked_for: bool,
    /// The camera, and where the mouse pointed from there in the last frame.
    mouse: Option<(Vec3, Vec3)>,
    hovered: Option<Handle>,
    dragged: Option<Handle>,
    /// Where the mouse pointed when the sub-level was last moved.
    dragged_to: Vec3,
}

impl Gizmo {
    pub fn ask_for(&mut self) {
        self.asked_for = true;
    }

    /// Whether to open the screen now.
    pub fn take_asked_for(&mut self) -> bool {
        std::mem::take(&mut self.asked_for)
    }

    pub fn mouse_pressed(&mut self) {
        self.dragged = self.hovered;
        if let Some((_, direction)) = self.mouse {
            self.dragged_to = direction;
        }
    }

    pub fn mouse_released(&mut self) {
        self.dragged = None;
    }

    /// Moves the dragged sub-level if the mouse has moved.
    pub fn drag(&mut self, levels: &SubLevels) -> Option<Serverbound> {
        let Handle { id, axis } = self.dragged?;
        let (eye, direction) = self.mouse?;
        if direction == self.dragged_to {
            return None;
        }
        self.dragged_to = direction;
        let centre = levels.by_id(id)?.pose().position;
        let position = drag(eye, direction, centre, axis)?;
        Some(Serverbound::GizmoMove { id, position })
    }

    /// Draws the gizmos while the screen is open, and finds the one under the mouse.
    pub fn draw(
        &mut self,
        levels: &SubLevels,
        host: &dyn ClientHost,
        view: &WorldRenderView<'_>,
        draw: &mut dyn WorldDrawContext,
    ) {
        self.hovered = None;
        self.mouse = None;
        if host.mod_screen() != Some(SCREEN) {
            self.dragged = None;
            return;
        }
        let partial_tick = f64::from(view.partial_tick);
        let centres: Vec<_> = levels
            .iter()
            .map(|(_, level)| (level.id, level.render_pose(partial_tick).position))
            .collect();
        self.mouse = mouse_direction(host, view).map(|to| (view.camera_position(), to));
        if let Some((eye, direction)) = self.mouse {
            self.hovered = pick(eye, direction, centres.iter().copied());
        }
        let lit = self.dragged.or(self.hovered);
        let mut quads = Vec::new();
        for (id, at) in centres {
            let mut add_box = |ends: Corners, color| {
                quads.extend(sides(ends).map(|side| {
                    let corners = side.map(|corner| add(at, corner));
                    WorldQuad::new(corners, color, WorldDepth::Tested)
                }));
            };
            add_box(centre(), CENTRE_COLOR);
            for axis in 0..3 {
                let color = arrow_color(axis, lit == Some(Handle { id, axis }));
                add_box(arrow(axis), color);
            }
        }
        // It fails only for numbers that are not finite.
        let _ = draw.quads(&quads);
    }
}

/// Where the mouse points in the world.
fn mouse_direction(host: &dyn ClientHost, view: &WorldRenderView<'_>) -> Option<Vec3> {
    let (window, scale) = (host.window_size()?, host.gui_scale()?.max(1));
    let cursor = host.cursor();
    let mouse = [0, 1].map(|axis| {
        let size = window[axis].div_ceil(scale).max(1);
        f64::from(cursor[axis]) / f64::from(size) * 2.0 - 1.0
    });
    // The first two numbers on the diagonal of the projection.
    let focus = [0, 5].map(|at| f64::from(view.camera.projection[at]));
    let camera = [view.camera_forward(), view.camera_left(), view.camera_up()];
    let direction = direction_at(mouse, focus, camera.map(|way| way.map(f64::from)));
    let makes_sense = direction.iter().all(|axis| axis.is_finite());
    makes_sense.then_some(direction)
}

/// Red, green or blue for x, y or z, and 90% opaque.
fn arrow_color(axis: usize, lit: bool) -> u32 {
    let light = if lit { 1.2 } else { 1.0 };
    let [red, green, blue] = [0, 1, 2].map(|part| {
        let strength = if part == axis { 0.8 } else { 0.16 };
        (strength * light * 255.0) as u8
    });
    u32::from_be_bytes([0xE6, red, green, blue])
}
