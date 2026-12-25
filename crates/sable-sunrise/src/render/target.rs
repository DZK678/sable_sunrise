//! Draws the outline and the breaking cracks of blocks in sub-levels (DECISIONS.md, D-22).

use crate::pick::LevelShapes;
use mod_api::{BlendFactor, BlendFunction, BlockShapeKind, ClientHost, Identifier, PipelineBlend};
use mod_api::{PipelineQuad, PipelineTexture, RegisterRenderPipelinesEvent, RenderPipeline};
use mod_api::{WorldDepth, WorldDrawContext, WorldLine};
use sable_core::cracks::Cracks;
use sable_core::outline::{crack_faces, edges};
use sable_core::plot::PlotCoord;
use sable_core::raycast::Shapes;
use sable_core::sublevel::SubLevels;
use sable_core::vec3::add;

/// Black, 40% opaque, as the game draws an outline.
const OUTLINE_COLOR: u32 = 0x6600_0000;
/// In pixels. The game's outline grows on screens wider than 1920 pixels. This one does not.
const OUTLINE_WIDTH: f32 = 2.5;
/// How often an outline is drawn after the game asked for it. The game asks in every frame, but
/// only after this mod has drawn, and it can draw a frame more than once.
const OUTLINE_DRAWS: u8 = 2;
const CRACK_STAGES: u8 = 10;
/// White, which changes no colour.
const NO_TINT: u32 = 0xFFFF_FFFF;

/// What the player looks at, and what is being broken.
#[derive(Default)]
pub struct TargetRenderer {
    /// The block to outline, and how often to draw that yet.
    outlined: Option<([i32; 3], u8)>,
    pub cracks: Cracks,
}

impl TargetRenderer {
    /// The game wants an outline around a block of a sub-level.
    pub fn outline(&mut self, block: [i32; 3]) {
        self.outlined = Some((block, OUTLINE_DRAWS));
    }

    /// Draws the outline and the cracks where the sub-levels are now.
    pub fn draw(
        &mut self,
        levels: &SubLevels,
        dimension: &str,
        host: &dyn ClientHost,
        partial_tick: f64,
        draw: &mut dyn WorldDrawContext,
    ) {
        let Some(level) = host.level(dimension) else {
            return;
        };
        let kind = BlockShapeKind::Outline;
        let shapes = LevelShapes { host, level, kind };
        let pose_at = |[x, _, z]: [i32; 3]| {
            let plot = PlotCoord::from_chunk(x >> 4, z >> 4)?;
            Some(levels.get(plot)?.render_pose(partial_tick))
        };
        if let Some((block, draws)) = self.outlined.take()
            && let Some(pose) = pose_at(block)
        {
            self.outlined = (draws > 1).then(|| (block, draws - 1));
            let corner = block.map(f64::from);
            let edges = edges(&shapes.boxes(block));
            let lines: Vec<_> = edges
                .into_iter()
                .map(|edge| {
                    let [from, to] = edge.map(|point| pose.point_to_world(add(corner, point)));
                    WorldLine::new(from, to, OUTLINE_COLOR, OUTLINE_WIDTH, WorldDepth::Tested)
                })
                .collect();
            // It fails only for numbers that are not finite.
            let _ = draw.lines(&lines);
        }
        for (block, stage) in self.cracks.stages() {
            let Some(pose) = pose_at(block) else {
                continue;
            };
            let Some(pipeline) = pipeline_id(stage) else {
                continue;
            };
            // A pipeline that does not build is in the log already.
            let Ok(pipeline) = host.render_assets().render_pipeline(&pipeline) else {
                continue;
            };
            let corner = block.map(f64::from);
            let faces = crack_faces(&shapes.boxes(block));
            let quads: Vec<_> = faces
                .into_iter()
                .map(|face| {
                    let to_world = |point| pose.point_to_world(add(corner, point));
                    PipelineQuad::new(face.corners.map(to_world), face.uv, NO_TINT)
                })
                .collect();
            let _ = draw.pipeline_quads(pipeline, &quads);
        }
    }
}

/// Registers what draws each stage of a crack. The game goes on without one that does not build.
pub fn register(event: &mut RegisterRenderPipelinesEvent<'_>) {
    // As the game does it: grey leaves the block as it is, and darker or lighter changes it.
    let (source, target) = (BlendFactor::DstColor, BlendFactor::SrcColor);
    let blend = BlendFunction::separate(source, target, BlendFactor::One, BlendFactor::Zero);
    for stage in 0..CRACK_STAGES {
        let sprite = format!("minecraft:block/destroy_stage_{stage}");
        let (Some(id), Ok(shader), Ok(vertices), Ok(sprite)) = (
            pipeline_id(stage),
            Identifier::parse("sable_sunrise:core/crack"),
            Identifier::parse("minecraft:core/position_tex_color"),
            Identifier::parse(&sprite),
        ) else {
            continue;
        };
        let blend = PipelineBlend::Custom(blend);
        let pipeline = RenderPipeline::new(id, shader, blend, WorldDepth::Tested)
            .vertex_shader(vertices)
            .textured(PipelineTexture::Sprite(sprite))
            .optional();
        event.register(pipeline);
    }
}

fn pipeline_id(stage: u8) -> Option<Identifier> {
    Identifier::parse(&format!("sable_sunrise:crack_{stage}")).ok()
}
