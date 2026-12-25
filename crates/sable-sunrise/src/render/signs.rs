//! Draws the writing on the signs of sub-levels (DECISIONS.md, D-34).

use mod_api::{
    BlockState, ClientHost, HostBlockStates, LevelRef, Tag, Text, WorldDrawContext,
    WorldTextOptions,
};
use sable_core::light::Light;
use sable_core::pose::Pose;
use sable_core::signs::{Ink, OUTLINE_DISTANCE, SignBoard, TEXT_DISTANCE};
use sable_core::vec3::{Vec3, distance};

/// A sign that has something written on it.
pub struct Sign {
    position: [i32; 3],
    light: Light,
    board: SignBoard,
    front: Side,
    back: Side,
}

/// What is written on one side.
#[derive(Default)]
struct Side {
    /// The lines that are not empty, and which ones they are.
    lines: Vec<(u8, Text)>,
    dye: String,
    glowing: bool,
}

impl Sign {
    /// Reads the sign at a position. `None` if there is something else or nothing written on it.
    pub fn read(
        host: &dyn ClientHost,
        level: LevelRef,
        position: [i32; 3],
        state: BlockState,
        light: Light,
    ) -> Option<Self> {
        let entity = host.block_entity(level, position)?;
        let kind = entity.kind(host)?;
        let hanging = match kind.id(host)? {
            "minecraft:sign" => false,
            "minecraft:hanging_sign" => true,
            _ => return None,
        };
        let states = host.block_states();
        let property = |name: &str| state.property(&states, name).ok().flatten();
        let board = SignBoard::of(hanging, property)?;
        let data = entity.data(host)?;
        let side = |name: &str| {
            let side = data.get(&name.into());
            side.map_or_else(Side::default, |side| Side::read(host, side))
        };
        let (front, back) = (side("front_text"), side("back_text"));
        let is_written = !front.lines.is_empty() || !back.lines.is_empty();
        is_written.then_some(Self {
            position,
            light,
            board,
            front,
            back,
        })
    }

    /// Draws both sides, in a sub-level that gets `sky` where it is.
    pub fn draw(&self, pose: &Pose, sky: u8, camera: Vec3, draw: &mut dyn WorldDrawContext) {
        let Light { block, sky } = self.light.under_sky(sky);
        let options = WorldTextOptions::default().with_light((sky << 4) | block);
        for (front, side) in [(true, &self.front), (false, &self.back)] {
            let place = self.board.text_place(front, self.position, pose);
            let distance = distance(place.origin, camera);
            if distance > TEXT_DISTANCE {
                continue;
            }
            let ink = Ink::of(&side.dye, side.glowing, distance < OUTLINE_DISTANCE);
            let mut options = options.with_color(ink.text);
            options.glowing = side.glowing;
            options.outline = ink.outline;
            for (line, text) in &side.lines {
                let start = self.board.line_start(*line, draw.text_width(text));
                // It fails only for a place that is not finite.
                let _ = draw.text(place.origin, place.transform, text, options.with_at(start));
            }
        }
    }
}

impl Side {
    fn read(host: &dyn ClientHost, side: &Tag) -> Self {
        let mut lines = Vec::new();
        if let Some(Tag::List(messages)) = side.get("messages") {
            for (line, message) in (0..4).zip(messages) {
                let is_empty = matches!(message, Tag::String(text) if text.0.is_empty());
                let text = host.text_from_nbt(message).ok().flatten();
                if let Some(text) = text.filter(|_| !is_empty) {
                    lines.push((line, text));
                }
            }
        }
        let dye = match side.get("color") {
            Some(Tag::String(dye)) => dye.to_string_lossy(),
            _ => String::new(),
        };
        let glowing = side.get("has_glowing_text");
        Self {
            lines,
            dye,
            glowing: matches!(glowing, Some(Tag::Byte(it)) if *it != 0),
        }
    }
}
