//! Client-only port of Sable for Sunrise.
//!
//! This crate is the only one that touches the game or the NeoForge bridge. Keep anything that can
//! be tested without them in `sable-core` or `sable-protocol`: `cargo test` cannot run here, since
//! only `cargo sunrise-mod` can resolve the bridge.

pub mod bridge;
pub mod chunks;
mod connection;
mod entities;
mod pick;
pub mod places;
pub mod player;
mod render;
mod settings;
mod udp;

use connection::Connection;
use mod_api::{
    BlockHighlightEvent, CameraDistanceEvent, CameraPositionEvent, CameraSubmersionEvent,
    ClientBlockChangedEvent, ClientBreakProgressEvent, ClientChunkLoadEvent, ClientHost,
    ClientLevelLoadEvent, ClientPacketEvent, ClientParticleAddEvent, ClientPickEvent,
    ClientPlayerLoggingInEvent, ClientPlayerLoggingOutEvent, ClientReloadHost,
    ClientResourcesReloadedEvent, ClientTickPostEvent, ClientTickPreEvent, EntityMoveEvent, Flow,
    FogType, Hooks, HostSide, LivingTravelMovedEvent, LoopContext, LoopSide, MoveCause,
    MovementInput, MovementInputUpdateEvent, PlaySoundEvent, PlayerStaysOnGroundSurfaceEvent,
    PlayerTickPostEvent, PlayerTickPreEvent, RegisterRenderPipelinesEvent, Registrar,
    RegistrationContext, RenderFramePreEvent, StandaloneModelsEvent, SubmitCustomGeometryEvent,
    TickWeatherEffectsEvent,
};
use sable_core::freeze::Step;
use sable_core::session::Session;
use sable_core::vec3::add;
use sable_core::walker::{Headroom, Walker};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The entity id of nobody. It is -1 on the wire, which servers do not give out.
const NOBODY: u32 = u32::MAX;

struct Mod {
    session: Mutex<Session<Connection>>,
    /// The player whose tick it is, or `NOBODY`. Hooks for every moving entity read it, so it is
    /// not behind the lock.
    ticking: AtomicU32,
}

impl Mod {
    fn session(&self) -> MutexGuard<'_, Session<Connection>> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Does something with the player's movement, if it is this entity that moves.
    fn walk(&self, context: &dyn LoopContext, entity: u32, act: impl FnOnce(&mut Walker)) {
        let is_player = self.ticking.load(Ordering::Relaxed) == entity;
        if is_player
            && context.side() == LoopSide::Client
            && let Some(connection) = self.session().state()
        {
            act(&mut connection.walker);
        }
    }

    fn forget_sub_levels(&self) {
        if let Some(connection) = self.session().state() {
            connection.forget_sub_levels();
        }
    }
}

impl Default for Mod {
    fn default() -> Self {
        bridge::register_channels();
        Self {
            session: Mutex::default(),
            ticking: AtomicU32::new(NOBODY),
        }
    }
}

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        settings::register(registrar);
    }

    fn register_render_pipelines(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterRenderPipelinesEvent<'_>,
    ) {
        render::target::register(event);
    }

    fn standalone_models(&self, _: &RegistrationContext, event: &mut StandaloneModelsEvent<'_>) {
        render::blocks::register(event);
    }

    fn client_player_logging_in(&self, _: &mut dyn ClientHost, _: &mut ClientPlayerLoggingInEvent) {
        self.forget_sub_levels();
        self.session().start();
    }

    fn client_player_logging_out(
        &self,
        _: &mut dyn ClientHost,
        _: &mut ClientPlayerLoggingOutEvent,
    ) {
        self.forget_sub_levels();
        self.session().end();
    }

    fn client_level_load(&self, _: &mut dyn ClientHost, _: &mut ClientLevelLoadEvent<'_>) {
        self.forget_sub_levels();
    }

    fn client_chunk_load(&self, _: &mut dyn ClientHost, event: &mut ClientChunkLoadEvent<'_>) {
        if let Some(connection) = self.session().state() {
            connection.chunk_arrived(event.dimension, event.chunk);
        }
    }

    fn client_block_changed(&self, _: &dyn ClientHost, event: &mut ClientBlockChangedEvent<'_>) {
        if let Some(connection) = self.session().state() {
            connection.block_changed([event.pos.x, event.pos.y, event.pos.z]);
        }
    }

    fn client_resources_reloaded(
        &self,
        _: &dyn ClientReloadHost,
        _: &mut ClientResourcesReloadedEvent,
    ) {
        if let Some(connection) = self.session().state() {
            connection.resources_reloaded();
        }
    }

    fn client_packet(&self, host: &mut dyn ClientHost, event: &mut ClientPacketEvent<'_>) {
        if let Some(payload) = &event.packet.custom_payload
            && let Some(connection) = self.session().state()
        {
            connection.receive(host, payload.channel, payload.data);
        }
    }

    // Java moves sub-levels before entities too. So the player stands on them where they are drawn.
    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        player::report_with(None);
        player::set_headroom(None);
        if let Some(connection) = self.session().state() {
            connection.receive_udp();
        }
        if let Some(rate) = host.tick_rate()
            && let Some(connection) = self.session().state()
        {
            // Vanilla allows no rate below one.
            connection.move_sub_levels(1000.0 / f64::from(rate.tick_rate).max(1.0));
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        if let Some(connection) = self.session().state() {
            connection.tick(host);
        }
    }

    // Each tick moves the player by their velocity first and adds gravity to it afterwards. So a
    // player without velocity and input stays where they are.
    fn player_tick_pre(&self, host: HostSide<'_>, event: &mut PlayerTickPreEvent) {
        let HostSide::Client(host) = host else {
            return;
        };
        if host.local_player() != Some(event.player) {
            return;
        }
        let player = event.player.entity();
        let position = player.position(host);
        let world = position.and_then(|position| self.session().state()?.out_of_plot(position));
        if let Some(world) = world {
            // It fails only for a player who is gone.
            let _ = player.set_pos(host, world);
        }
        let step = self
            .session()
            .state()
            .map(|it| it.player_tick(host, event.player));
        self.ticking.store(player.id(), Ordering::Relaxed);
        let place = match step {
            None | Some(Step::Free) => return,
            Some(Step::Hold) => None,
            Some(Step::Place(place)) => Some(place),
        };
        // These fail only for a player who is gone.
        let _ = player.set_delta_movement(host, [0.0; 3]);
        if let Some(place) = place {
            let _ = player.set_pos(host, place);
        }
    }

    fn entity_move(&self, context: &dyn LoopContext, event: &mut EntityMoveEvent<'_>) -> Flow {
        if event.cause == MoveCause::SelfMovement {
            self.walk(context, event.entity, |walker| {
                *event.delta = walker.moves(*event.delta);
                player::set_headroom(Some((event.entity, walker.headroom())));
            });
        }
        Flow::Continue
    }

    fn living_travel_moved(
        &self,
        context: &dyn LoopContext,
        event: &mut LivingTravelMovedEvent<'_>,
    ) {
        self.walk(context, event.entity, |walker| {
            *event.velocity = walker.moved(event.moved, *event.velocity);
        });
    }

    // Who sneaks does not go where there is no block below. The game looks for one in the world
    // only, so on a sub-level the player could not move at all.
    fn player_stays_on_ground_surface(
        &self,
        context: &dyn LoopContext,
        event: &mut PlayerStaysOnGroundSurfaceEvent,
    ) {
        self.walk(context, event.entity, |walker| {
            if walker.riding().is_some() {
                event.staying = false;
            }
        });
    }

    // It comes before the game sends the position.
    fn player_tick_post(&self, host: HostSide<'_>, event: &mut PlayerTickPostEvent) {
        let HostSide::Client(host) = host else {
            return;
        };
        if host.local_player() != Some(event.player) {
            return;
        }
        // The lock has to be free again below, because `move_by` calls `entity_move`.
        let end = self
            .session()
            .state()
            .and_then(|it| it.player_ticked(host, event.player));
        let player = event.player.entity();
        if let Some(end) = end {
            let was_on_ground = player.on_ground(host).unwrap_or(false);
            // These fail only for a player who is gone.
            if end.carried != [0.0; 3] {
                let _ = player.move_by(host, end.carried, MoveCause::SelfMovement);
                let _ = player.set_on_ground(host, was_on_ground);
            }
            if end.on_sub_level {
                let _ = player.set_on_ground(host, true);
                let _ = player.reset_fall_distance(host);
            }
        }
        self.ticking.store(NOBODY, Ordering::Relaxed);
        let feet = player.position(host);
        player::report_with(feet.and_then(|feet| self.session().state()?.reported_with(feet)));
    }

    fn movement_input_update(
        &self,
        host: &dyn ClientHost,
        event: &mut MovementInputUpdateEvent<'_>,
    ) {
        let mut session = self.session();
        let Some(connection) = session.state() else {
            return;
        };
        if connection.holds_player() {
            *event.input = MovementInput::default();
            return;
        }
        // The game itself slows down who sneaks and who crawls.
        if connection.walker.headroom() == Headroom::Crouch
            && !event.input.key_presses.sneak
            && let Some(speed) = player::crouching_speed(host)
        {
            event.input.move_vector = event.input.move_vector.map(|way| way * speed);
        }
    }

    fn render_frame_pre(&self, host: &mut dyn ClientHost, event: &mut RenderFramePreEvent) {
        let partial_tick = f64::from(event.world_partial_tick);
        let turn = self.session().state().map(|it| it.turn(host, partial_tick));
        let Some(turn) = turn.filter(|turn| *turn != 0.0) else {
            return;
        };
        let player = host.local_player();
        if let Some([yaw, pitch]) = player.and_then(|player| player.entity().rotation(host)) {
            // It fails only outside a world.
            let _ = host.set_local_rotation(yaw + turn, pitch);
        }
    }

    fn camera_position(&self, host: &dyn ClientHost, event: &mut CameraPositionEvent<'_>) {
        let partial_tick = f64::from(event.partial);
        let shift = self
            .session()
            .state()
            .and_then(|it| it.camera_shift(host, partial_tick));
        if let Some(shift) = shift {
            let place = add(event.position.coordinates(), shift);
            event.position.set(place.map(Some));
        }
    }

    fn camera_submersion(&self, host: &dyn ClientHost, event: &mut CameraSubmersionEvent<'_>) {
        if *event.fog_type == FogType::Atmospheric
            && let Some(connection) = self.session().state()
            && let Some(fog) = connection.submersion(host, event.camera)
        {
            *event.fog_type = fog;
        }
    }

    // It comes right before the game makes the splashes.
    fn tick_weather_effects(
        &self,
        host: &dyn ClientHost,
        event: &mut TickWeatherEffectsEvent<'_>,
    ) -> Flow {
        if let Some(connection) = self.session().state() {
            connection.keep_rain_off(host, event.camera, event.rain > 0.0);
        }
        Flow::Continue
    }

    fn camera_distance(&self, host: &dyn ClientHost, event: &mut CameraDistanceEvent<'_>) {
        if let Some(connection) = self.session().state() {
            let (entity, most) = (event.entity, f64::from(event.distance));
            let room =
                connection.camera_distance(host, entity, event.mirrored, event.partial, most);
            if let Some(room) = room {
                event.distance = room as f32;
            }
        }
    }

    // The server and the blocks themselves make particles of a sub-level in its plot. Right after
    // this, the game drops those that are far from the camera.
    fn client_particle_add(&self, event: &mut ClientParticleAddEvent<'_>) -> Flow {
        if let Some(pose) = places::pose_at(*event.pos) {
            *event.pos = pose.point_to_world(*event.pos);
            *event.velocity = pose.direction_to_world(*event.velocity);
        }
        Flow::Continue
    }

    // The server plays sounds of a sub-level in its plot.
    fn play_sound(&self, _: &mut dyn ClientHost, event: &mut PlaySoundEvent<'_>) {
        if let Some(sound) = event.sound.as_mut().filter(|sound| !sound.relative)
            && let Some(pose) = places::pose_at(sound.position)
        {
            sound.position = pose.point_to_world(sound.position);
        }
    }

    fn client_pick(&self, host: &mut dyn ClientHost, event: &mut ClientPickEvent<'_>) {
        if let Some(connection) = self.session().state() {
            let (eye, partial_tick) = (event.origin, f64::from(event.partial_tick));
            *event.result = connection.pick(host, eye, partial_tick, *event.result);
        }
    }

    fn block_highlight(&self, _: &dyn ClientHost, event: &mut BlockHighlightEvent) -> Flow {
        let mut session = self.session();
        if session.state().is_some_and(|it| it.outline(event.pos)) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn client_break_progress(&self, _: &dyn ClientHost, event: &mut ClientBreakProgressEvent<'_>) {
        if let Some(connection) = self.session().state() {
            let block = [event.pos.x, event.pos.y, event.pos.z];
            connection.cracked(event.breaker, block, event.progress);
        }
    }

    fn submit_custom_geometry(
        &self,
        host: &dyn ClientHost,
        event: &mut SubmitCustomGeometryEvent<'_>,
    ) {
        if let Some(connection) = self.session().state() {
            connection.draw(host, f64::from(event.view.partial_tick), event.draw);
        }
    }
}
