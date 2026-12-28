//! Living entities pushing each other apart when they overlap.

use std::collections::HashSet;

use azalea_core::{game_type::GameMode, position::Vec3};
use azalea_entity::{
    Dead, EntityKindComponent, EntityUuid, HasClientLoaded, LocalEntity, OnClimbable, Physics,
    Position,
    dimensions::EntityDimensions,
    metadata::{AbstractLiving, Player, SleepingPos},
};
use azalea_registry::builtin::EntityKind;
use azalea_world::{WorldName, Worlds};
use bevy_ecs::prelude::*;

use crate::collision_impl::entity_collisions::{AabbQuery, get_entities};

/// Push our clients away from the living entities that they're overlapping
/// with.
///
/// In vanilla this is `LivingEntity::pushEntities`. A vanilla client only ever
/// pushes its own player, the other entities are moved by the server or by
/// their own client.
///
/// Team collision rules aren't implemented.
#[allow(clippy::type_complexity)]
pub fn push_entities(
    mut query: Query<
        (
            Entity,
            &EntityUuid,
            &mut Physics,
            &Position,
            &EntityDimensions,
            &OnClimbable,
            &WorldName,
            Option<&SleepingPos>,
            Option<&GameMode>,
        ),
        (
            With<LocalEntity>,
            With<Player>,
            With<HasClientLoaded>,
            Without<Dead>,
        ),
    >,
    pusher_query: Query<
        (
            &EntityUuid,
            &Position,
            &EntityKindComponent,
            Has<LocalEntity>,
        ),
        (With<AbstractLiving>, Without<Dead>),
    >,
    game_mode_query: Query<&GameMode>,
    aabb_query: AabbQuery,
    worlds: Res<Worlds>,
) {
    // if several of our clients are in the same world then there might be two
    // entities for the same player, and only the local one is up to date
    let local_uuids: HashSet<_> = query.iter().map(|(_, uuid, ..)| **uuid).collect();

    for (
        entity,
        uuid,
        mut physics,
        position,
        dimensions,
        on_climbable,
        world_name,
        sleeping_pos,
        game_mode,
    ) in &mut query
    {
        let is_sleeping = sleeping_pos.is_some_and(|pos| pos.is_some());
        if is_sleeping || **on_climbable || game_mode == Some(&GameMode::Spectator) {
            continue;
        }
        let Some(world) = worlds.get(world_name) else {
            continue;
        };

        let can_push = |candidate: Entity| {
            let Ok((other_uuid, _, kind, is_local)) = pusher_query.get(candidate) else {
                return false;
            };
            let is_outdated = !is_local && local_uuids.contains(&**other_uuid);
            let is_spectator = game_mode_query.get(candidate).ok() == Some(&GameMode::Spectator);
            **other_uuid != **uuid && !is_outdated && !is_spectator && pushes_players(**kind)
        };
        let pushers = get_entities(
            &world.read(),
            Some(entity),
            &dimensions.make_bounding_box(**position),
            &can_push,
            &aabb_query,
        );

        for (pusher, _) in pushers {
            if let Ok((_, pusher_position, _, _)) = pusher_query.get(pusher) {
                physics.velocity += push_from(**position, **pusher_position);
            }
        }
    }
}

/// The change in velocity from being pushed by an entity at `pusher` for one
/// tick.
fn push_from(position: Vec3, pusher: Vec3) -> Vec3 {
    let x = pusher.x - position.x;
    let z = pusher.z - position.z;
    // yes, vanilla really takes the square root of the longer axis instead of
    // the distance
    let longest = x.abs().max(z.abs());
    if longest < 0.01f32 as f64 {
        return Vec3::ZERO;
    }
    let root = longest.sqrt();
    let scale = (1. / root).min(1.) / root * 0.05f32 as f64;
    Vec3::new(-x * scale, 0., -z * scale)
}

/// Whether the entity pushes the players that touch it.
fn pushes_players(kind: EntityKind) -> bool {
    !matches!(
        kind,
        EntityKind::ArmorStand | EntityKind::Bat | EntityKind::Parrot
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_push_from() {
        let push = |x, z| push_from(Vec3::ZERO, Vec3::new(x, 0., z));
        assert_eq!(push(0.005, 0.), Vec3::ZERO);
        // the push gets weaker the closer they are
        assert!((push(0.25, 0.).x + 0.025).abs() < 1e-6);
        assert!((push(-1., 0.).x - 0.05).abs() < 1e-6);
        let diagonal = push(0.36, 0.18);
        assert!((diagonal.x + 0.03).abs() < 1e-6 && (diagonal.z + 0.015).abs() < 1e-6);
    }
}
