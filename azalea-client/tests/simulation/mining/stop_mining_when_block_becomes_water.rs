use azalea_client::{
    mining::{Mining, StartMiningBlockEvent},
    test_utils::prelude::*,
};
use azalea_core::position::{BlockPos, ChunkPos};
use azalea_protocol::packets::{ConnectionProtocol, game::ClientboundBlockUpdate};
use azalea_registry::builtin::BlockKind;

/// The block can be broken before we start mining it (or by someone else), and
/// then water flows into its place. Water can't be mined, so we'd never stop.
#[test]
fn test_stop_mining_when_block_becomes_water() {
    let _lock = init();

    let mut simulation = Simulation::new(ConnectionProtocol::Game);
    simulation.receive_packet(default_login_packet());
    simulation.receive_packet(make_basic_empty_chunk(ChunkPos::new(0, 0), (384 + 64) / 16));
    simulation.tick();

    let pos = BlockPos::new(0, 2, 0);
    let set_block = |simulation: &mut Simulation, kind: BlockKind| {
        simulation.receive_packet(ClientboundBlockUpdate {
            pos,
            block_state: kind.into(),
        });
        simulation.tick();
    };
    set_block(&mut simulation, BlockKind::Stone);
    simulation.write_message(StartMiningBlockEvent {
        entity: simulation.entity,
        position: pos,
        force: true,
    });
    simulation.tick();
    simulation.tick();
    assert!(simulation.has_component::<Mining>());

    set_block(&mut simulation, BlockKind::Water);
    simulation.tick();
    assert!(!simulation.has_component::<Mining>());

    // and also if it was water from the start
    simulation.write_message(StartMiningBlockEvent {
        entity: simulation.entity,
        position: pos,
        force: true,
    });
    simulation.tick();
    simulation.tick();
    assert!(!simulation.has_component::<Mining>());
}
