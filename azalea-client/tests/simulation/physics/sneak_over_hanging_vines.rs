use azalea_client::{ClientMovementState, StartWalkEvent, WalkDirection, test_utils::prelude::*};
use azalea_core::position::{BlockPos, ChunkPos, Vec3};
use azalea_entity::{LookDirection, Position};
use azalea_protocol::{
    common::movements::{PositionMoveRotation, RelativeMovements},
    packets::{
        ConnectionProtocol,
        game::{ClientboundBlockUpdate, ClientboundPlayerPosition},
    },
};
use azalea_registry::builtin::BlockKind;

/// Climbable blocks keep a sneaking player from sliding down, which makes them
/// not be on the ground, but they still mustn't be able to walk off of the
/// edge.
#[test]
fn test_sneak_over_hanging_vines() {
    let _lock = init();

    let mut simulation = Simulation::new(ConnectionProtocol::Game);
    simulation.receive_packet(default_login_packet());
    simulation.tick();

    simulation.receive_packet(make_basic_empty_chunk(ChunkPos::new(0, 0), (384 + 64) / 16));
    for (pos, block) in [
        (BlockPos::new(0, 119, 0), BlockKind::Stone),
        (BlockPos::new(0, 121, 1), BlockKind::CaveVinesPlant),
        (BlockPos::new(0, 120, 1), BlockKind::CaveVinesPlant),
        (BlockPos::new(0, 119, 1), BlockKind::CaveVines),
    ] {
        simulation.receive_packet(ClientboundBlockUpdate {
            pos,
            block_state: block.into(),
        });
    }
    simulation.receive_packet(ClientboundPlayerPosition {
        id: 1,
        change: PositionMoveRotation {
            pos: Vec3::new(0.5, 120., 0.5),
            delta: Vec3::ZERO,
            look_direction: LookDirection::default(),
        },
        relative: RelativeMovements::all_absolute(),
    });
    for _ in 0..3 {
        simulation.tick();
    }

    simulation.with_component_mut::<ClientMovementState>(|p| p.trying_to_crouch = true);
    simulation.tick();
    simulation.write_message(StartWalkEvent {
        entity: simulation.entity,
        direction: WalkDirection::Forward,
    });
    for _ in 0..60 {
        simulation.tick();
    }

    let position = simulation.component::<Position>();
    assert_eq!(position.y, 120.);
    assert!(position.z > 1.2, "should lean out: {position:?}");
    assert!(position.z <= 1.3, "walked off of the edge: {position:?}");
}
