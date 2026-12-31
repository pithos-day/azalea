//! Which block we'd actually hit when we try to mine one.
//!
//! In vanilla you can only mine the block under your crosshair. Vines, grass
//! and such don't stop you from walking, but they do have an outline, so they
//! have to be broken before whatever is behind them.

use azalea_block::BlockState;
use azalea_core::{
    direction::Direction,
    position::{BlockPos, Vec3},
};
use azalea_physics::{
    clip::{BlockShapeType, ClipContext, FluidPickType, clip},
    collision::BlockWithShape,
};
use azalea_registry::{builtin::BlockKind, holder::default::VANILLA_TAGS, tags::blocks};
use azalea_world::ChunkStorage;

/// A block to mine and where to look to do so.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MiningAim {
    /// The block that was asked for, or a plant in front of it.
    pub block: BlockPos,
    pub point: Vec3,
}

/// How far from the middle of a face we look, to see past a corner.
const ASIDE: [f64; 3] = [0., 0.4, -0.4];

/// Find what has to be mined first to mine `block` from `eye`.
///
/// This is `block` if any side of it is in sight. Otherwise it's the first
/// plant in the way. If there's something else in the way, this gives up and
/// returns the center of `block`.
pub fn aim_to_mine(chunks: &ChunkStorage, eye: Vec3, block: BlockPos) -> MiningAim {
    let mut plant = None;
    for point in points_on(chunks, eye, block) {
        let hit = clip(
            chunks,
            ClipContext {
                from: eye,
                // stopping right at the face could miss it
                to: point + (point - eye).normalize() * 0.1,
                block_shape_type: BlockShapeType::Outline,
                fluid_pick_type: FluidPickType::None,
            },
        );
        if hit.miss {
            continue;
        }
        if hit.block_pos == block {
            return MiningAim { block, point };
        }
        let state = chunks.get_block_state(hit.block_pos).unwrap_or_default();
        if plant.is_none() && is_plant_in_the_way(state) {
            plant = Some(MiningAim {
                block: hit.block_pos,
                point: hit.location,
            });
        }
    }
    plant.unwrap_or(MiningAim {
        block,
        point: block.center(),
    })
}

/// The center of `block`, and then points on the sides that face `eye`.
fn points_on(chunks: &ChunkStorage, eye: Vec3, block: BlockPos) -> Vec<Vec3> {
    let state = chunks.get_block_state(block).unwrap_or_default();
    let shape = state.outline_shape(block);
    let mut points = vec![block.center()];
    if shape.is_empty() {
        return points;
    }
    let bounds = shape.bounds();
    let low = block.to_vec3_floored() + bounds.min;
    let size = bounds.max - bounds.min;
    let middle = low + size * 0.5;
    points[0] = middle;
    for face in [
        Direction::Up,
        Direction::Down,
        Direction::North,
        Direction::South,
        Direction::West,
        Direction::East,
    ] {
        let normal = face.normal_vec3();
        let center = Vec3::new(
            middle.x + normal.x * size.x * 0.5,
            middle.y + normal.y * size.y * 0.5,
            middle.z + normal.z * size.z * 0.5,
        );
        if (eye - center).dot(normal) <= 0. {
            continue;
        }
        for a in ASIDE {
            for b in ASIDE {
                let (x, y, z) = if normal.x != 0. {
                    (0., a, b)
                } else if normal.y != 0. {
                    (a, 0., b)
                } else {
                    (a, b, 0.)
                };
                points.push(center + Vec3::new(x * size.x, y * size.y, z * size.z));
            }
        }
    }
    points
}

/// Something that grows by itself, that we can walk through, and that's fine to
/// break.
fn is_plant_in_the_way(state: BlockState) -> bool {
    let kind = BlockKind::from(state);
    !state.is_air()
        && state.is_collision_shape_empty()
        && !VANILLA_TAGS[blocks::CROPS].contains(&kind)
        && (VANILLA_TAGS[blocks::REPLACEABLE].contains(&kind)
            || VANILLA_TAGS[blocks::FLOWERS].contains(&kind)
            || VANILLA_TAGS[blocks::CAVE_VINES].contains(&kind)
            || matches!(
                kind,
                BlockKind::WeepingVines
                    | BlockKind::WeepingVinesPlant
                    | BlockKind::TwistingVines
                    | BlockKind::TwistingVinesPlant
                    | BlockKind::BrownMushroom
                    | BlockKind::RedMushroom
            ))
}

#[cfg(test)]
mod tests {
    use azalea_core::position::ChunkPos;
    use azalea_world::{Chunk, PartialChunkStorage};

    use super::*;

    const LOG: BlockPos = BlockPos::new(8, 66, 8);

    fn world(blocks: &[(BlockPos, BlockState)]) -> (ChunkStorage, PartialChunkStorage) {
        let mut partial = PartialChunkStorage::new(1);
        let mut chunks = ChunkStorage::default();
        partial.set(&ChunkPos::new(0, 0), Some(Chunk::default()), &mut chunks);
        chunks.set_block_state(LOG, BlockKind::JungleLog.into());
        for (pos, state) in blocks {
            chunks.set_block_state(*pos, *state);
        }
        (chunks, partial)
    }

    fn vine() -> BlockState {
        azalea_block::blocks::Vine {
            west: true,
            ..Default::default()
        }
        .into()
    }

    #[test]
    fn mine_vines_before_the_log_behind() {
        let eye = Vec3::new(10.5, 65.62, 8.5);
        let trunk = BlockKind::JungleLog.into();
        let (chunks, _partial) = world(&[
            (LOG.up(1), trunk),
            (LOG.down(1), trunk),
            (LOG.east(1), vine()),
        ]);
        assert_eq!(aim_to_mine(&chunks, eye, LOG).block, LOG.east(1));
        chunks.set_block_state(LOG.east(1), BlockState::AIR);
        assert_eq!(aim_to_mine(&chunks, eye, LOG).block, LOG);
    }

    #[test]
    fn mine_vines_while_hanging_on_them() {
        let eye = Vec3::new(9.5, 65.62, 8.5);
        let (chunks, _partial) = world(&[(LOG.east(1), vine()), (LOG.east(1).down(1), vine())]);
        assert_ne!(aim_to_mine(&chunks, eye, LOG).block, LOG);
    }

    #[test]
    fn look_past_things_that_only_hide_the_center() {
        let eye = Vec3::new(10.5, 67.62, 8.5);
        let (chunks, _partial) = world(&[(LOG.east(1), BlockKind::Stone.into())]);
        let aim = aim_to_mine(&chunks, eye, LOG);
        assert_eq!(aim.block, LOG);
        assert_eq!(aim.point.y, 67., "the top is in sight");
    }

    #[test]
    fn leave_torches_alone() {
        let eye = Vec3::new(10.5, 66.5, 8.5);
        let (chunks, _partial) = world(&[(LOG.east(1), BlockKind::Torch.into())]);
        assert_eq!(aim_to_mine(&chunks, eye, LOG).block, LOG);
    }
}
