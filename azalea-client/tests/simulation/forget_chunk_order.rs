use azalea_client::{local_player::WorldHolder, test_utils::prelude::*};
use azalea_core::{identifier::Identifier, position::ChunkPos};
use azalea_entity::inventory::Inventory;
use azalea_protocol::packets::{
    ConnectionProtocol,
    game::{ClientboundForgetLevelChunk, ClientboundSetCursorItem, ClientboundSetPlayerInventory},
};
use azalea_registry::{builtin::ItemKind, data::DimensionKind, item::ItemStack};

fn has_chunk(simulation: &Simulation, pos: ChunkPos) -> bool {
    let world_holder = simulation.component::<WorldHolder>();
    let partial_world = world_holder.partial.read();
    partial_world.chunks.limited_get(&pos).is_some()
}

#[test]
fn test_chunks_are_loaded_and_forgotten_in_order() {
    let _lock = init();
    let mut simulation = Simulation::new(ConnectionProtocol::Game);
    simulation.receive_packet(default_login_packet());
    simulation.tick();

    let pos = ChunkPos::new(0, 0);
    let chunk = || make_basic_empty_chunk(pos, (384 + 64) / 16);

    // all of these arrive in the same update
    simulation.receive_packet(chunk());
    simulation.receive_packet(ClientboundForgetLevelChunk { pos });
    simulation.tick();
    assert!(!has_chunk(&simulation, pos));

    simulation.receive_packet(chunk());
    simulation.receive_packet(ClientboundForgetLevelChunk { pos });
    simulation.receive_packet(chunk());
    simulation.tick();
    assert!(has_chunk(&simulation, pos));

    // chunks from before a respawn are for the previous world
    simulation.receive_packet(ClientboundForgetLevelChunk { pos });
    simulation.receive_packet(chunk());
    simulation.receive_packet(make_basic_respawn_packet(
        DimensionKind::Overworld,
        Identifier::new("azalea:overworld"),
    ));
    simulation.tick();
    assert!(!has_chunk(&simulation, pos));

    simulation.receive_packet(chunk());
    simulation.tick();
    assert!(has_chunk(&simulation, pos));
}

#[test]
fn test_server_corrects_the_inventory() {
    let _lock = init();
    let mut simulation = Simulation::new(ConnectionProtocol::Game);
    simulation.receive_packet(default_login_packet());
    simulation.tick();

    let item = |kind| ItemStack::new(kind, 1);
    simulation.receive_packet(ClientboundSetCursorItem {
        contents: item(ItemKind::Apple),
    });
    for (slot, kind) in [
        (0, ItemKind::Stone),
        (9, ItemKind::Dirt),
        (36, ItemKind::IronBoots),
        (39, ItemKind::IronHelmet),
        (40, ItemKind::Shield),
    ] {
        simulation.receive_packet(ClientboundSetPlayerInventory {
            slot,
            contents: item(kind),
        });
    }
    simulation.tick();

    simulation.with_component::<Inventory>(|inventory| {
        assert_eq!(inventory.carried, item(ItemKind::Apple));
        let slots = inventory.inventory_menu.slots();
        assert_eq!(slots[36], item(ItemKind::Stone));
        assert_eq!(slots[9], item(ItemKind::Dirt));
        assert_eq!(slots[8], item(ItemKind::IronBoots));
        assert_eq!(slots[5], item(ItemKind::IronHelmet));
        assert_eq!(slots[45], item(ItemKind::Shield));
    });
}
