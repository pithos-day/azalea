use azalea_block::BlockState;
use azalea_client::{interact::place::UseItemOnEvent, test_utils::prelude::*};
use azalea_core::{
    direction::Direction,
    position::{BlockPos, ChunkPos, Vec3},
};
use azalea_entity::{LookDirection, inventory::Inventory};
use azalea_protocol::packets::{
    ConnectionProtocol,
    game::{
        ClientboundBlockChangedAck, ClientboundBlockUpdate, ClientboundPlayerPosition,
        s_interact::InteractionHand, s_use_item_on::BlockHit,
    },
};
use azalea_registry::{
    builtin::{BlockKind, ItemKind},
    item::ItemStack,
};

const FLOOR: BlockPos = BlockPos::new(1, 2, 3);
const ABOVE: BlockPos = BlockPos::new(1, 3, 3);

fn state(block: BlockKind, properties: &[(&str, &str)]) -> BlockState {
    let mut block = BlockState::from(block).to_trait().boxed();
    for (name, value) in properties {
        block.set_property(name, value).unwrap();
    }
    block.as_block_state()
}

fn start(clicked: BlockState, item: ItemKind) -> Simulation {
    let mut simulation = Simulation::new(ConnectionProtocol::Game);
    simulation.receive_packet(default_login_packet());
    simulation.receive_packet(make_basic_empty_chunk(ChunkPos::new(0, 0), (384 + 64) / 16));
    simulation.receive_packet(ClientboundPlayerPosition {
        id: 1,
        change: azalea_protocol::common::movements::PositionMoveRotation {
            pos: Vec3::new(3.5, 3., 3.5),
            delta: Vec3::ZERO,
            look_direction: LookDirection::default(),
        },
        relative: azalea_protocol::common::movements::RelativeMovements::all_absolute(),
    });
    simulation.tick();
    simulation.receive_packet(ClientboundBlockUpdate {
        pos: FLOOR,
        block_state: clicked,
    });
    simulation.tick();
    simulation.with_component_mut::<Inventory>(|inventory| {
        *inventory.inventory_menu.slot_mut(36_usize).unwrap() = ItemStack::new(item, 1);
    });
    simulation
}

/// Click at the given height of a side of [`FLOOR`].
fn click(simulation: &mut Simulation, direction: Direction, height: f64) {
    let side = direction.normal_vec3() * 0.5;
    let mut location = FLOOR.center() + side;
    location.y = f64::from(FLOOR.y) + height;
    simulation.trigger(UseItemOnEvent {
        entity: simulation.entity,
        hand: InteractionHand::MainHand,
        block_hit: BlockHit {
            block_pos: FLOOR,
            direction,
            location,
            inside: false,
            world_border: false,
        },
    });
    simulation.update();
}

#[test]
fn test_place_block() {
    let _lock = init();
    let cobblestone = BlockState::from(BlockKind::Cobblestone);

    let mut simulation = start(BlockKind::Stone.into(), ItemKind::Cobblestone);
    click(&mut simulation, Direction::Up, 1.);
    assert_eq!(simulation.get_block_state(ABOVE), Some(cobblestone));

    // the server accepted it
    simulation.receive_packet(ClientboundBlockUpdate {
        pos: ABOVE,
        block_state: cobblestone,
    });
    simulation.receive_packet(ClientboundBlockChangedAck { seq: 1 });
    simulation.tick();
    assert_eq!(simulation.get_block_state(ABOVE), Some(cobblestone));
}

#[test]
fn test_place_block_rollback() {
    let _lock = init();

    let mut simulation = start(BlockKind::Stone.into(), ItemKind::Cobblestone);
    click(&mut simulation, Direction::Up, 1.);
    simulation.receive_packet(ClientboundBlockUpdate {
        pos: ABOVE,
        block_state: BlockState::AIR,
    });
    simulation.receive_packet(ClientboundBlockChangedAck { seq: 1 });
    simulation.tick();
    assert_eq!(simulation.get_block_state(ABOVE), Some(BlockState::AIR));
}

#[test]
fn test_predicted_block_states() {
    let _lock = init();

    let east = FLOOR.east(1);
    let slab = |kind| {
        state(
            BlockKind::OakSlab,
            &[("type", kind), ("waterlogged", "false")],
        )
    };
    let stone = BlockState::from(BlockKind::Stone);
    for (clicked, item, direction, height, pos, expected) in [
        (
            stone,
            ItemKind::OakLog,
            Direction::East,
            0.5,
            east,
            state(BlockKind::OakLog, &[("axis", "x")]),
        ),
        (
            stone,
            ItemKind::OakSlab,
            Direction::Up,
            1.,
            ABOVE,
            slab("bottom"),
        ),
        (
            stone,
            ItemKind::OakSlab,
            Direction::East,
            0.7,
            east,
            slab("top"),
        ),
        (
            slab("bottom"),
            ItemKind::OakSlab,
            Direction::Up,
            0.5,
            FLOOR,
            slab("double"),
        ),
        (
            stone,
            ItemKind::OakStairs,
            Direction::Up,
            1.,
            ABOVE,
            // we're looking south by default
            state(
                BlockKind::OakStairs,
                &[
                    ("facing", "south"),
                    ("half", "bottom"),
                    ("shape", "straight"),
                    ("waterlogged", "false"),
                ],
            ),
        ),
        (
            BlockKind::ShortGrass.into(),
            ItemKind::Dirt,
            Direction::Up,
            0.5,
            FLOOR,
            BlockKind::Dirt.into(),
        ),
        // this opens the crafting table
        (
            BlockKind::CraftingTable.into(),
            ItemKind::Dirt,
            Direction::Up,
            1.,
            ABOVE,
            BlockState::AIR,
        ),
        // which way these are placed depends on more things
        (
            stone,
            ItemKind::Chest,
            Direction::Up,
            1.,
            ABOVE,
            BlockState::AIR,
        ),
        (
            stone,
            ItemKind::Stick,
            Direction::Up,
            1.,
            ABOVE,
            BlockState::AIR,
        ),
    ] {
        let mut simulation = start(clicked, item);
        click(&mut simulation, direction, height);
        assert_eq!(
            simulation.get_block_state(pos),
            Some(expected),
            "{item:?} on {clicked:?}"
        );
    }
}

#[test]
fn test_cannot_place_inside_of_players() {
    let _lock = init();

    let mut simulation = start(BlockKind::Stone.into(), ItemKind::Cobblestone);
    simulation.receive_packet(ClientboundPlayerPosition {
        id: 2,
        change: azalea_protocol::common::movements::PositionMoveRotation {
            pos: Vec3::new(1.5, 3., 3.5),
            delta: Vec3::ZERO,
            look_direction: LookDirection::default(),
        },
        relative: azalea_protocol::common::movements::RelativeMovements::all_absolute(),
    });
    simulation.tick();
    click(&mut simulation, Direction::Up, 1.);
    assert_eq!(simulation.get_block_state(ABOVE), Some(BlockState::AIR));
}
