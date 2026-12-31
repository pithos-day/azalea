use std::f64::consts::PI;

use azalea_client::mining::{Mining, MiningQueued, StopMiningBlockEvent};
use azalea_core::{
    position::{BlockPos, Vec3},
    tick::GameTick,
};
use azalea_entity::{
    Attributes, Jumping, LocalEntity, LookDirection, OnClimbable, Physics, Position,
    clamp_look_direction, dimensions::EntityDimensions, metadata::Player, update_dimensions,
};
use azalea_physics::{PhysicsSystems, collision::BlockWithShape};
use bevy_app::Update;
use bevy_ecs::prelude::*;
use tracing::trace;

use crate::{
    Client,
    app::{App, Plugin, PluginGroup, PluginGroupBuilder},
    ecs::{
        component::Component,
        entity::Entity,
        query::{With, Without},
        system::{Commands, Query},
    },
    mining_aim::{MiningAim, aim_to_mine},
    tick_broadcast::wait_for_broadcast,
};

#[derive(Clone, Default)]
pub struct BotPlugin;
impl Plugin for BotPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<LookAtEvent>()
            .add_message::<JumpEvent>()
            .add_systems(
                Update,
                (
                    insert_bot,
                    look_at_listener
                        .before(clamp_look_direction)
                        .after(update_dimensions),
                    jump_listener,
                ),
            )
            .add_systems(
                GameTick,
                stop_jumping
                    .after(PhysicsSystems)
                    .after(azalea_client::movement::send_player_input_packet),
            );
    }
}

/// A component that clients with [`BotPlugin`] will have.
///
/// If you just want to check if an entity is one of our bots, you should use
/// [`LocalEntity`].
#[derive(Component, Default)]
pub struct Bot {
    jumping_once: bool,
}

/// Insert the [`Bot`] component for any local players that don't have it.
#[allow(clippy::type_complexity)]
fn insert_bot(
    mut commands: Commands,
    mut query: Query<Entity, (Without<Bot>, With<LocalEntity>, With<Player>)>,
) {
    for entity in &mut query {
        commands.entity(entity).insert(Bot::default());
    }
}

fn stop_jumping(mut query: Query<(&mut Jumping, &mut Bot)>) {
    for (mut jumping, mut bot) in &mut query {
        if bot.jumping_once && **jumping {
            bot.jumping_once = false;
            **jumping = false;
        }
    }
}

impl Client {
    /// Queue a jump for the next tick.
    pub fn jump(&self) {
        let mut ecs = self.ecs.write();
        ecs.write_message(JumpEvent {
            entity: self.entity,
        });
    }

    /// Turn the bot's head to look at the coordinate in the world.
    ///
    /// To look at the center of a block, you should call [`BlockPos::center`].
    pub fn look_at(&self, position: Vec3) {
        let mut ecs = self.ecs.write();
        ecs.write_message(LookAtEvent {
            entity: self.entity,
            position,
        });
    }

    /// Wait for the specified number of ticks using
    /// [`Self::get_tick_broadcaster`].
    ///
    /// If you're going to run this in a loop, you may want to use that function
    /// instead and use the `Receiver` from it to avoid accidentally skipping
    /// ticks and having to wait longer.
    pub async fn wait_ticks(&self, n: usize) {
        let mut receiver = self.get_tick_broadcaster();
        for _ in 0..n {
            let _ = receiver.recv().await;
        }
    }
    /// Waits for the specified number of ECS `Update`s using
    /// [`Self::get_update_broadcaster`].
    ///
    /// These are basically equivalent to frames because even though we have no
    /// rendering, some game mechanics depend on frames.
    ///
    /// If you're going to run this in a loop, you may want to use that function
    /// instead and use the `Receiver` from it to avoid accidentally skipping
    /// ticks and having to wait longer.
    pub async fn wait_updates(&self, n: usize) {
        let mut receiver = self.get_update_broadcaster();
        for _ in 0..n {
            let _ = receiver.recv().await;
        }
    }

    /// Look at the center of a block and mine it.
    ///
    /// While hanging on a ladder or vines, the client sneaks so it doesn't
    /// slide down. If the block gets out of reach anyway, mining is aborted and
    /// the block stays.
    ///
    /// Vines, grass and such that are in front of the block are mined first,
    /// see [`aim_to_mine`].
    pub async fn mine(&self, position: BlockPos) {
        /// How many plants there could be in the way.
        const MAX_PLANTS: usize = 8;
        let mut hold = Hold {
            client: self,
            is_holding: false,
        };
        for _ in 0..=MAX_PLANTS {
            let (Ok(eye), Ok(world)) = (self.eye_position(), self.world()) else {
                return;
            };
            let aim = aim_to_mine(&world.read().chunks, eye, position);
            self.mine_at(aim, &mut hold).await;
            let is_left = world
                .read()
                .get_block_state(aim.block)
                .is_some_and(|state| !state.outline_shape(aim.block).is_empty());
            if aim.block == position || is_left {
                return;
            }
        }
    }

    async fn mine_at(&self, aim: MiningAim, hold: &mut Hold<'_>) {
        let position = aim.block;
        self.look_at(aim.point);
        self.wait_updates(1).await;
        self.start_mining(position);

        let mut receiver = self.get_tick_broadcaster();
        while wait_for_broadcast(&mut receiver).await {
            let (is_queued, is_mining, is_hanging) = {
                let ecs = self.ecs.read();
                let is_on_ground = ecs
                    .get::<Physics>(self.entity)
                    .is_some_and(|physics| physics.on_ground());
                (
                    // it's only queued until the tick after the event was
                    // handled
                    ecs.get::<MiningQueued>(self.entity).is_some(),
                    ecs.get::<Mining>(self.entity).is_some(),
                    !is_on_ground
                        && ecs
                            .get::<OnClimbable>(self.entity)
                            .is_some_and(|on_climbable| **on_climbable),
                )
            };
            if !is_queued && !is_mining {
                break;
            }
            if is_mining && !self.can_reach_to_mine(position) {
                // the server would refuse it, and we'd think that it's broken
                // until then
                self.ecs.write().write_message(StopMiningBlockEvent {
                    entity: self.entity,
                });
                self.wait_ticks(1).await;
                break;
            }
            if is_hanging {
                hold.start();
            }
        }
    }

    /// Whether the server would let us break the block from here.
    fn can_reach_to_mine(&self, position: BlockPos) -> bool {
        /// The same leniency as in `Player.isWithinBlockInteractionRange`.
        const LENIENCY: f64 = 1.;
        let Ok(eye) = self.eye_position() else {
            return false;
        };
        let range = self
            .query_self::<&Attributes, _>(|attributes| {
                attributes.block_interaction_range.calculate()
            })
            .unwrap_or(4.5);
        let low = position.to_vec3_floored();
        let nearest = Vec3::new(
            eye.x.clamp(low.x, low.x + 1.),
            eye.y.clamp(low.y, low.y + 1.),
            eye.z.clamp(low.z, low.z + 1.),
        );
        eye.distance_squared_to(nearest) < (range + LENIENCY).powi(2)
    }
}

/// Sneaks to stay on a ladder or vines, until it's dropped.
struct Hold<'a> {
    client: &'a Client,
    is_holding: bool,
}
impl Hold<'_> {
    fn start(&mut self) {
        if !self.is_holding && !self.client.crouching() {
            self.is_holding = true;
            self.client.set_crouching(true);
        }
    }
}
impl Drop for Hold<'_> {
    fn drop(&mut self) {
        if self.is_holding {
            self.client.set_crouching(false);
        }
    }
}

/// Event to jump once.
#[derive(Message)]
pub struct JumpEvent {
    pub entity: Entity,
}

pub fn jump_listener(
    mut query: Query<(&mut Jumping, &mut Bot)>,
    mut events: MessageReader<JumpEvent>,
) {
    for event in events.read() {
        if let Ok((mut jumping, mut bot)) = query.get_mut(event.entity) {
            **jumping = true;
            bot.jumping_once = true;
        }
    }
}

/// Make an entity look towards a certain position in the world.
#[derive(Message)]
pub struct LookAtEvent {
    pub entity: Entity,
    /// The position we want the entity to be looking at.
    pub position: Vec3,
}
fn look_at_listener(
    mut events: MessageReader<LookAtEvent>,
    mut query: Query<(&Position, &EntityDimensions, &mut LookDirection)>,
) {
    for event in events.read() {
        if let Ok((position, dimensions, mut look_direction)) = query.get_mut(event.entity) {
            let new_look_direction =
                direction_looking_at(position.up(dimensions.eye_height.into()), event.position);

            trace!("look at {} (currently at {})", event.position, **position);
            look_direction.update(new_look_direction);
        }
    }
}

/// Return the look direction that would make a client at `current` be
/// looking at `target`.
pub fn direction_looking_at(current: Vec3, target: Vec3) -> LookDirection {
    // borrowed from mineflayer's Bot.lookAt because i didn't want to do math
    let delta = target - current;
    let y_rot = (PI - f64::atan2(-delta.x, -delta.z)) * (180.0 / PI);
    let ground_distance = f64::sqrt(delta.x * delta.x + delta.z * delta.z);
    let x_rot = f64::atan2(delta.y, ground_distance) * -(180.0 / PI);

    LookDirection::new(y_rot as f32, x_rot as f32)
}

/// A [`PluginGroup`] for the plugins that add extra bot functionality to the
/// client.
pub struct DefaultBotPlugins;

impl PluginGroup for DefaultBotPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(BotPlugin)
            .add(crate::pathfinder::PathfinderPlugin)
            .add(crate::container::ContainerPlugin)
            .add(crate::auto_respawn::AutoRespawnPlugin)
            .add(crate::accept_resource_packs::AcceptResourcePacksPlugin)
            .add(crate::tick_broadcast::TickBroadcastPlugin)
            .add(crate::events::EventsPlugin)
            .add(crate::auto_reconnect::AutoReconnectPlugin)
    }
}
