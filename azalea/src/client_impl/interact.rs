use azalea_client::interact::{
    BlockStatePredictionHandler, EntityInteractEvent, StartUseItemEvent, pick::HitResultComponent,
    place::UseItemOnEvent,
};
use azalea_core::{hit_result::HitResult, position::BlockPos};
use azalea_protocol::packets::game::{s_interact::InteractionHand, s_use_item_on::BlockHit};
use bevy_ecs::entity::Entity;

use crate::{Client, client_impl::error::AzaleaResult};

impl Client {
    /// Returns the current [`HitResult`], which is the block or entity in the
    /// client's crosshair.
    pub fn hit_result(&self) -> AzaleaResult<HitResult> {
        Ok((**self.component::<HitResultComponent>()?).clone())
    }

    /// Right-click a block.
    ///
    /// The behavior of this depends on the target block,
    /// and it'll either place the block you're holding in your hand or use the
    /// block you clicked (like toggling a lever).
    ///
    /// Note that this may trigger anticheats as it doesn't take into account
    /// whether you're actually looking at the block.
    pub fn block_interact(&self, position: BlockPos) {
        self.ecs.write().write_message(StartUseItemEvent {
            entity: self.entity,
            hand: InteractionHand::MainHand,
            force_block: Some(position),
        });
    }

    /// Right-click the given part of a block with the item in our main hand.
    ///
    /// Unlike [`Self::block_interact`], this happens immediately and lets you
    /// choose where the block is clicked. See [`UseItemOnEvent`] for more
    /// details.
    pub fn use_item_on(&self, block_hit: BlockHit) {
        self.ecs.write().trigger(UseItemOnEvent {
            entity: self.entity,
            hand: InteractionHand::MainHand,
            block_hit,
        });
    }

    /// Whether the server hasn't responded yet to us having placed or broken
    /// this block, which means that it might still change back.
    pub fn is_predicting_block(&self, pos: BlockPos) -> bool {
        self.component::<BlockStatePredictionHandler>()
            .is_ok_and(|handler| handler.is_predicting(pos))
    }

    /// Right-click an entity.
    ///
    /// This can click through walls, which may trigger anticheats. If that
    /// behavior isn't desired, consider using [`Client::start_use_item`]
    /// instead.
    pub fn entity_interact(&self, entity: Entity) {
        self.ecs.write().trigger(EntityInteractEvent {
            client: self.entity,
            target: entity,
            location: None,
        });
    }

    /// Right-click the currently held item.
    ///
    /// If the item is consumable, then it'll act as if right-click was held
    /// until the item finishes being consumed. You can use this to eat food.
    ///
    /// If we're looking at a block or entity, then it will be clicked. Also see
    /// [`Client::block_interact`] and [`Client::entity_interact`].
    pub fn start_use_item(&self) {
        self.ecs.write().write_message(StartUseItemEvent {
            entity: self.entity,
            hand: InteractionHand::MainHand,
            force_block: None,
        });
    }
}
