//! Everything this mod knows about the server it is connected to.
//!
//! It is used on the game thread, in packet order (DECISIONS.md, D-11).

use crate::chunks;
use crate::debug;
use crate::entities::Entities;
use crate::gizmo::Gizmo;
use crate::pick::{self, LevelShapes};
use crate::places;
use crate::player;
use crate::render::blocks::{BlockRenderer, fluid_in, stops_rain};
use crate::render::target::TargetRenderer;
use crate::settings;
use crate::udp::Udp;
use log::Level;
use mod_api::{
    BlockShapeKind, BlockState, CameraEntity, CameraType, ClientHost, ClipBlock, ClipFluid,
    ClipOutcome, CollisionContext, CrosshairTarget, EntityRef, FogType, PlayerRef,
    WorldDrawContext, WorldRenderView,
};
use sable_core::ambience::Puff;
use sable_core::camera::{self, Turning};
use sable_core::fluids::{self, Liquid};
use sable_core::freeze::{Freeze, Step};
use sable_core::plot::{Bounds, PlotCoord};
use sable_core::pose::Pose;
use sable_core::punch::{Punch, punch};
use sable_core::raycast::look_direction;
use sable_core::rider;
use sable_core::roofs::roofs;
use sable_core::seat::{Outside, SeatView};
use sable_core::sublevel::{SubLevel, SubLevels};
use sable_core::vec3::{Vec3, add, scale, sub};
use sable_core::walker::{End, Walker};
use sable_protocol::channel;
use sable_protocol::{Clientbound, Serverbound};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Most messages to remember so as to log each only once.
const LOGGED_ONCE: usize = 64;
/// Client ticks between two lines of the trace: five seconds.
const TRACE_INTERVAL: u32 = 100;

/// The state of one connection.
#[derive(Default)]
pub struct Connection {
    levels: SubLevels,
    /// The dimension the last chunk was in.
    dimension: String,
    blocks: BlockRenderer,
    targets: TargetRenderer,
    entities: Entities,
    /// The plot of what the player sits on.
    seat: Option<PlotCoord>,
    /// What the player sees from there.
    pub view: SeatView,
    freeze: Freeze,
    /// The player's own movement among the sub-levels.
    pub walker: Walker,
    turning: Turning,
    /// What the player does in gizmo mode.
    pub gizmo: Gizmo,
    /// The connection for snapshots, beside the one for everything.
    udp: Option<Udp>,
    /// Whether the last snapshot came over it.
    over_udp: bool,
    /// The block states seen in the rain, and whether they stop it.
    stops_rain: HashMap<BlockState, bool>,
    logged: HashSet<String>,
    ticks: u32,
}

impl Connection {
    /// Handles one custom payload. Channels of other mods are ignored.
    pub fn receive(&mut self, host: &dyn ClientHost, id: &str, payload: &[u8]) {
        if !id.starts_with(channel::NAMESPACE) {
            return;
        }
        let Some(channel) = channel::by_id(id) else {
            self.warn_once(format!("ignoring {id}, which Sable 2.0.7 does not have"));
            return;
        };
        self.info_once(format!("receiving {id}"));
        self.over_udp &= channel != channel::SNAPSHOT;
        // One bad payload costs only itself.
        match Clientbound::decode(channel, payload) {
            Ok(Some(Clientbound::FreezePlayer(id, anchor))) => self.freeze.start(id, anchor),
            Ok(Some(Clientbound::UdpActivation(token))) => {
                let wanted = settings::UDP.is_on(host);
                self.udp = wanted.then(|| Udp::start(token)).flatten();
            }
            Ok(Some(Clientbound::EnterGizmo)) => self.gizmo.ask_for(),
            Ok(Some(payload)) => {
                if let Err(error) = payload.apply(&mut self.levels) {
                    self.warn_once(format!("dropped part of a payload on {id}: {error}"));
                }
            }
            Ok(None) => {}
            Err(error) => self.warn_once(format!("dropped a payload on {id}: {error}")),
        }
        chunks::drop_all(self.levels.take_released());
    }

    /// Takes what came over UDP since the last tick.
    pub fn receive_udp(&mut self) {
        let Some(udp) = &mut self.udp else {
            return;
        };
        let Some(received) = udp.poll() else {
            self.udp = None;
            self.warn_once("no snapshots over UDP any more, only over TCP".to_owned());
            return;
        };
        if self.levels.iter().next().is_none() {
            // It can be late, and about the dimension that the player has just left. The clock
            // would then wait for a tick that the new one reaches much later.
            return;
        }
        for state in received {
            match state {
                Ok(state) => {
                    self.info_once("receiving snapshots over UDP".to_owned());
                    self.over_udp = true;
                    if let Err(error) = state.apply(&mut self.levels) {
                        self.warn_once(format!("dropped part of a datagram: {error}"));
                    }
                }
                Err(error) => self.warn_once(format!("dropped a datagram: {error}")),
            }
        }
    }

    /// Forgets every sub-level, because the dimension or the connection ends.
    pub fn forget_sub_levels(&mut self) {
        self.levels.clear();
        places::update(&self.levels);
        places::set_roofs(BTreeMap::new());
        self.targets = TargetRenderer::default();
        self.walker = Walker::default();
        self.seat = None;
        places::set_seat(None);
        chunks::drop_all(self.levels.take_released());
    }

    /// The game has a chunk now.
    pub fn chunk_arrived(&mut self, dimension: &str, [x, z]: [i32; 2]) {
        let owned = self.levels.own_chunk(x, z);
        chunks::arrived((x, z), owned);
        if owned {
            dimension.clone_into(&mut self.dimension);
            self.blocks.chunk_changed((x, z));
        }
    }

    /// The game has another block now.
    pub fn block_changed(&mut self, position: [i32; 3]) {
        self.blocks.block_changed(position);
    }

    /// Models from before now are of no use.
    pub fn resources_reloaded(&mut self) {
        self.blocks = BlockRenderer::default();
    }

    /// Finds where sub-levels keep the rain off around the camera.
    pub fn keep_rain_off(&mut self, host: &dyn ClientHost, camera: Vec3, raining: bool) {
        let level = host.level(&self.dimension).filter(|_| raining);
        let found = level.map(|level| {
            let known = &mut self.stops_rain;
            roofs(&self.levels, camera, |position| {
                let state = level.block_state(host, position);
                state.is_some_and(|state| {
                    let known = known.entry(state);
                    *known.or_insert_with(|| stops_rain(state, host))
                })
            })
        });
        places::set_roofs(found.unwrap_or_default());
    }

    /// The water or lava of a sub-level that a point in the world is in.
    pub fn submersion(&self, host: &dyn ClientHost, point: Vec3) -> Option<FogType> {
        let level = host.level(&self.dimension)?;
        let liquid = self.levels.iter().find_map(|(_, sub_level)| {
            let local = sub_level.pose().point_to_local(point);
            let block = local.map(|axis| axis.floor() as i32);
            sub_level.bounds?.overlap(Bounds::new(block, block)?)?;
            fluids::fluid_at(local, |at| fluid_in(level.block_state(host, at)?, host))
        });
        Some(match liquid? {
            Liquid::Water => FogType::Water,
            Liquid::Lava => FogType::Lava,
        })
    }

    /// The game is about to outline a block. Returns whether it is in a sub-level, where this mod
    /// draws the outline.
    pub fn outline(&mut self, block: [i32; 3]) -> bool {
        let in_sub_level = self.is_in_sub_level(block);
        if in_sub_level {
            self.targets.outline(block);
        }
        in_sub_level
    }

    /// The entity `breaker` has cracked a block this far.
    pub fn cracked(&mut self, breaker: i32, block: [i32; 3], progress: i32) {
        // A crack elsewhere takes the last one of this breaker away.
        let progress = if self.is_in_sub_level(block) {
            progress
        } else {
            -1
        };
        self.targets.cracks.set(breaker, block, progress);
    }

    fn is_in_sub_level(&self, [x, _, z]: [i32; 3]) -> bool {
        let plot = PlotCoord::from_chunk(x >> 4, z >> 4);
        plot.is_some_and(|plot| self.levels.get(plot).is_some())
    }

    /// Draws every sub-level.
    pub fn draw(
        &mut self,
        host: &dyn ClientHost,
        view: &WorldRenderView<'_>,
        hitboxes: bool,
        draw: &mut dyn WorldDrawContext,
    ) {
        let (levels, dimension) = (&self.levels, &self.dimension);
        let partial_tick = f64::from(view.partial_tick);
        let camera = view.camera_position();
        self.blocks.draw(levels, partial_tick, camera, draw);
        self.targets
            .draw(levels, dimension, host, partial_tick, draw);
        if hitboxes {
            debug::draw_boxes(levels, partial_tick, draw);
        }
        self.gizmo.draw(levels, host, view, draw);
    }

    /// What to show on the debug screen.
    pub fn debug_lines(&self) -> Vec<String> {
        debug::lines(&self.levels, self.over_udp)
    }

    /// Moves the sub-level that the player drags in gizmo mode.
    pub fn drag_gizmo(&mut self) -> Option<Serverbound> {
        self.gizmo.drag(&self.levels)
    }

    /// What to tell the server when the player hits the block that they look at. Java leaves out
    /// blocks that are gone at once, which is every block for a creative player.
    pub fn punch(&self, host: &dyn ClientHost) -> Option<Serverbound> {
        let player = host.local_player()?;
        let abilities = player.abilities(host)?;
        if abilities.instabuild || !abilities.may_build {
            return None;
        }
        let CrosshairTarget::Block { pos, hit, .. } = host.crosshair_target()? else {
            return None;
        };
        let block = [pos.x, pos.y, pos.z];
        let look = look_direction(player.entity().rotation(host)?);
        let riding = self.walker.riding();
        let Punch { offset, direction } = punch(block, hit.point, look, riding, &self.levels)?;
        Some(Serverbound::Punch {
            block,
            offset,
            direction,
        })
    }

    /// What the crosshair points at, if the game has `found` this without sub-levels.
    pub fn pick(
        &self,
        host: &dyn ClientHost,
        eye: [f64; 3],
        partial_tick: f64,
        found: Option<CrosshairTarget>,
    ) -> Option<CrosshairTarget> {
        let (levels, dimension) = (&self.levels, &self.dimension);
        let shift = self.camera_shift(host, partial_tick).unwrap_or_default();
        let eye = add(eye, shift);
        pick::target(levels, dimension, host, eye, partial_tick, found).or(found)
    }

    /// The sub-level that the player sits on.
    fn sits_on(&self) -> Option<&SubLevel> {
        self.levels.get(self.seat?)
    }

    /// The sub-level that the player stands or sits on.
    fn ridden(&self) -> Option<&SubLevel> {
        let seat = self.sits_on();
        seat.or_else(|| self.levels.by_id(self.walker.riding()?))
    }

    /// The player is about to tick. Moves what they sit on before the game puts them onto it.
    pub fn seat_player(&mut self, host: &mut dyn ClientHost, player: PlayerRef) {
        let vehicle = player.entity().vehicle(host);
        let before = self.seat;
        self.seat = vehicle.and_then(|vehicle| {
            self.entities.update(&self.levels, &self.dimension, host);
            self.entities.plot_of(vehicle)
        });
        // After that, `look` does it in each frame.
        if self.seat != before {
            places::set_seat(self.sits_on().map(|it| *it.pose()));
        }
    }

    /// The yaw and pitch to give the player in this frame. `None` leaves them as they are.
    pub fn look(&mut self, host: &dyn ClientHost, partial_tick: f64) -> Option<[f32; 2]> {
        let look = host.local_player()?.entity().rotation(host)?;
        let drawn = |it: &SubLevel| (it.id, it.render_pose(partial_tick));
        let seat = self.sits_on().map(drawn);
        if let Some((_, pose)) = seat {
            // The look of this frame leaves with the next packets.
            places::set_seat(Some(pose));
        }
        if self.view.outside().is_some() {
            let behind = host.camera_type() == CameraType::ThirdPersonBack;
            if seat.is_none() || !behind {
                self.view.go_inside();
            }
            if seat.is_none() && behind {
                host.set_camera_type(CameraType::FirstPerson);
            }
        }
        let wanted = settings::TURN_WITH_SUB_LEVELS.is_on(host);
        let stands = self.ridden().filter(|_| wanted && seat.is_none());
        let stands = stands.map(drawn);
        let turn = self.turning.turn(stands);
        let follows = self.view.follows(wanted);
        let seated = self.view.frame(seat.filter(|_| follows), look);
        seated.or_else(|| (turn != 0.0).then(|| [look[0] + turn, look[1]]))
    }

    /// The player asks for the next camera. Returns the view from outside that is next. For `None`
    /// the game goes on to its own next one.
    pub fn next_view(&mut self, behind: bool) -> Option<Outside> {
        let seated = self.sits_on().is_some();
        self.view.cycle(behind, seated)
    }

    /// The yaw, pitch and roll of the camera in this frame. `None` if it does not tilt.
    pub fn camera_angles(&self, host: &dyn ClientHost, partial_tick: f64) -> Option<[f32; 3]> {
        viewer(host)?;
        let pose = self.sits_on()?.render_pose(partial_tick);
        self.view.angles(&pose)
    }

    /// Where the camera is in this frame, if the player sees their sub-level from outside.
    pub fn camera_outside(&self, host: &dyn ClientHost, partial_tick: f64) -> Option<Vec3> {
        self.view.outside()?;
        let player = viewer(host)?;
        let sub_level = self.sits_on()?;
        let pose = sub_level.render_pose(partial_tick);
        let look = match self.view.angles(&pose) {
            Some([yaw, pitch, _]) => [yaw, pitch],
            None => player.rotation(host)?,
        };
        let (middle, way) = (pose.position, scale(look_direction(look), -1.0));
        let far = self.view.distance(sub_level.bounds?, partial_tick);
        let level = host.level(&self.dimension)?;
        let room = camera::room_behind(middle, way, far, |from, to| {
            let context = CollisionContext::Entity(player);
            let hit = level.clip(host, from, to, ClipBlock::Visual, ClipFluid::None, context);
            match hit {
                Ok(ClipOutcome::Hit(hit)) => Some(hit.location),
                _ => None,
            }
        });
        let kind = BlockShapeKind::Visual;
        let shapes = LevelShapes { host, level, kind };
        let (levels, except) = (&self.levels, Some(sub_level.id));
        let room = camera::room_behind(middle, way, room, |from, to| {
            camera::hit_sub_level(from, to, levels, except, partial_tick, &shapes)
        });
        Some(add(middle, scale(way, room)))
    }

    /// How far to move the player's eye in this frame. `None` if the camera is not theirs, or if
    /// they do not ride a sub-level.
    pub fn camera_shift(&self, host: &dyn ClientHost, partial_tick: f64) -> Option<Vec3> {
        let ridden = self.ridden()?;
        let player = viewer(host)?;
        let eye = [0.0, player.eye_height(host)?, 0.0];
        let before = add(player.previous_position(host)?, eye);
        let now = add(player.position(host)?, eye);
        let seat = self
            .sits_on()
            .and_then(|_| player.vehicle(host)?.position(host));
        let above = seat.map_or([0.0; 3], |seat| sub(now, seat));
        Some(camera::shift(ridden, before, now, above, partial_tick))
    }

    /// How far behind the eye the camera can be, at most `most`.
    pub fn camera_distance(
        &self,
        host: &dyn ClientHost,
        entity: &CameraEntity,
        mirrored: bool,
        partial_tick: f32,
        most: f64,
    ) -> Option<f64> {
        let level = host.level(&self.dimension)?;
        let kind = BlockShapeKind::Visual;
        let shapes = LevelShapes { host, level, kind };
        let part = f64::from(partial_tick);
        let eye = [0, 1, 2].map(|axis| {
            let (from, to) = (entity.previous[axis], entity.position[axis]);
            from + (to - from) * part
        });
        let eye = add(eye, [0.0, f64::from(entity.eye_height), 0.0]);
        let eye = add(eye, self.camera_shift(host, part).unwrap_or_default());
        let yaw = entity.view_y_rot(partial_tick);
        let look = look_direction([yaw, entity.view_x_rot(partial_tick)]);
        let way = if mirrored { look } else { scale(look, -1.0) };
        let levels = &self.levels;
        Some(camera::room_behind(eye, way, most, |from, to| {
            camera::hit_sub_level(from, to, levels, None, part, &shapes)
        }))
    }

    /// Whether the player is held still.
    pub fn holds_player(&self) -> bool {
        self.freeze.holds()
    }

    /// Where to put the player, if the server has put them into a plot.
    pub fn out_of_plot(&self, position: Vec3) -> Option<Vec3> {
        rider::out_of_plot(position, &self.levels)
    }

    /// What takes the player's position into a plot for the server.
    pub fn reported_with(&self, feet: Vec3) -> Option<Pose> {
        self.walker.reported_with(feet, &self.levels)
    }

    /// What to do with the player, who is about to tick.
    pub fn player_tick(&mut self, host: &dyn ClientHost, player: PlayerRef) -> Step {
        let step = self.freeze.tick(&self.levels);
        if step == Step::Free {
            let (levels, dimension) = (&self.levels, &self.dimension);
            player::begin(&mut self.walker, levels, dimension, host, player);
        } else {
            self.walker = Walker::default();
        }
        step
    }

    /// What to do with the player, who has ticked.
    pub fn player_ticked(&mut self, host: &dyn ClientHost, player: PlayerRef) -> Option<End> {
        self.walker.end(player::state(host, player))
    }

    /// Moves every sub-level on by one client tick, before the game ticks.
    pub fn move_sub_levels(&mut self, ms_per_tick: f64) {
        self.levels.tick(ms_per_tick);
        places::update(&self.levels);
    }

    /// The flames and the smoke that blocks near the camera give off in this tick.
    pub fn puffs(&mut self, host: &dyn ClientHost) -> Vec<Puff> {
        let camera = host.camera();
        let puffs = camera.map(|it| self.blocks.puffs(&self.levels, it.position));
        puffs.unwrap_or_default()
    }

    /// Does the rest of a client tick, after the game has ticked.
    pub fn tick(&mut self, host: &mut dyn ClientHost) {
        self.entities.update(&self.levels, &self.dimension, host);
        self.blocks.update(&self.levels, &self.dimension, host);
        self.targets.cracks.tick();
        self.view.tick();
        self.ticks = self.ticks.wrapping_add(1);
        if self.ticks.is_multiple_of(TRACE_INTERVAL) && trace_wanted() {
            for (plot, sub_level) in self.levels.iter() {
                let (at, bounds) = (sub_level.pose().position, sub_level.bounds);
                log::info!("{plot:?} at {at:?}, {bounds:?}");
            }
        }
    }

    /// Logs that something works, the first time only.
    fn info_once(&mut self, message: String) {
        self.log_once(Level::Info, message);
    }

    /// Logs that something is wrong, the first time only.
    pub fn warn_once(&mut self, message: String) {
        self.log_once(Level::Warn, message);
    }

    // Snapshots come every tick, so a message about them would too.
    fn log_once(&mut self, level: Level, message: String) {
        if self.logged.len() < LOGGED_ONCE && !self.logged.contains(&message) {
            log::log!(level, "{message}");
            self.logged.insert(message);
        }
    }
}

/// The player, if the camera is theirs.
fn viewer(host: &dyn ClientHost) -> Option<EntityRef> {
    let player = host.local_player()?.entity();
    (host.camera_entity()? == player).then_some(player)
}

/// Whether to log where every sub-level is, for the in-game checks in TODO.md.
fn trace_wanted() -> bool {
    std::env::var_os("SABLE_SUNRISE_TRACE").is_some()
}
