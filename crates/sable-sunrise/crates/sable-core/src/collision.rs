//! An upright box, such as a player, against the blocks of sub-levels.
//!
//! The box is swept, so it goes through nothing, however thin or fast. A tick is cut into substeps
//! only because sub-levels turn. In each one:
//!
//! 1. the sub-level that the body rides takes it along,
//! 2. every other sub-level that moves pushes it,
//! 3. what still overlaps, because something turned, pushes it out,
//! 4. it goes its own way: along the ground, along walls and up steps.
//!
//! The method is this project's own. The rules a player can notice are those of Java:
//! `sublevel/entity_collision/SubLevelEntityCollision.java`.

use crate::plot::Bounds;
use crate::pose::Pose;
use crate::raycast::{Corners, Shapes};
use crate::sublevel::SubLevel;
use crate::vec3::{Vec3, add, cross, dot, length, scale, sub};

/// Java uses this many for the client's own player.
const SUBSTEPS: u32 = 8;
/// The cosine of 40°, the steepest slope that is ground: `SubLevelCollisionConstants.java`.
const GROUND_MIN_UP: f64 = 0.766_044_443_118_978;
/// How far below the feet the ground may be for a body to stay on it when it goes downhill. Java:
/// `sweepA.entryT < 0.01`.
const GROUND_REACH: f64 = 0.01;
/// The gap that is left to everything, in blocks. Without one, rounding decides what overlaps.
const SKIN: f64 = 1e-5;
/// Boxes that overlap less than this only touch.
const TOUCH: f64 = 1e-6;
/// Movement shorter than this is none.
const STILL: f64 = 1e-9;
/// Two edges whose cross product is shorter than this, squared, are parallel.
const PARALLEL: f64 = 1e-6;
/// How many surfaces can turn a body aside in one substep.
const ROUNDS: usize = 5;
/// How far around a body to look for blocks. It covers a step up and the turning of its box.
const MARGIN: f64 = 1.0;
/// A sub-level near which more blocks than this in a row would count has jumped, not moved.
const LONGEST: f64 = 64.0;

/// How far something may reach into a body from the side or from below, and still leave it room.
const LEEWAY: f64 = 0.05;
/// How much shorter a motion gets at a time until it no longer goes over an edge.
const SHORTER: f64 = 0.05;
const UP: Vec3 = [0.0, 1.0, 0.0];

/// An upright box in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// The middle of its underside.
    pub feet: Vec3,
    /// Its width and its depth.
    pub width: f64,
    /// Its height.
    pub height: f64,
    /// The highest step that it goes up without a jump.
    pub step: f64,
    /// Whether it stands on something, in the world or on a sub-level.
    pub on_ground: bool,
}

/// A sub-level that a body may collide with during a tick.
#[derive(Clone, Debug)]
pub struct Obstacle {
    /// Where it was at the tick before.
    pub last_pose: Pose,
    /// Where it is at this tick.
    pub pose: Pose,
    /// The boxes of its blocks near the body, in plot space.
    pub boxes: Vec<Corners>,
}

impl Obstacle {
    /// The part of a sub-level that a body can reach with this motion.
    pub fn near(sub_level: &SubLevel, body: &Body, motion: Vec3, shapes: &impl Shapes) -> Self {
        let (last_pose, pose) = (*sub_level.last_pose(), *sub_level.pose());
        let reach = around(body, motion, [last_pose, pose]);
        let blocks = reach.and_then(|reach| sub_level.bounds?.overlap(reach));
        let boxes = blocks
            .into_iter()
            .flat_map(Bounds::blocks)
            .flat_map(|block| {
                let corner = block.map(f64::from);
                let shift = move |[min, max]: Corners| [add(corner, min), add(corner, max)];
                shapes.boxes(block).into_iter().map(shift)
            });
        Self {
            last_pose,
            pose,
            boxes: boxes.collect(),
        }
    }

    fn moves(&self) -> bool {
        self.last_pose != self.pose
    }
}

/// The blocks in a plot that a body can reach.
fn around(body: &Body, motion: Vec3, poses: [Pose; 2]) -> Option<Bounds> {
    let side = body.width / 2.0 + MARGIN;
    let low = [-side, -MARGIN, -side];
    let high = [side, body.height + MARGIN, side];
    let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for pose in poses {
        for corner in 0..8 {
            let offset = [0, 1, 2].map(|axis| {
                if (corner >> axis) & 1 == 0 {
                    low[axis] + motion[axis].min(0.0)
                } else {
                    high[axis] + motion[axis].max(0.0)
                }
            });
            let local = pose.point_to_local(add(body.feet, offset));
            min = [0, 1, 2].map(|axis| min[axis].min(local[axis]));
            max = [0, 1, 2].map(|axis| max[axis].max(local[axis]));
        }
    }
    // A fence reaches into the block above it.
    min[1] -= 1.0;
    let known = sub(max, min).iter().all(|length| *length < LONGEST);
    let block = |point: Vec3| point.map(|axis| axis.floor() as i32);
    known.then(|| Bounds::new(block(min), block(max)))?
}

/// What became of a body's movement.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// How far it goes by itself.
    pub motion: Vec3,
    /// How far the sub-level it rides takes it, on top of that.
    pub carried: Vec3,
    /// Which obstacle it rides now. It rides on during a jump, until none of the blocks are near.
    pub riding: Option<usize>,
    /// Whether it stands on a sub-level now.
    pub on_ground: bool,
    met: Vec<Surface>,
}

impl Outcome {
    /// What is left of a velocity after running into all that was in the way.
    pub fn slow(&self, velocity: Vec3) -> Vec3 {
        self.met.iter().fold(velocity, |velocity, surface| {
            let into = dot(velocity, surface.normal);
            if surface.is_ground() {
                [velocity[0], velocity[1].max(0.0), velocity[2]]
            } else if into < 0.0 {
                sub(velocity, scale(surface.normal, into))
            } else {
                velocity
            }
        })
    }

    /// Whether it ran into something that is neither ground nor a ceiling.
    pub fn hit_wall(&self) -> bool {
        self.met.iter().any(Surface::is_wall)
    }
}

/// Moves a body by `motion` in a tick in which the obstacles move from their last pose to their
/// pose. `riding` is the obstacle that it rode so far.
pub fn collide(
    body: &Body,
    motion: Vec3,
    riding: Option<usize>,
    obstacles: &[Obstacle],
) -> Outcome {
    let part = 1.0 / f64::from(SUBSTEPS);
    let way = scale(motion, part);
    let mut riding = riding.filter(|index| *index < obstacles.len());
    // Between two decks it would otherwise change over in every substep.
    let mut may_change = true;
    let mut on_ground = false;
    let mut may_step = body.on_ground && motion[1] <= 0.0;
    let (mut feet, mut carried) = (body.feet, [0.0; 3]);
    let mut met = Vec::new();
    for step in 0..SUBSTEPS {
        let (from, to) = (f64::from(step) * part, f64::from(step + 1) * part);
        let solids: Vec<Solid> = obstacles
            .iter()
            .enumerate()
            .map(|(index, it)| Solid::new(index, it, from, to))
            .collect();
        let start = feet;
        let ridden = riding.map(|index| &solids[index]);
        if let Some(solid) = ridden.filter(|it| it.moves) {
            feet = solid.takes(start);
            carried = add(carried, sub(feet, start));
        }
        for solid in &solids {
            if solid.moves && riding != Some(solid.index) {
                // Seen from the sub-level, it is the body that comes nearer.
                let from = solid.takes(start);
                let room = Room::new(body, std::slice::from_ref(solid));
                feet = room.slide(from, sub(feet, from), &mut met);
            }
        }
        let room = Room::new(body, &solids);
        feet = room.push_out(feet, &mut met);
        let (there, ground) = room.walk(feet, way, may_step, &mut met);
        feet = there;
        on_ground = ground.is_some();
        may_step = on_ground;
        if ground.is_some() && ground != riding && may_change {
            riding = ground;
            may_change = false;
        }
    }
    Outcome {
        motion: sub(sub(feet, body.feet), carried),
        carried,
        riding: riding.filter(|index| !obstacles[*index].boxes.is_empty()),
        on_ground,
        met,
    }
}

/// Whether a body has room here, now that the obstacles are at their pose.
///
/// It may touch what is beside and below it, or a wall could keep the player from standing up.
pub fn fits(body: &Body, obstacles: &[Obstacle]) -> bool {
    let body = Body {
        feet: add(body.feet, scale(UP, LEEWAY)),
        width: body.width - 2.0 * LEEWAY,
        height: body.height - LEEWAY,
        ..*body
    };
    let obstacles = obstacles.iter().enumerate();
    let solids: Vec<Solid> = obstacles
        .map(|(index, it)| Solid::new(index, it, 1.0, 1.0))
        .collect();
    Room::new(&body, &solids).deepest(body.feet).is_none()
}

/// Shortens a motion so that the body does not go over an edge which it could not step up again.
///
/// It gets shorter along each axis of the obstacle that the body rides, so one can still walk along
/// the edge. Java: `sable$maybeBackOffFromEdge` in `PlayerMixin.java`, which does not count blocks
/// of the world as ground either.
pub fn hold_to_edge(body: &Body, motion: Vec3, riding: usize, obstacles: &[Obstacle]) -> Vec3 {
    let solids = obstacles.iter().enumerate();
    let solids: Vec<Solid> = solids
        .map(|(index, it)| Solid::new(index, it, 0.0, 0.0))
        .collect();
    let Some(ridden) = solids.get(riding) else {
        return motion;
    };
    let [along, _, across] = ridden.heading;
    // What is below the body, as deep as it can step.
    let space = Body {
        width: body.width - 2.0 * LEEWAY,
        height: body.step,
        ..*body
    };
    let below = sub(body.feet, scale(UP, body.step + SKIN));
    let room = Room::new(&space, &solids);
    let way = |[a, b]: [f64; 2]| add(scale(along, a), scale(across, b));
    let has_ground = |to: [f64; 2]| room.deepest(add(below, way(to))).is_some();
    if motion[1] > 0.0 || !has_ground([0.0; 2]) {
        return motion;
    }
    let shorter = |part: f64| {
        if part.abs() <= SHORTER {
            0.0
        } else {
            part - SHORTER.copysign(part)
        }
    };
    let [mut a, mut b] = [dot(motion, along), dot(motion, across)];
    while a != 0.0 && !has_ground([a, 0.0]) {
        a = shorter(a);
    }
    while b != 0.0 && !has_ground([0.0, b]) {
        b = shorter(b);
    }
    while a != 0.0 && b != 0.0 && !has_ground([a, b]) {
        [a, b] = [shorter(a), shorter(b)];
    }
    let [x, _, z] = way([a, b]);
    [x, motion[1], z]
}

/// A box that is turned in the world.
#[derive(Clone, Copy, Debug)]
struct Turned {
    center: Vec3,
    /// Half its length along each of its axes.
    half: Vec3,
    axes: [Vec3; 3],
}

impl Turned {
    /// How far it reaches from its center in a direction.
    fn reach(&self, way: Vec3) -> f64 {
        let along = |axis: usize| self.half[axis] * dot(self.axes[axis], way).abs();
        along(0) + along(1) + along(2)
    }
}

/// How two boxes stand to each other. `normal` points from the second to the first.
#[derive(Clone, Copy, Debug)]
enum Contact {
    /// They overlap. This is the shortest way out.
    Overlap { depth: f64, normal: Vec3 },
    /// They meet after this part of the way.
    Meet { part: f64, normal: Vec3 },
}

/// What happens to `body` on its way past `block`, or `None` if they do not meet.
///
/// Two boxes are apart if they are apart along one of these 15 directions: the axes of both, and
/// what is square to an edge of each. They meet once they are no longer apart along any.
fn contact(body: &Turned, block: &Turned, way: Vec3) -> Option<Contact> {
    let edges = body.axes.into_iter().flat_map(|a| {
        let square = block.axes.map(|b| cross(a, b));
        square.into_iter().filter_map(|it| {
            let squared = dot(it, it);
            (squared > PARALLEL).then(|| scale(it, 1.0 / squared.sqrt()))
        })
    });
    let between = sub(body.center, block.center);
    let mut meet: Option<(f64, Vec3)> = None;
    let mut leave = f64::INFINITY;
    let mut out = (f64::INFINITY, UP);
    // An edge has to be clearly better than a side, because sides are what a body slides along.
    for axis in block.axes.into_iter().chain(body.axes).chain(edges) {
        let side = dot(between, axis);
        let normal = if side < 0.0 { scale(axis, -1.0) } else { axis };
        let reach = body.reach(normal) + block.reach(normal);
        let gap = side.abs() - reach;
        let speed = dot(way, normal);
        if speed < -STILL {
            leave = leave.min((side.abs() + reach) / -speed);
        } else if speed > STILL {
            leave = leave.min(-gap / speed);
        }
        if gap > -TOUCH {
            if speed > -STILL {
                return None;
            }
            let part = gap.max(0.0) / -speed;
            if part > 1.0 {
                return None;
            }
            if meet.is_none_or(|(last, _)| part > last + TOUCH) {
                meet = Some((part, normal));
            }
        } else if -gap < out.0 - TOUCH {
            out = (-gap, normal);
        }
    }
    match meet {
        Some((part, normal)) => (part < leave).then_some(Contact::Meet { part, normal }),
        None => Some(Contact::Overlap {
            depth: out.0,
            normal: out.1,
        }),
    }
}

/// The blocks of one sub-level during a substep.
struct Solid {
    /// Which obstacle it is.
    index: usize,
    /// Whether it moves in this tick.
    moves: bool,
    before: Pose,
    now: Pose,
    blocks: Vec<Turned>,
    /// The axes of the body's box. It turns with the sub-level, so that it fits between its walls.
    heading: [Vec3; 3],
}

impl Solid {
    fn new(index: usize, obstacle: &Obstacle, from: f64, to: f64) -> Self {
        let at = |part| obstacle.last_pose.slerp(&obstacle.pose, part);
        let (before, now) = (at(from), at(to));
        let axes = [[1.0, 0.0, 0.0], UP, [0.0, 0.0, 1.0]].map(|axis| now.direction_to_world(axis));
        let block = |[min, max]: &Corners| {
            let half = scale(sub(*max, *min), 0.5);
            let center = now.point_to_world(add(*min, half));
            Turned { center, half, axes }
        };
        Self {
            index,
            moves: obstacle.moves(),
            before,
            now,
            blocks: obstacle.boxes.iter().map(block).collect(),
            heading: heading(axes),
        }
    }

    /// Where a point goes that moves with the sub-level.
    fn takes(&self, point: Vec3) -> Vec3 {
        self.now.point_to_world(self.before.point_to_local(point))
    }
}

/// The axes of an upright box that is turned like these axes, as well as it can be.
fn heading(axes: [Vec3; 3]) -> [Vec3; 3] {
    // At least one is within 36° of level.
    let level = |a: &Vec3, b: &Vec3| a[1].abs().total_cmp(&b[1].abs());
    let [x, _, z] = axes.into_iter().min_by(level).unwrap_or([1.0, 0.0, 0.0]);
    let forward = scale([x, 0.0, z], 1.0 / x.hypot(z));
    [forward, UP, cross(forward, UP)]
}

/// Something that a body ran into.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Surface {
    /// Which way it faces.
    normal: Vec3,
    /// Which obstacle it belongs to.
    index: usize,
}

impl Surface {
    fn is_ground(&self) -> bool {
        self.normal[1] > GROUND_MIN_UP
    }

    fn is_wall(&self) -> bool {
        self.normal[1].abs() <= GROUND_MIN_UP
    }
}

/// A body among the blocks of some sub-levels, which hold still.
struct Room<'a> {
    body: &'a Body,
    solids: &'a [Solid],
}

impl<'a> Room<'a> {
    fn new(body: &'a Body, solids: &'a [Solid]) -> Self {
        Self { body, solids }
    }

    /// Everything on the way of a body whose feet are here.
    fn contacts(&self, feet: Vec3, way: Vec3) -> impl Iterator<Item = (Contact, usize)> {
        let (side, tall) = (self.body.width / 2.0, self.body.height / 2.0);
        self.solids.iter().flat_map(move |solid| {
            let body = Turned {
                center: add(feet, scale(UP, tall)),
                half: [side, tall, side],
                axes: solid.heading,
            };
            let blocks = solid.blocks.iter();
            blocks.filter_map(move |block| Some((contact(&body, block, way)?, solid.index)))
        })
    }

    /// What the body is in the deepest, and how deep.
    fn deepest(&self, feet: Vec3) -> Option<(f64, Surface)> {
        let inside = self.contacts(feet, [0.0; 3]).filter_map(|(it, index)| {
            let Contact::Overlap { depth, normal } = it else {
                return None;
            };
            Some((depth, Surface { normal, index }))
        });
        inside.max_by(|(a, _), (b, _)| a.total_cmp(b))
    }

    /// Goes as far as it can. Then also gives the rest of the way, and what is in it.
    ///
    /// What the body is in already does not stop it, or it could never get out.
    fn go(&self, feet: Vec3, way: Vec3) -> (Vec3, Option<(Vec3, Surface)>) {
        let ahead = self.contacts(feet, way).filter_map(|(it, index)| {
            let Contact::Meet { part, normal } = it else {
                return None;
            };
            Some((part, Surface { normal, index }))
        });
        let Some((part, surface)) = ahead.min_by(|(a, _), (b, _)| a.total_cmp(b)) else {
            return (add(feet, way), None);
        };
        let part = (part + SKIN / dot(way, surface.normal)).max(0.0);
        let rest = scale(way, 1.0 - part);
        (add(feet, scale(way, part)), Some((rest, surface)))
    }

    /// The ground that the body stands on.
    fn ground(&self, feet: Vec3) -> Option<Surface> {
        let (_, stop) = self.go(feet, scale(UP, -GROUND_REACH));
        stop.map(|(_, it)| it).filter(Surface::is_ground)
    }

    /// Moves the body out of all it is in, the deepest first.
    fn push_out(&self, mut feet: Vec3, met: &mut Vec<Surface>) -> Vec3 {
        for _ in 0..ROUNDS {
            let Some((depth, surface)) = self.deepest(feet) else {
                break;
            };
            let out = depth + SKIN;
            // Straight up from the ground, or it would creep downhill.
            feet = add(
                feet,
                if surface.is_ground() {
                    scale(UP, out / surface.normal[1])
                } else {
                    scale(surface.normal, out)
                },
            );
            note(met, surface);
        }
        feet
    }

    /// Goes on along whatever is in the way.
    fn slide(&self, mut feet: Vec3, mut way: Vec3, met: &mut Vec<Surface>) -> Vec3 {
        let mut hit = Vec::new();
        for _ in 0..ROUNDS {
            if length(way) < STILL {
                break;
            }
            let (there, stop) = self.go(feet, way);
            feet = there;
            let Some((rest, surface)) = stop else {
                break;
            };
            note(met, surface);
            hit.push(surface);
            way = aside(rest, &hit);
        }
        feet
    }

    /// Goes along the ground, and up a step if that gets it further. Also gives the obstacle whose
    /// ground it is on then.
    fn walk(
        &self,
        feet: Vec3,
        way: Vec3,
        may_step: bool,
        met: &mut Vec<Surface>,
    ) -> (Vec3, Option<usize>) {
        let falling = way[1] <= 0.0;
        let ground = falling.then(|| self.ground(feet)).flatten();
        let way = ground.map_or(way, |it| level_with(way, it.normal));
        let mut hit = Vec::new();
        let there = self.slide(feet, way, &mut hit);
        let wall = hit.iter().find(|it| it.is_wall());
        if (may_step || ground.is_some())
            && let Some(wall) = wall
            && let Some((top, surface)) = self.step_up(feet, way, wall.normal)
            && dot(sub(top, there), way) > SKIN * length(way)
        {
            note(met, surface);
            return (top, Some(surface.index));
        }
        let landed = hit.iter().copied().find(Surface::is_ground);
        for surface in ground.into_iter().chain(hit) {
            note(met, surface);
        }
        (there, landed.or(ground).map(|it| it.index))
    }

    /// Where the body is after going up along a wall, on its way, and down again. `None` if there
    /// is no ground.
    fn step_up(&self, feet: Vec3, way: Vec3, wall: Vec3) -> Option<(Vec3, Surface)> {
        let up = sub(UP, scale(wall, wall[1]));
        let (high, _) = self.go(feet, scale(up, self.body.step / length(up)));
        let over = self.slide(high, way, &mut Vec::new());
        let (top, stop) = self.go(over, [0.0, feet[1] - over[1], 0.0]);
        let (_, surface) = stop?;
        surface.is_ground().then_some((top, surface))
    }
}

/// Adds a surface, once.
fn note(met: &mut Vec<Surface>, surface: Surface) {
    if !met.contains(&surface) {
        met.push(surface);
    }
}

/// The same way over the ground, but as steep as the ground is.
fn level_with(way: Vec3, ground: Vec3) -> Vec3 {
    let rise = -(way[0] * ground[0] + way[2] * ground[2]) / ground[1];
    [way[0], rise, way[2]]
}

/// What is left of a way that ran into the last of these surfaces, after all the others.
fn aside(way: Vec3, hit: &[Surface]) -> Vec3 {
    let into = |way: Vec3, it: &Surface| dot(way, it.normal) < -STILL;
    let Some((last, others)) = hit.split_last() else {
        return way;
    };
    let mut way = if !into(way, last) {
        way
    } else if last.is_ground() {
        level_with(way, last.normal)
    } else {
        sub(way, scale(last.normal, dot(way, last.normal)))
    };
    for other in others {
        if into(way, other) {
            // Between two surfaces only the line where they meet is free.
            let line = cross(last.normal, other.normal);
            let squared = dot(line, line);
            if squared < PARALLEL {
                return [0.0; 3];
            }
            way = scale(line, dot(way, line) / squared);
        }
    }
    if hit.iter().any(|it| into(way, it)) {
        [0.0; 3]
    } else {
        way
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sublevel::Uuid;
    use std::ops::Range;

    /// Where the plot is. The blocks turn about its corner, which is at the origin of the world.
    const PLOT: f64 = 20_480_000.0;
    const NEAR: f64 = 1e-4;
    /// How far a body on the ground falls in a tick.
    const GRAVITY: f64 = -0.0784;
    const PLAYER: Body = Body {
        feet: [0.0; 3],
        width: 0.6,
        height: 1.8,
        step: 0.6,
        on_ground: false,
    };

    fn at(feet: Vec3) -> Body {
        Body { feet, ..PLAYER }
    }

    fn turned(axis: Vec3, degrees: f64) -> Pose {
        let half = degrees.to_radians() / 2.0;
        let [x, y, z] = scale(axis, half.sin());
        Pose {
            position: [0.0; 3],
            orientation: [x, y, z, half.cos()],
            rotation_point: [PLOT, 0.0, PLOT],
        }
    }

    fn level() -> Pose {
        turned(UP, 0.0)
    }

    fn moved(position: Vec3) -> Pose {
        Pose {
            position,
            ..level()
        }
    }

    fn cuboid(min: Vec3, max: Vec3) -> Corners {
        let plot = [PLOT, 0.0, PLOT];
        [add(plot, min), add(plot, max)]
    }

    fn cubes(x: Range<i32>, y: Range<i32>, z: Range<i32>) -> Vec<Corners> {
        let mut boxes = Vec::new();
        for x in x {
            for y in y.clone() {
                for z in z.clone() {
                    let corner = [x, y, z].map(f64::from);
                    boxes.push(cuboid(corner, add(corner, [1.0; 3])));
                }
            }
        }
        boxes
    }

    fn moving(last_pose: Pose, pose: Pose, boxes: Vec<Corners>) -> Obstacle {
        Obstacle {
            last_pose,
            pose,
            boxes,
        }
    }

    fn still(pose: Pose, boxes: Vec<Corners>) -> Obstacle {
        moving(pose, pose, boxes)
    }

    /// A floor whose top is at y = 1, and more boxes.
    fn floor_and(more: Vec<Corners>) -> [Obstacle; 1] {
        let mut boxes = cubes(-6..12, 0..1, -6..6);
        boxes.extend(more);
        [still(level(), boxes)]
    }

    /// Moves a body for some ticks, and gives what became of the last one.
    fn run(body: &mut Body, motion: Vec3, ticks: u32, obstacles: &[Obstacle]) -> Outcome {
        let mut riding = None;
        let mut last = None;
        for _ in 0..ticks {
            let outcome = collide(body, motion, riding, obstacles);
            body.feet = add(body.feet, add(outcome.motion, outcome.carried));
            body.on_ground = outcome.on_ground;
            riding = outcome.riding;
            last = Some(outcome);
        }
        last.unwrap()
    }

    #[track_caller]
    fn assert_near(actual: Vec3, expected: Vec3) {
        assert!(
            distance(actual, expected) < NEAR,
            "{actual:?} is not {expected:?}"
        );
    }

    fn distance(a: Vec3, b: Vec3) -> f64 {
        length(sub(a, b))
    }

    #[test]
    fn a_body_fits_below_a_roof_that_is_higher_than_it() {
        // The roof is this high above the floor, whose top is at y = 1.
        let fits_below = |height: f64, feet: Vec3| {
            let roof = cuboid([-1.0, 1.0 + height, -1.0], [2.0, 2.0 + height, 2.0]);
            fits(&at(feet), &floor_and(vec![roof]))
        };
        let floor = [0.5, 1.0, 0.5];
        assert!(fits_below(1.81, floor));
        assert!(!fits_below(1.79, floor));
        // Beside the roof there is room.
        assert!(fits_below(1.79, [2.5, 1.0, 0.5]));
        // What is only touched at the side does not count.
        assert!(fits_below(1.79, [2.28, 1.0, 0.5]));
    }

    #[test]
    fn it_can_be_held_to_an_edge() {
        let body = at([0.5, 1.0, 0.5]);
        let deck = |pose| [still(pose, cubes(0..1, 0..1, 0..1))];
        let hold = |motion| hold_to_edge(&body, motion, 0, &deck(level()));
        // Its box may stick out until only 0.05 blocks of it are left over the block.
        assert_near(hold([0.7, -0.1, 0.0]), [0.7, -0.1, 0.0]);
        assert_near(hold([0.8, -0.1, 0.0]), [0.7, -0.1, 0.0]);
        assert_near(hold([0.0, -0.1, -5.0]), [0.0, -0.1, -0.7]);
        // It can still go along the edge.
        assert_near(hold([0.8, -0.1, 0.3]), [0.7, -0.1, 0.3]);
        // A jump goes where it wants.
        assert_near(hold([5.0, 0.1, 0.0]), [5.0, 0.1, 0.0]);

        // A lower deck is ground only if one can step up from it again.
        for (depth, far) in [(0.5, 2.0), (0.7, 0.7)] {
            let mut lower = cubes(1..5, 0..1, 0..1);
            for corners in &mut lower {
                corners[1][1] -= depth;
            }
            let decks = [still(level(), [cubes(0..1, 0..1, 0..1), lower].concat())];
            let motion = hold_to_edge(&body, [2.0, 0.0, 0.0], 0, &decks);
            assert_near(motion, [far, 0.0, 0.0]);
        }

        // In the air nothing holds it.
        let falling = at([0.5, 2.0, 0.5]);
        let motion = hold_to_edge(&falling, [5.0, -0.1, 0.0], 0, &deck(level()));
        assert_near(motion, [5.0, -0.1, 0.0]);
    }

    #[test]
    fn it_lands_on_flat_ground_and_stays() {
        let floor = floor_and(vec![]);
        let mut body = at([0.2, 1.5, 0.1]);
        let landing = run(&mut body, [0.0, -1.0, 0.0], 1, &floor);
        assert_near(body.feet, [0.2, 1.0, 0.1]);
        assert!(landing.on_ground && !landing.hit_wall());
        assert_eq!((landing.riding, landing.carried), (Some(0), [0.0; 3]));
        assert_eq!(landing.slow([0.1, -1.0, 0.0]), [0.1, 0.0, 0.0]);

        let landed = body.feet;
        assert!(run(&mut body, [0.0, GRAVITY, 0.0], 100, &floor).on_ground);
        assert!(distance(body.feet, landed) < 1e-7);
    }

    #[test]
    fn it_does_not_catch_on_the_seam_between_two_blocks() {
        let floor = floor_and(vec![]);
        let mut body = at([0.5, 1.0, 0.5]);
        for _ in 0..50 {
            let outcome = run(&mut body, [0.2, GRAVITY, 0.01], 1, &floor);
            assert!(outcome.on_ground && !outcome.hit_wall());
        }
        assert_near(body.feet, [10.5, 1.0, 1.0]);
    }

    #[test]
    fn it_slides_along_a_wall() {
        let room = floor_and(cubes(3..4, 1..4, -6..6));
        let mut body = at([2.5, 1.0, 0.5]);
        let outcome = run(&mut body, [1.0, GRAVITY, 0.5], 1, &room);
        assert_near(body.feet, [2.7, 1.0, 1.0]);
        assert!(outcome.on_ground && outcome.hit_wall());
        assert_near(outcome.slow([1.0, GRAVITY, 0.5]), [0.0, 0.0, 0.5]);
    }

    #[test]
    fn it_stops_in_a_corner() {
        let mut walls = cubes(3..4, 1..4, -6..6);
        walls.extend(cubes(-6..4, 1..4, 2..3));
        let mut body = at([2.5, 1.0, 1.5]);
        run(&mut body, [1.0, GRAVITY, 0.8], 3, &floor_and(walls));
        assert_near(body.feet, [2.7, 1.0, 1.7]);
    }

    #[test]
    fn it_passes_the_edge_of_a_block_that_is_not_on_its_way() {
        let block = [still(level(), cubes(0..1, 0..1, 0..1))];
        // In the first substep it goes past the block in x, and only then reaches it in z.
        let mut body = at([-0.6, 0.0, -1.2]);
        run(&mut body, [24.0, 0.0, 8.0], 1, &block);
        assert_near(body.feet, [23.4, 0.0, 6.8]);
    }

    #[test]
    fn a_slope_of_30_degrees_is_ground() {
        let slope = [still(
            turned([0.0, 0.0, 1.0], 30.0),
            cubes(-10..10, 0..1, -2..2),
        )];
        let mut body = at([0.0, 3.0, 0.0]);
        assert!(run(&mut body, [0.0, -3.0, 0.0], 1, &slope).on_ground);
        let start = body.feet;
        assert!(run(&mut body, [0.0, GRAVITY, 0.0], 100, &slope).on_ground);
        assert!(distance(body.feet, start) < 1e-6);

        // Downhill it stays on the ground, although it falls slower than the ground.
        let rise = 30.0_f64.to_radians().tan();
        for (step, x) in [(0.2, 2.0), (-0.2, -2.0)] {
            body.feet = start;
            for _ in 0..10 {
                let outcome = run(&mut body, [step, GRAVITY, 0.0], 1, &slope);
                assert!(outcome.on_ground && !outcome.hit_wall());
            }
            assert_near(body.feet, add(start, [x, x * rise, 0.0]));
        }
    }

    #[test]
    fn it_slides_down_a_slope_of_50_degrees() {
        let slope = [still(
            turned([0.0, 0.0, 1.0], 50.0),
            cubes(-10..10, 0..1, -2..2),
        )];
        let mut body = at([0.0, 3.0, 0.0]);
        let outcome = run(&mut body, [0.0, -3.0, 0.0], 1, &slope);
        assert!(!outcome.on_ground && outcome.hit_wall());
        assert_eq!(outcome.riding, None);
        assert!(body.feet[0] < -0.4 && body.feet[1] < 1.9, "{body:?}");
        let (sin, cos) = 50.0_f64.to_radians().sin_cos();
        let slowed = outcome.slow([0.0, -1.0, 0.0]);
        assert_near(slowed, [-sin * cos, -sin * sin, 0.0]);
    }

    #[test]
    fn it_goes_up_a_step_only_from_the_ground() {
        let slab = floor_and(vec![cuboid([2.0, 1.0, -6.0], [5.0, 1.5, 6.0])]);
        let mut body = at([1.2, 1.0, 0.5]);
        assert!(run(&mut body, [0.2, GRAVITY, 0.0], 10, &slab).on_ground);
        assert!(distance(body.feet, [3.2, 1.5, 0.5]) < 1e-3, "{body:?}");

        let mut body = at([1.2, 1.2, 0.5]);
        run(&mut body, [1.0, 0.0, 0.0], 1, &slab);
        assert_near(body.feet, [1.7, 1.2, 0.5]);

        let block = floor_and(cubes(2..5, 1..2, -6..6));
        let mut body = at([1.2, 1.0, 0.5]);
        assert!(run(&mut body, [0.2, GRAVITY, 0.0], 10, &block).hit_wall());
        assert_near(body.feet, [1.7, 1.0, 0.5]);
    }

    #[test]
    fn it_does_not_step_up_under_a_low_ceiling() {
        let mut boxes = vec![cuboid([2.0, 1.0, -6.0], [5.0, 1.5, 6.0])];
        boxes.extend(cubes(-6..12, 3..4, -6..6));
        let mut body = at([1.2, 1.0, 0.5]);
        run(&mut body, [0.2, GRAVITY, 0.0], 10, &floor_and(boxes));
        assert_near(body.feet, [1.7, 1.0, 0.5]);
    }

    #[test]
    fn a_ceiling_ends_a_jump() {
        let ceiling = [still(level(), cubes(-3..3, 4..5, -3..3))];
        let mut body = at([0.0, 1.0, 0.0]);
        let outcome = run(&mut body, [0.1, 2.0, 0.0], 1, &ceiling);
        assert_near(body.feet, [0.1, 2.2, 0.0]);
        assert!(!outcome.on_ground && !outcome.hit_wall());
        assert_near(outcome.slow([0.1, 0.4, 0.0]), [0.1, 0.0, 0.0]);
    }

    #[test]
    fn it_does_not_fall_through_a_thin_floor() {
        let carpet = [still(
            level(),
            vec![cuboid([0.0; 3], [1.0, 1.0 / 16.0, 1.0])],
        )];
        let mut body = at([0.5, 50.0, 0.5]);
        assert!(run(&mut body, [0.0, -60.0, 0.0], 1, &carpet).on_ground);
        assert_near(body.feet, [0.5, 1.0 / 16.0, 0.5]);
    }

    #[test]
    fn a_turning_wall_pushes_it_aside() {
        let wall = cubes(1..2, 0..3, -6..6);
        let after = turned(UP, -20.0);
        let mut body = at([0.6, 0.0, 3.0]);
        let turning = [moving(level(), after, wall)];
        let outcome = run(&mut body, [0.0; 3], 1, &turning);
        let normal = after.direction_to_world([1.0, 0.0, 0.0]);
        let gap = 1.0 - dot(body.feet, normal) - 0.3;
        assert!((0.0..0.05).contains(&gap), "{gap}");
        assert_eq!((outcome.riding, body.feet[1]), (None, 0.0));
    }

    #[test]
    fn its_box_turns_with_the_wall() {
        let pose = turned(UP, 45.0);
        let wall = [still(pose, cubes(2..3, 0..3, -6..6))];
        let normal = pose.direction_to_world([1.0, 0.0, 0.0]);
        let mut body = at([0.0; 3]);
        run(&mut body, scale(normal, 3.0), 1, &wall);
        assert_near(body.feet, scale(normal, 1.7));
    }

    #[test]
    fn a_moving_wall_pushes_it_and_a_rising_floor_lifts_it() {
        let to = moved([-1.0, 0.0, 0.0]);
        let wall = [moving(level(), to, cubes(1..2, 0..3, -3..3))];
        let mut body = at([0.0; 3]);
        let outcome = run(&mut body, [0.0; 3], 1, &wall);
        assert_near(body.feet, [-0.3, 0.0, 0.0]);
        assert_eq!((outcome.riding, outcome.carried), (None, [0.0; 3]));

        let to = moved([0.0, 0.5, 0.0]);
        let floor = [moving(level(), to, cubes(-3..3, -1..0, -3..3))];
        let mut body = at([0.0, 0.1, 0.0]);
        let outcome = run(&mut body, [0.0; 3], 1, &floor);
        assert_near(body.feet, [0.0, 0.5, 0.0]);
        assert_eq!((outcome.riding, outcome.on_ground), (Some(0), true));
    }

    #[test]
    fn it_keeps_its_place_on_a_floor_that_moves_and_turns() {
        let pose = |tick: i32| Pose {
            position: [0.3, 0.05, -0.2].map(|axis| axis * f64::from(tick)),
            ..turned(UP, 4.5 * f64::from(tick))
        };
        let mut body = at([1.7, 1.0, -0.8]);
        let start = level().point_to_local(body.feet);
        let mut riding = Some(0);
        for tick in 0..200 {
            let floor = cubes(-3..3, 0..1, -3..3);
            let floor = [moving(pose(tick), pose(tick + 1), floor)];
            let outcome = collide(&body, [0.0, GRAVITY, 0.0], riding, &floor);
            assert!(outcome.on_ground && length(outcome.motion) < NEAR);
            body.feet = add(body.feet, add(outcome.motion, outcome.carried));
            riding = outcome.riding;
        }
        assert_eq!(riding, Some(0));
        let place = pose(200).point_to_local(body.feet);
        assert!(distance(place, start) < 1e-3, "{place:?}");
    }

    #[test]
    fn it_rides_on_while_it_jumps_until_no_block_is_near() {
        let to = moved([1.0, 0.0, 0.0]);
        let mut floor = [moving(level(), to, cubes(-3..3, 0..1, -3..3))];
        let body = at([0.0, 2.0, 0.0]);
        let jump = [0.0, 0.1, 0.0];
        let outcome = collide(&body, jump, Some(0), &floor);
        assert_near(outcome.carried, [1.0, 0.0, 0.0]);
        assert_near(outcome.motion, jump);
        assert_eq!((outcome.riding, outcome.on_ground), (Some(0), false));

        assert_eq!(collide(&body, jump, None, &floor).carried, [0.0; 3]);
        floor[0].boxes.clear();
        let outcome = collide(&body, jump, Some(0), &floor);
        assert_near(outcome.carried, [1.0, 0.0, 0.0]);
        assert_eq!(outcome.riding, None);
    }

    /// Every block is a full cube.
    struct Full;

    impl Shapes for Full {
        fn boxes(&self, _: [i32; 3]) -> Vec<Corners> {
            vec![[[0.0; 3], [1.0; 3]]]
        }
    }

    #[test]
    fn only_blocks_near_the_body_count() {
        let plot = PLOT as i32;
        let mut deck = SubLevel::new(Uuid(1), level(), level(), 0);
        let count = |deck: &SubLevel, feet: Vec3, motion: Vec3| {
            let near = Obstacle::near(deck, &at(feet), motion, &Full);
            near.boxes.len()
        };
        assert_eq!(count(&deck, [0.5, 1.0, 0.5], [0.0; 3]), 0);
        deck.bounds = Bounds::new([plot - 9, 0, plot - 9], [plot + 9, 0, plot + 9]);
        assert_eq!(count(&deck, [0.5, 1.0, 0.5], [0.0; 3]), 9);
        assert_eq!(count(&deck, [0.5, 1.0, 0.5], [2.0, 0.0, 0.0]), 15);
        assert_eq!(count(&deck, [0.5, 9.0, 0.5], [0.0; 3]), 0);
        assert_eq!(count(&deck, [0.5, 9.0, 0.5], [0.0, -8.0, 0.0]), 9);

        let far = moved([1000.0, 0.0, 0.0]);
        assert_eq!(around(&PLAYER, [0.0; 3], [level(), far]), None);
    }
}
