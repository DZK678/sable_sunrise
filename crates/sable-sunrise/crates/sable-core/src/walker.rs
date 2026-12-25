//! The player among sub-levels, from tick to tick.
//!
//! The game moves the player, and this joins in at these moments of each tick, in this order:
//!
//! 1. [`Walker::begin`], before it. The sub-levels have moved already.
//! 2. [`Walker::moves`], with the motion that the game is about to make.
//! 3. [`Walker::moved`], with what came of it.
//! 4. [`Walker::end`], after it.
//!
//! Java: `EntityMixin.java` and `LivingEntityMixin.java` in
//! `mixin/entity/entity_sublevel_collision/`.

use crate::collision::{Body, Obstacle, Outcome, collide, fits, hold_to_edge};
use crate::pose::Pose;
use crate::raycast::Shapes;
use crate::rider::plot_at;
use crate::sublevel::{SubLevels, Uuid};
use crate::vec3::{Vec3, add, dot, length, sub};

/// Two motions that differ by less than this on an axis are the same, in blocks.
const SAME: f64 = 1e-5;
/// Movement shorter than this is none.
const STILL: f64 = 1e-9;

/// How much room a player of normal size needs above their feet, with the most first.
const HEIGHTS: [(Headroom, f64); 3] = [
    (Headroom::Stand, 1.8),
    (Headroom::Crouch, 1.5),
    (Headroom::Crawl, 0.6),
];

/// What the sub-levels leave the player room for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Headroom {
    /// To stand.
    #[default]
    Stand,
    /// To crouch, but not to stand.
    Crouch,
    /// Only to crawl.
    Crawl,
}

/// What carries the player, and the push they still have from it.
#[derive(Debug, Default)]
pub struct Walker {
    riding: Option<Uuid>,
    /// The velocity that they got from a sub-level, in blocks per tick.
    inherited: Vec3,
    headroom: Headroom,
    /// Whether they sneak in this tick.
    sneaking: bool,
    tick: Tick,
}

/// How far a tick has got.
#[derive(Debug, Default)]
enum Tick {
    #[default]
    Over,
    Begun {
        body: Body,
        /// How large the player is. A normal one has 1.
        scale: f64,
        near: Vec<(Uuid, Obstacle)>,
    },
    Moved {
        outcome: Option<Outcome>,
        /// The motion that the game was told to make.
        motion: Vec3,
        /// Whether something stopped the player on the level, and up or down.
        blocked: [bool; 2],
    },
}

/// How the player is at the end of a tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    /// Whether they stand on something.
    pub on_ground: bool,
    /// Whether they fly as in creative mode.
    pub flying: bool,
    /// Whether they touch water.
    pub in_water: bool,
}

/// What to do with the player at the end of a tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct End {
    /// How far their sub-level takes them along.
    pub carried: Vec3,
    /// Whether they stand on a sub-level.
    pub on_sub_level: bool,
}

impl Walker {
    /// The sub-level that carries the player. That goes on during a jump.
    pub fn riding(&self) -> Option<Uuid> {
        self.riding
    }

    /// The pose to take the player's position into the plot with, before it goes to the server. The
    /// server learns only from the plot which sub-level the player rides. `None` leaves it in the
    /// world.
    ///
    /// Java: `player/LocalPlayerMixin.java` in `mixin/entity/entities_stick_sublevels/`.
    pub fn reported_with(&self, feet: Vec3, levels: &SubLevels) -> Option<Pose> {
        let riding = self.riding?;
        let (plot, ridden) = levels.iter().find(|(_, it)| it.id == riding)?;
        let pose = *ridden.pose();
        // Next to the plot of a very large sub-level there is another plot.
        (plot_at(pose.point_to_local(feet)) == Some(plot)).then_some(pose)
    }

    /// What the player had room for after they last moved. It is the same as before where they do
    /// not even have room to crawl.
    pub fn headroom(&self) -> Headroom {
        self.headroom
    }

    /// Looks around before the player moves. `velocity` is about how far they will, and `scale` is
    /// how large they are.
    pub fn begin(
        &mut self,
        body: Body,
        scale: f64,
        velocity: Vec3,
        levels: &SubLevels,
        shapes: &impl Shapes,
    ) {
        self.sneaking = false;
        let motion = add(velocity, self.inherited);
        // They may want to stand up.
        let standing = Body {
            height: body.height.max(HEIGHTS[0].1 * scale),
            ..body
        };
        let near = levels.iter().map(|(_, sub_level)| {
            let obstacle = Obstacle::near(sub_level, &standing, motion, shapes);
            (sub_level.id, obstacle)
        });
        let counts = |(id, it): &(Uuid, Obstacle)| {
            // One without blocks near carries the player for one more tick.
            !it.boxes.is_empty() || Some(*id) == self.riding
        };
        let near = near.filter(counts).collect();
        self.tick = Tick::Begun { body, scale, near };
    }

    /// The player sneaks in this tick, so they do not walk off the sub-level that they ride.
    pub fn sneak(&mut self) {
        self.sneaking = true;
    }

    /// Gives the motion to make in place of this one. Only the first one in a tick is the player's
    /// own, and all others stay as they are.
    pub fn moves(&mut self, motion: Vec3) -> Vec3 {
        let Tick::Begun { body, scale, near } = &mut self.tick else {
            return motion;
        };
        let (ids, obstacles): (Vec<Uuid>, Vec<Obstacle>) = std::mem::take(near).into_iter().unzip();
        let riding = ids.iter().position(|id| Some(*id) == self.riding);
        let motion = match riding {
            Some(riding) if self.sneaking => hold_to_edge(body, motion, riding, &obstacles),
            Some(_) => motion,
            None => add(motion, self.inherited),
        };
        let outcome = (!ids.is_empty()).then(|| collide(body, motion, riding, &obstacles));
        self.headroom = outcome.as_ref().map_or(Headroom::Stand, |it| {
            let feet = add(body.feet, add(it.motion, it.carried));
            let mut heights = HEIGHTS.into_iter();
            let room = heights.find(|(_, height)| {
                let height = height * *scale;
                let body = Body {
                    feet,
                    height,
                    ..*body
                };
                fits(&body, &obstacles)
            });
            room.map_or(self.headroom, |(headroom, _)| headroom)
        });
        let motion = outcome.as_ref().map_or(motion, |it| it.motion);
        let riding = outcome.as_ref().and_then(|it| it.riding);
        self.riding = riding.map(|index| ids[index]);
        self.tick = Tick::Moved {
            outcome,
            motion,
            blocked: [false; 2],
        };
        motion
    }

    /// The game has made the motion, and got this far in its own world. Gives the velocity that is
    /// left.
    pub fn moved(&mut self, moved: Vec3, velocity: Vec3) -> Vec3 {
        let Tick::Moved {
            outcome,
            motion,
            blocked,
        } = &mut self.tick
        else {
            return velocity;
        };
        let stopped = sub(moved, *motion).map(|axis| axis.abs() > SAME);
        *blocked = [stopped[0] || stopped[2], stopped[1]];
        if stopped[1] {
            // They have landed in the world.
            self.riding = None;
        }
        let Some(outcome) = outcome else {
            return velocity;
        };
        blocked[0] |= outcome.hit_wall();
        outcome.slow(velocity)
    }

    /// Ends the tick. `None` if the player did not move by themselves.
    pub fn end(&mut self, state: State) -> Option<End> {
        let Tick::Moved {
            outcome, blocked, ..
        } = std::mem::take(&mut self.tick)
        else {
            return None;
        };
        let end = outcome.map_or(
            End {
                carried: [0.0; 3],
                on_sub_level: false,
            },
            |it| End {
                carried: it.carried,
                on_sub_level: it.on_ground,
            },
        );
        self.inherited = if length(end.carried) > STILL {
            end.carried
        } else {
            let [wall, floor] = blocked;
            let on_ground = floor || end.on_sub_level || state.on_ground;
            drag(self.inherited, wall, State { on_ground, ..state })
        };
        Some(end)
    }
}

/// What is left after a tick of the velocity that a sub-level gave. The numbers are those of
/// `sable$applyDrag` in `LivingEntityMixin.java`.
fn drag(velocity: Vec3, hit_wall: bool, state: State) -> Vec3 {
    let mut left = [0.99; 3];
    let mut slow = |by: Vec3| left = [0, 1, 2].map(|axis| left[axis] * by[axis]);
    if state.on_ground {
        slow([0.7, 0.0, 0.7]);
    }
    if hit_wall {
        slow([0.8, 0.6, 0.8]);
    }
    if state.flying {
        slow([0.9; 3]);
    }
    if state.in_water {
        slow([0.9; 3]);
    }
    let mut velocity = [0, 1, 2].map(|axis| velocity[axis] * left[axis]);
    if velocity[1].abs() < 0.01 {
        velocity[1] = 0.0;
    }
    if dot(velocity, velocity) <= 1e-7 {
        [0.0; 3]
    } else {
        velocity
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plot::{Bounds, PlotCoord};
    use crate::raycast::Corners;
    use crate::sublevel::SubLevel;

    const SHIP: Uuid = Uuid(1);
    /// Where the first plot begins.
    const PLOT: i32 = 20_480_000;
    /// The height of the world's own ground.
    const GROUND: f64 = -5.0;

    fn plot() -> PlotCoord {
        PlotCoord::new(0, 0).unwrap()
    }

    /// A deck of full blocks, and a roof this high above it, if there is one.
    struct Deck {
        roof: Option<f64>,
    }

    impl Shapes for Deck {
        fn boxes(&self, [_, y, _]: [i32; 3]) -> Vec<Corners> {
            if y == 0 {
                return vec![[[0.0; 3], [1.0; 3]]];
            }
            // The roof is thin, and belongs to the block that its underside is in.
            let above = self.roof.map(|roof| 1.0 + roof - f64::from(y));
            let here = above.filter(|above| (0.0..1.0).contains(above));
            let roof = here.map(|above| [[0.0, above, 0.0], [1.0, above + 0.1, 1.0]]);
            roof.into_iter().collect()
        }
    }

    /// Goes ahead, up and down, and turns.
    fn course(tick: i32) -> Pose {
        let time = f64::from(tick);
        let half = (3.0 * time).to_radians() / 2.0;
        Pose {
            position: [0.3 * time, 0.1 * (time / 10.0).sin(), -0.2 * time],
            orientation: [0.0, half.sin(), 0.0, half.cos()],
            rotation_point: [f64::from(PLOT), 0.0, f64::from(PLOT)],
        }
    }

    /// A small game with a player, a ship, and flat ground.
    struct Game {
        walker: Walker,
        levels: SubLevels,
        deck: Deck,
        tick: i32,
        body: Body,
        velocity: Vec3,
        sneaking: bool,
        /// What the walker made of the last motion.
        motion: Vec3,
    }

    impl Game {
        /// The player is about to touch the ship at this place in its plot. The first tick carries
        /// them only after they have.
        fn new(place: Vec3) -> Self {
            let mut ship = SubLevel::new(SHIP, course(0), course(1), 1);
            ship.bounds = Bounds::new([PLOT - 4, 0, PLOT - 4], [PLOT + 3, 3, PLOT + 3]);
            let mut levels = SubLevels::default();
            levels.start(plot(), ship);
            let mut game = Self {
                walker: Walker::default(),
                levels,
                deck: Deck { roof: None },
                tick: 1,
                body: Body {
                    feet: [0.0; 3],
                    width: 0.6,
                    height: 1.8,
                    step: 0.6,
                    on_ground: false,
                },
                velocity: [0.0; 3],
                sneaking: false,
                motion: [0.0; 3],
            };
            for _ in 0..10 {
                game.sail();
            }
            let pose = game.levels.get(plot()).unwrap().pose();
            game.body.feet = pose.point_to_world(place);
            game
        }

        /// Moves the ship.
        fn sail(&mut self) {
            self.tick += 1;
            self.levels.clock_mut().receive(50, self.tick, false);
            let _ = self.levels.move_to(plot(), self.tick, course(self.tick));
            self.levels.tick(50.0);
        }

        fn begin(&mut self, velocity: Vec3) {
            let (body, levels) = (self.body, &self.levels);
            self.walker.begin(body, 1.0, velocity, levels, &self.deck);
        }

        fn tick(&mut self) -> End {
            self.sail();
            let (body, velocity) = (self.body, self.velocity);
            self.begin(velocity);
            if self.sneaking {
                self.walker.sneak();
            }
            self.motion = self.walker.moves(velocity);
            let mut moved = self.motion;
            let landed = body.feet[1] + moved[1] < GROUND;
            if landed {
                moved[1] = GROUND - body.feet[1];
                self.velocity[1] = 0.0;
            }
            self.velocity = self.walker.moved(moved, self.velocity);
            self.velocity[1] = (self.velocity[1] - 0.08) * 0.98;
            let state = State {
                on_ground: landed,
                flying: false,
                in_water: false,
            };
            let end = self.walker.end(state).unwrap();
            self.body.feet = add(self.body.feet, add(moved, end.carried));
            self.body.on_ground = landed || end.on_sub_level;
            end
        }

        /// Where the player is in the plot.
        fn place(&self) -> Vec3 {
            let ship = self.levels.get(plot()).unwrap();
            ship.pose().point_to_local(self.body.feet)
        }
    }

    fn on_deck() -> Vec3 {
        [f64::from(PLOT) + 2.7, 1.0, f64::from(PLOT) + 1.8]
    }

    #[test]
    fn the_player_keeps_their_place_on_a_ship_that_moves_and_turns() {
        let mut game = Game::new(on_deck());
        game.tick();
        let start = game.place();
        for _ in 0..200 {
            assert!(game.tick().on_sub_level);
            assert_eq!(game.walker.riding(), Some(SHIP));
        }
        let off = length(sub(game.place(), start));
        assert!(off < 1e-3, "{:?}", game.place());
    }

    #[test]
    fn who_sneaks_stays_on_a_ship_that_moves_and_turns() {
        for sneaking in [true, false] {
            let mut game = Game::new(on_deck());
            game.tick();
            game.sneaking = sneaking;
            let mut stayed = true;
            for _ in 0..100 {
                let pose = game.levels.get(plot()).unwrap().pose();
                let [x, _, z] = pose.direction_to_world([0.06, 0.0, 0.03]);
                game.velocity = [x, game.velocity[1], z];
                stayed &= game.tick().on_sub_level;
            }
            assert_eq!(stayed, sneaking);
            if sneaking {
                // They have come to the corner of the deck, with most of their box beyond it.
                let place = sub(game.place(), [f64::from(PLOT), 0.0, f64::from(PLOT)]);
                assert!((4.1..4.3).contains(&place[0]), "{place:?}");
                assert!((4.1..4.3).contains(&place[2]), "{place:?}");
            }
        }
    }

    #[test]
    fn a_jump_ends_where_it_began() {
        let mut game = Game::new(on_deck());
        game.tick();
        let start = game.place();
        game.velocity[1] = 0.42;
        let mut in_the_air = 0;
        while !game.tick().on_sub_level {
            in_the_air += 1;
            assert_eq!(game.walker.riding(), Some(SHIP));
        }
        assert!((8..14).contains(&in_the_air), "{in_the_air}");
        let off = length(sub(game.place(), start));
        assert!(off < 1e-3, "{:?}", game.place());
    }

    #[test]
    fn the_push_of_a_ship_lasts_after_it_is_gone() {
        let mut game = Game::new(on_deck());
        game.tick();
        let push = game.tick().carried;
        assert!(push[0].hypot(push[2]) > 0.1);
        game.levels.stop(plot()).unwrap();

        assert_eq!(game.tick().carried, [0.0; 3]);
        assert_eq!(game.walker.riding(), None);
        assert_eq!([game.motion[0], game.motion[2]], [push[0], push[2]]);
        game.tick();
        assert_eq!(game.motion[0], push[0] * 0.99);
        // They fall to the ground of the world, and stop there.
        for _ in 0..100 {
            game.tick();
        }
        assert!(game.body.on_ground);
        assert_eq!([game.motion[0], game.motion[2]], [0.0; 2]);
    }

    #[test]
    fn the_server_is_told_the_place_in_the_plot_during_a_ride() {
        let mut game = Game::new(on_deck());
        let report = |game: &Game| {
            let pose = game.walker.reported_with(game.body.feet, &game.levels);
            pose.map(|pose| pose.point_to_local(game.body.feet))
        };
        assert_eq!(report(&game), None);
        game.tick();
        let start = game.place();
        for _ in 0..20 {
            game.tick();
            let off = sub(report(&game).unwrap(), start);
            assert!(length(off) < 1e-3, "{off:?}");
        }
        // In a jump too.
        game.velocity[1] = 0.42;
        assert!(!game.tick().on_sub_level);
        assert!(report(&game).unwrap()[1] > 1.3);
        // Not if they are so far away that it would be another plot.
        let far = add(game.body.feet, [4000.0, 0.0, 0.0]);
        assert_eq!(game.walker.reported_with(far, &game.levels), None);
        // And no longer once the sub-level is gone, even before the next tick.
        game.levels.stop(plot()).unwrap();
        assert_eq!(report(&game), None);
        game.tick();
        assert_eq!(report(&game), None);
    }

    #[test]
    fn a_low_roof_keeps_the_player_down() {
        let mut game = Game::new(on_deck());
        let mut below = |roof: Option<f64>, height: f64| {
            game.deck.roof = roof;
            game.body.height = height;
            game.tick();
            game.walker.headroom()
        };
        assert_eq!(below(None, 1.8), Headroom::Stand);
        assert_eq!(below(Some(1.81), 1.8), Headroom::Stand);
        assert_eq!(below(Some(1.79), 1.5), Headroom::Crouch);
        assert_eq!(below(Some(1.51), 1.5), Headroom::Crouch);
        assert_eq!(below(Some(1.49), 0.6), Headroom::Crawl);
        // Without room for anything they stay as they are.
        assert_eq!(below(Some(0.3), 0.6), Headroom::Crawl);
        assert_eq!(below(None, 0.6), Headroom::Stand);
    }

    #[test]
    fn who_lands_in_the_world_does_not_ride_on() {
        let mut game = Game::new(on_deck());
        game.tick();
        game.sail();
        let velocity = [0.0, -0.08, 0.0];
        game.begin(velocity);
        let motion = game.walker.moves(velocity);
        assert_eq!(game.walker.riding(), Some(SHIP));
        game.walker.moved(add(motion, [0.0, 0.5, 0.0]), velocity);
        assert_eq!(game.walker.riding(), None);
    }

    #[test]
    fn far_from_every_ship_nothing_changes() {
        let mut game = Game::new([f64::from(PLOT) + 50.0, 1.0, f64::from(PLOT)]);
        let motion = [0.1, -0.3, 0.7];
        game.begin(motion);
        assert_eq!(game.walker.moves(motion), motion);
        assert_eq!(game.walker.moved(motion, motion), motion);
        // Another mod moves the player in the same tick.
        assert_eq!(game.walker.moves([5.0; 3]), [5.0; 3]);
        let state = State {
            on_ground: false,
            flying: false,
            in_water: false,
        };
        let end = game.walker.end(state).unwrap();
        assert_eq!((end.carried, end.on_sub_level), ([0.0; 3], false));
        assert_eq!(game.walker.end(state), None);
        assert_eq!(game.walker.moves(motion), motion);
    }

    #[test]
    fn drag_depends_on_what_the_player_touches() {
        let state = State {
            on_ground: false,
            flying: false,
            in_water: false,
        };
        let near = |velocity: Vec3, expected: Vec3| length(sub(velocity, expected)) < 1e-12;
        let push = [1.0, 0.5, -1.0];
        assert!(near(drag(push, false, state), [0.99, 0.495, -0.99]));
        assert!(near(drag(push, true, state), [0.792, 0.297, -0.792]));
        let on_ground = State {
            on_ground: true,
            ..state
        };
        assert!(near(drag(push, false, on_ground), [0.693, 0.0, -0.693]));
        let swimming = State {
            in_water: true,
            flying: true,
            ..state
        };
        let expected = [0.8019, 0.40095, -0.8019];
        assert!(near(drag(push, false, swimming), expected));
        assert_eq!(drag([0.0, 0.01, 3e-4], false, state), [0.0; 3]);
    }
}
