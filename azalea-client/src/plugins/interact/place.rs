use azalea_block::{
    BlockState,
    fluid_state::{FluidKind, FluidState},
};
use azalea_core::{direction::Direction, game_type::GameMode, position::BlockPos};
use azalea_entity::{
    LocalEntity, LookDirection, Physics, Position,
    inventory::Inventory,
    metadata::{AbstractBoat, AbstractLiving, AbstractMinecart, EndCrystal, FallingBlock, Tnt},
};
use azalea_physics::collision::{BlockWithShape, shape::Shapes};
use azalea_protocol::packets::game::{
    s_interact::InteractionHand,
    s_use_item_on::{BlockHit, ServerboundUseItemOn},
};
use azalea_registry::{
    builtin::{BlockKind, ItemKind},
    holder::default::VANILLA_TAGS,
    item::components::EquipmentSlot,
    tags,
};
use azalea_world::{World, WorldName, Worlds};
use bevy_ecs::prelude::*;

use super::BlockStatePredictionHandler;
use crate::{movement::LastSentInput, packet::game::SendGamePacketEvent};

/// An ECS `Event` that makes the client right-click the given part of a block,
/// even if we're not looking at it.
///
/// If this places a block and it's certain what the resulting block state will
/// be, then the block shows up in our world immediately. Use
/// [`BlockStatePredictionHandler::is_predicting`] to check whether the server
/// has responded to it yet.
#[derive(Clone, Debug, EntityEvent)]
pub struct UseItemOnEvent {
    pub entity: Entity,
    pub hand: InteractionHand,
    pub block_hit: BlockHit,
}

/// The entities that prevent blocks from being placed inside of them.
// search "blocksBuilding" in the decompiled minecraft code
type BlocksBuilding = Or<(
    With<AbstractLiving>,
    With<AbstractBoat>,
    With<AbstractMinecart>,
    With<Tnt>,
    With<FallingBlock>,
    With<EndCrystal>,
)>;

#[allow(clippy::type_complexity)]
pub fn handle_use_item_on(
    trigger: On<UseItemOnEvent>,
    mut clients: Query<
        (
            &WorldName,
            &Inventory,
            &GameMode,
            &Position,
            &LookDirection,
            Option<&LastSentInput>,
            &mut BlockStatePredictionHandler,
        ),
        With<LocalEntity>,
    >,
    obstacles: Query<(&WorldName, &Physics), BlocksBuilding>,
    worlds: Res<Worlds>,
    mut commands: Commands,
) {
    let UseItemOnEvent {
        entity,
        hand,
        block_hit,
    } = trigger.event();
    let Ok((
        world_name,
        inventory,
        &game_mode,
        position,
        look_direction,
        last_sent_input,
        mut prediction_handler,
    )) = clients.get_mut(*entity)
    else {
        return;
    };

    let seq = prediction_handler.start_predicting();

    if matches!(game_mode, GameMode::Survival | GameMode::Creative)
        && let Some(world) = worlds.get(world_name)
    {
        let world = world.read();
        let item = match hand {
            InteractionHand::MainHand => inventory.held_item().kind(),
            InteractionHand::OffHand => inventory
                .get_equipment(EquipmentSlot::Offhand)
                .map_or(ItemKind::Air, |item| item.kind()),
        };
        let is_sneaking = last_sent_input.is_some_and(|input| input.0.shift);
        let is_free = |pos, state: BlockState| {
            let shape = state
                .collision_shape(pos)
                .move_relative(pos.to_vec3_floored());
            !obstacles.iter().any(|(obstacle_world_name, physics)| {
                obstacle_world_name == world_name
                    && Shapes::matches_anywhere(&shape, &physics.bounding_box.into(), |a, b| a && b)
            })
        };
        // vanilla also takes the item out of our hand here, but the server
        // wouldn't correct that if it rejects the placement
        if let Some((pos, state)) =
            predict_placement(&world, item, block_hit, *look_direction, is_sneaking)
            && is_free(pos, state)
            && let Some(old_state) = world.set_block_state(pos, state)
        {
            prediction_handler.retain_known_server_state(pos, old_state, **position);
        }
    }

    commands.trigger(SendGamePacketEvent::new(
        *entity,
        ServerboundUseItemOn {
            hand: *hand,
            block_hit: block_hit.clone(),
            seq,
        },
    ));
}

/// Get where a block will be placed and which state it'll have, or `None` if
/// nothing will be placed or if we can't be certain about the result.
///
/// This doesn't check whether there are entities in the way.
fn predict_placement(
    world: &World,
    item: ItemKind,
    hit: &BlockHit,
    look_direction: LookDirection,
    is_sneaking: bool,
) -> Option<(BlockPos, BlockState)> {
    let clicked = world.get_block_state(hit.block_pos)?;
    if !is_sneaking && might_respond(clicked) {
        return None;
    }
    let placement = Placement::from_item(item)?;

    // BlockPlaceContext
    let is_side = Direction::HORIZONTAL.contains(&hit.direction);
    let is_upper = hit.location.y - f64::from(hit.block_pos.y) > 0.5;
    if let Placement::Slab(block) = placement
        && BlockKind::from(clicked) == block
    {
        let is_filled = match clicked.to_trait().get_property("type")? {
            "bottom" => hit.direction == Direction::Up || is_upper && is_side,
            "top" => hit.direction == Direction::Down || !is_upper && is_side,
            _ => false,
        };
        if is_filled {
            let double = with_properties(block, &[("type", "double"), ("waterlogged", "false")])?;
            return Some((hit.block_pos, double));
        }
    }
    let pos = if is_replaceable(clicked) {
        hit.block_pos
    } else {
        hit.block_pos.offset_with_direction(hit.direction)
    };
    let replaced = world.get_block_state(pos)?;
    if let Placement::Slab(block) = placement
        && BlockKind::from(replaced) == block
    {
        if replaced.to_trait().get_property("type")? == "double" {
            return None;
        }
        let double = with_properties(block, &[("type", "double"), ("waterlogged", "false")])?;
        return Some((pos, double));
    }
    if !is_replaceable(replaced) {
        return None;
    }

    let fluid = FluidState::from(replaced);
    let is_waterlogged = fluid.kind == FluidKind::Water && fluid.is_source();
    let waterlogged = if is_waterlogged { "true" } else { "false" };
    let is_top = match hit.direction {
        Direction::Down => true,
        Direction::Up => false,
        _ => hit.location.y - f64::from(pos.y) > 0.5,
    };
    let half = if is_top { "top" } else { "bottom" };

    let state = match placement {
        Placement::Simple(block) => block.into(),
        Placement::Pillar(block) => {
            let axis = match hit.direction {
                Direction::Down | Direction::Up => "y",
                Direction::North | Direction::South => "z",
                Direction::West | Direction::East => "x",
            };
            with_properties(block, &[("axis", axis)])?
        }
        Placement::Slab(block) => {
            with_properties(block, &[("type", half), ("waterlogged", waterlogged)])?
        }
        Placement::Stairs(block) => {
            // stairs connect to each other, so the ones next to it would change
            // too
            let is_next_to_stairs = Direction::HORIZONTAL.into_iter().any(|side| {
                let side = world.get_block_state(pos.offset_with_direction(side));
                side.is_some_and(|side| {
                    VANILLA_TAGS[tags::blocks::STAIRS].contains(&BlockKind::from(side))
                })
            });
            if is_next_to_stairs {
                return None;
            }
            with_properties(
                block,
                &[
                    ("facing", horizontal_direction(look_direction)),
                    ("half", half),
                    ("shape", "straight"),
                    ("waterlogged", waterlogged),
                ],
            )?
        }
    };
    Some((pos, state))
}

/// How the state of a block is decided when it's placed.
#[derive(Clone, Copy, Debug)]
enum Placement {
    /// The block only has one state.
    Simple(BlockKind),
    /// The block is aligned with the side that was clicked, like logs.
    Pillar(BlockKind),
    Slab(BlockKind),
    Stairs(BlockKind),
}
impl Placement {
    /// Returns `None` for items that aren't blocks, and for blocks where the
    /// result depends on other things.
    fn from_item(item: ItemKind) -> Option<Self> {
        if item == ItemKind::Air {
            return None;
        }
        let block = item.to_string().parse::<BlockKind>().ok()?;
        if VANILLA_TAGS[tags::blocks::SLABS].contains(&block) {
            return Some(Self::Slab(block));
        }
        if VANILLA_TAGS[tags::blocks::STAIRS].contains(&block) {
            return Some(Self::Stairs(block));
        }
        let state = BlockState::from(block);
        // smaller blocks tend to have rules about where they can be placed
        if !state.is_collision_shape_full() || changes_in_water(block) {
            return None;
        }
        let properties = state.to_trait().property_map();
        if properties.is_empty() {
            Some(Self::Simple(block))
        } else if properties.len() == 1 && properties.contains_key("axis") {
            Some(Self::Pillar(block))
        } else {
            None
        }
    }
}

fn changes_in_water(block: BlockKind) -> bool {
    block == BlockKind::Sponge || block.to_string().ends_with("_concrete_powder")
}

fn is_replaceable(state: BlockState) -> bool {
    let block = BlockKind::from(state);
    // snow can only be replaced when it's thin
    let is_thick_snow =
        block == BlockKind::Snow && state.to_trait().get_property("layers") != Some("1");
    VANILLA_TAGS[tags::blocks::REPLACEABLE].contains(&block) && !is_thick_snow
}

/// Whether right-clicking the block might do something other than placing the
/// block that we're holding.
fn might_respond(state: BlockState) -> bool {
    let block = BlockKind::from(state);
    let is_in = |tag| VANILLA_TAGS[tag].contains(&block);
    if is_replaceable(state) || is_in(tags::blocks::SLABS) || is_in(tags::blocks::STAIRS) {
        return false;
    }
    !state.is_collision_shape_full()
        || is_in(tags::blocks::SHULKER_BOXES)
        || matches!(
            block,
            BlockKind::Barrel
                | BlockKind::Beacon
                | BlockKind::BlastFurnace
                | BlockKind::CartographyTable
                | BlockKind::ChainCommandBlock
                | BlockKind::ChiseledBookshelf
                | BlockKind::CommandBlock
                | BlockKind::Crafter
                | BlockKind::CraftingTable
                | BlockKind::Dispenser
                | BlockKind::Dropper
                | BlockKind::Furnace
                | BlockKind::Jigsaw
                | BlockKind::Jukebox
                | BlockKind::Loom
                | BlockKind::NoteBlock
                | BlockKind::RepeatingCommandBlock
                | BlockKind::RespawnAnchor
                | BlockKind::SmithingTable
                | BlockKind::Smoker
                | BlockKind::StructureBlock
                | BlockKind::TestBlock
                | BlockKind::TestInstanceBlock
        )
}

fn with_properties(block: BlockKind, properties: &[(&str, &str)]) -> Option<BlockState> {
    let mut block = BlockState::from(block).to_trait().boxed();
    for (name, value) in properties {
        block.set_property(name, value).ok()?;
    }
    Some(block.as_block_state())
}

// Direction.fromYRot
fn horizontal_direction(look_direction: LookDirection) -> &'static str {
    let turns = (look_direction.y_rot() / 90. + 0.5).floor() as i32;
    ["south", "west", "north", "east"][turns.rem_euclid(4) as usize]
}
