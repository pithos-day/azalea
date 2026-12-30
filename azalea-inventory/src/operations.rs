use std::ops::RangeInclusive;

use azalea_buf::AzBuf;
use azalea_registry::{
    builtin::ItemKind,
    holder::{default::VANILLA_TAGS, tags::key::TagKey},
    item::{
        ItemComponentsExt, ItemStack, ItemStackData,
        components::{
            BrewingFuel, CookingFuel, Damage, Enchantments, EquipmentSlot, Equippable, MapId,
            MaxDamage, StoredEnchantments, Unbreakable,
        },
    },
    tags,
};

use crate::{
    AnvilMenuLocation, BeaconMenuLocation, BlastFurnaceMenuLocation, BrewingStandMenuLocation,
    CartographyTableMenuLocation, Crafter3x3MenuLocation, CraftingMenuLocation,
    EnchantmentMenuLocation, FurnaceMenuLocation, Generic3x3MenuLocation, Generic9x1MenuLocation,
    Generic9x2MenuLocation, Generic9x3MenuLocation, Generic9x4MenuLocation, Generic9x5MenuLocation,
    Generic9x6MenuLocation, GrindstoneMenuLocation, HopperMenuLocation, JukeboxMenuLocation,
    LoomMenuLocation, Menu, MenuLocation, MerchantMenuLocation, Player, PlayerMenuLocation,
    ShulkerBoxMenuLocation, SmithingMenuLocation, SmokerMenuLocation, StonecutterMenuLocation,
};

/// A type of click in a Minecraft inventory.
#[derive(Clone, Debug)]
pub enum ClickOperation {
    Pickup(PickupClick),
    QuickMove(QuickMoveClick),
    Swap(SwapClick),
    Clone(CloneClick),
    Throw(ThrowClick),
    QuickCraft(QuickCraftClick),
    PickupAll(PickupAllClick),
}
impl ClickOperation {
    /// Shortcut for [`PickupClick::Left`].
    pub fn left_click(slot: impl Into<usize>) -> Self {
        PickupClick::Left {
            slot: Some(slot.into() as u16),
        }
        .into()
    }
    /// Shortcut for [`PickupClick::Right`].
    pub fn right_click(slot: impl Into<usize>) -> Self {
        PickupClick::Right {
            slot: Some(slot.into() as u16),
        }
        .into()
    }
    /// Shortcut for [`QuickMoveClick::Left`].
    pub fn shift_click(slot: impl Into<usize>) -> Self {
        QuickMoveClick::Left {
            slot: slot.into() as u16,
        }
        .into()
    }
    /// Like pressing number keys while hovering over an item.
    ///
    /// The hotbar slot numbers are 0-indexed.
    ///
    /// This function is a shortcut for [`SwapClick`].
    pub fn hotbar_swap(slot: impl Into<usize>, hotbar_idx: u8) -> Self {
        SwapClick {
            source_slot: slot.into() as u16,
            target_slot: hotbar_idx,
        }
        .into()
    }
}

#[derive(Clone, Debug)]
pub enum PickupClick {
    /// Left mouse click.
    ///
    /// Note that in the protocol, None is represented as -999.
    Left { slot: Option<u16> },
    /// Right mouse click.
    ///
    /// Note that in the protocol, None is represented as -999.
    Right { slot: Option<u16> },
    /// Drop cursor stack.
    LeftOutside,
    /// Drop cursor single item.
    RightOutside,
}
impl From<PickupClick> for ClickOperation {
    fn from(click: PickupClick) -> Self {
        ClickOperation::Pickup(click)
    }
}

/// Shift click
#[derive(Clone, Debug)]
pub enum QuickMoveClick {
    /// Shift + left mouse click
    Left { slot: u16 },
    /// Shift + right mouse click (identical behavior)
    Right { slot: u16 },
}
impl From<QuickMoveClick> for ClickOperation {
    fn from(click: QuickMoveClick) -> Self {
        ClickOperation::QuickMove(click)
    }
}

/// Used when you press number keys or F in an inventory.
#[derive(Clone, Debug)]
pub struct SwapClick {
    pub source_slot: u16,
    /// 0-8 for hotbar slots, 40 for offhand, everything else is treated as a
    /// slot index.
    pub target_slot: u8,
}

impl From<SwapClick> for ClickOperation {
    fn from(click: SwapClick) -> Self {
        ClickOperation::Swap(click)
    }
}
/// Middle click, only defined for creative players in non-player
/// inventories.
#[derive(Clone, Debug)]
pub struct CloneClick {
    pub slot: u16,
}
impl From<CloneClick> for ClickOperation {
    fn from(click: CloneClick) -> Self {
        ClickOperation::Clone(click)
    }
}
#[derive(Clone, Debug)]
pub enum ThrowClick {
    /// Drop key (Q)
    Single { slot: u16 },
    /// Ctrl + drop key (Q)
    All { slot: u16 },
}
impl From<ThrowClick> for ClickOperation {
    fn from(click: ThrowClick) -> Self {
        ClickOperation::Throw(click)
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QuickCraftClick {
    pub kind: QuickCraftKind,
    pub status: QuickCraftStatus,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum QuickCraftKind {
    Left,
    Right,
    Middle,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum QuickCraftStatusKind {
    /// Starting drag
    Start,
    /// Add slot
    Add,
    /// Ending drag
    End,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum QuickCraftStatus {
    /// Starting drag
    Start,
    /// Add a slot.
    Add { slot: u16 },
    /// Ending drag
    End,
}
impl From<QuickCraftStatus> for QuickCraftStatusKind {
    fn from(status: QuickCraftStatus) -> Self {
        match status {
            QuickCraftStatus::Start => QuickCraftStatusKind::Start,
            QuickCraftStatus::Add { .. } => QuickCraftStatusKind::Add,
            QuickCraftStatus::End => QuickCraftStatusKind::End,
        }
    }
}

/// Double click.
#[derive(Clone, Debug)]
pub struct PickupAllClick {
    /// The slot that we're double clicking on.
    ///
    /// It should be empty or at least not pickup-able (since the carried item
    /// is used as the filter).
    pub slot: u16,
    /// Impossible in vanilla clients.
    pub reversed: bool,
}
impl From<PickupAllClick> for ClickOperation {
    fn from(click: PickupAllClick) -> Self {
        ClickOperation::PickupAll(click)
    }
}

impl ClickOperation {
    /// Return the slot number that this operation is acting on, if any.
    ///
    /// Note that in the protocol, "None" is represented as -999.
    pub fn slot_num(&self) -> Option<u16> {
        match self {
            ClickOperation::Pickup(pickup) => match pickup {
                PickupClick::Left { slot } => *slot,
                PickupClick::Right { slot } => *slot,
                PickupClick::LeftOutside => None,
                PickupClick::RightOutside => None,
            },
            ClickOperation::QuickMove(quick_move) => match quick_move {
                QuickMoveClick::Left { slot } => Some(*slot),
                QuickMoveClick::Right { slot } => Some(*slot),
            },
            ClickOperation::Swap(swap) => Some(swap.source_slot),
            ClickOperation::Clone(clone) => Some(clone.slot),
            ClickOperation::Throw(throw) => match throw {
                ThrowClick::Single { slot } => Some(*slot),
                ThrowClick::All { slot } => Some(*slot),
            },
            ClickOperation::QuickCraft(quick_craft) => match quick_craft.status {
                QuickCraftStatus::Start => None,
                QuickCraftStatus::Add { slot } => Some(slot),
                QuickCraftStatus::End => None,
            },
            ClickOperation::PickupAll(pickup_all) => Some(pickup_all.slot),
        }
    }

    pub fn button_num(&self) -> u8 {
        match self {
            ClickOperation::Pickup(pickup) => match pickup {
                PickupClick::Left { .. } => 0,
                PickupClick::Right { .. } => 1,
                PickupClick::LeftOutside => 0,
                PickupClick::RightOutside => 1,
            },
            ClickOperation::QuickMove(quick_move) => match quick_move {
                QuickMoveClick::Left { .. } => 0,
                QuickMoveClick::Right { .. } => 1,
            },
            ClickOperation::Swap(swap) => swap.target_slot,
            ClickOperation::Clone(_) => 2,
            ClickOperation::Throw(throw) => match throw {
                ThrowClick::Single { .. } => 0,
                ThrowClick::All { .. } => 1,
            },
            ClickOperation::QuickCraft(quick_craft) => match quick_craft {
                QuickCraftClick {
                    kind: QuickCraftKind::Left,
                    status: QuickCraftStatus::Start,
                } => 0,
                QuickCraftClick {
                    kind: QuickCraftKind::Right,
                    status: QuickCraftStatus::Start,
                } => 4,
                QuickCraftClick {
                    kind: QuickCraftKind::Middle,
                    status: QuickCraftStatus::Start,
                } => 8,
                QuickCraftClick {
                    kind: QuickCraftKind::Left,
                    status: QuickCraftStatus::Add { .. },
                } => 1,
                QuickCraftClick {
                    kind: QuickCraftKind::Right,
                    status: QuickCraftStatus::Add { .. },
                } => 5,
                QuickCraftClick {
                    kind: QuickCraftKind::Middle,
                    status: QuickCraftStatus::Add { .. },
                } => 9,
                QuickCraftClick {
                    kind: QuickCraftKind::Left,
                    status: QuickCraftStatus::End,
                } => 2,
                QuickCraftClick {
                    kind: QuickCraftKind::Right,
                    status: QuickCraftStatus::End,
                } => 6,
                QuickCraftClick {
                    kind: QuickCraftKind::Middle,
                    status: QuickCraftStatus::End,
                } => 10,
            },
            ClickOperation::PickupAll(_) => 0,
        }
    }

    pub fn click_type(&self) -> ClickType {
        match self {
            ClickOperation::Pickup(_) => ClickType::Pickup,
            ClickOperation::QuickMove(_) => ClickType::QuickMove,
            ClickOperation::Swap(_) => ClickType::Swap,
            ClickOperation::Clone(_) => ClickType::Clone,
            ClickOperation::Throw(_) => ClickType::Throw,
            ClickOperation::QuickCraft(_) => ClickType::QuickCraft,
            ClickOperation::PickupAll(_) => ClickType::PickupAll,
        }
    }
}

#[derive(AzBuf, Clone, Copy, Debug, PartialEq)]
pub enum ClickType {
    Pickup = 0,
    QuickMove = 1,
    Swap = 2,
    Clone = 3,
    Throw = 4,
    QuickCraft = 5,
    PickupAll = 6,
}

impl Menu {
    /// Shift-click a slot in this menu.
    ///
    /// Keep in mind that this doesn't send any packets to the server, it just
    /// mutates this specific `Menu`.
    pub fn quick_move_stack(&mut self, slot_index: usize) -> ItemStack {
        let slot = self.slot(slot_index);
        let Some(clicked) = slot else {
            return ItemStack::Empty;
        };
        let clicked = clicked.clone();
        if self.quick_move_stack_result(slot_index) {
            clicked
        } else {
            ItemStack::Empty
        }
    }

    fn quick_move_stack_result(&mut self, slot_index: usize) -> bool {
        self.quick_move_targets(slot_index)
            .into_iter()
            .any(|target| self.try_move_item_to_slots(slot_index, target))
    }

    /// Where the item in the slot goes when it's shift-clicked.
    ///
    /// The item goes to the first of these that has any room for it.
    fn quick_move_targets(&self, slot_index: usize) -> Vec<QuickMoveTarget> {
        let Some(item) = self.slot(slot_index).and_then(ItemStack::as_present) else {
            return vec![];
        };
        let location = self
            .location_for_slot(slot_index)
            .expect("we just checked to make sure the slot is Some above, so this shouldn't be able to error");

        let to_player = || vec![forwards(self.player_slots_range())];
        let to_player_backwards = || vec![backwards(self.player_slots_range())];
        // shift-clicking in hotbar moves to inventory, and vice versa
        let toggle_hotbar = || {
            forwards(if self.is_hotbar_slot(slot_index) {
                self.player_slots_without_hotbar_range()
            } else {
                self.hotbar_slots_range()
            })
        };
        let is_empty = |slot: usize| self.slot(slot).is_some_and(ItemStack::is_empty);
        // the slots that are meant for this item, or to the other part of the
        // inventory if there aren't any
        let to_fitting = |slots: RangeInclusive<usize>| {
            let fitting = slots
                .into_iter()
                .find(|slot| self.may_place(*slot, item))
                .map(|slot| forwards(slot..=slot));
            vec![fitting.unwrap_or_else(toggle_hotbar)]
        };

        match location {
            MenuLocation::Player(l) => match l {
                PlayerMenuLocation::CraftResult => vec![backwards(Player::INVENTORY_SLOTS)],
                PlayerMenuLocation::Craft | PlayerMenuLocation::Armor => {
                    vec![forwards(Player::INVENTORY_SLOTS)]
                }
                PlayerMenuLocation::Inventory | PlayerMenuLocation::Offhand => {
                    if let Some(worn) = worn_slot(item).filter(|slot| is_empty(*slot)) {
                        vec![forwards(worn..=worn)]
                    } else if l == PlayerMenuLocation::Offhand {
                        vec![forwards(Player::INVENTORY_SLOTS)]
                    } else if Player::is_hotbar_slot(slot_index) {
                        vec![forwards(Player::INVENTORY_WITHOUT_HOTBAR_SLOTS)]
                    } else {
                        vec![forwards(Player::HOTBAR_SLOTS)]
                    }
                }
            },

            MenuLocation::Generic9x1(Generic9x1MenuLocation::Contents)
            | MenuLocation::Generic9x2(Generic9x2MenuLocation::Contents)
            | MenuLocation::Generic9x3(Generic9x3MenuLocation::Contents)
            | MenuLocation::Generic9x4(Generic9x4MenuLocation::Contents)
            | MenuLocation::Generic9x5(Generic9x5MenuLocation::Contents)
            | MenuLocation::Generic9x6(Generic9x6MenuLocation::Contents)
            | MenuLocation::Generic3x3(Generic3x3MenuLocation::Contents)
            | MenuLocation::Crafter3x3(Crafter3x3MenuLocation::Contents)
            | MenuLocation::Hopper(HopperMenuLocation::Contents)
            | MenuLocation::ShulkerBox(ShulkerBoxMenuLocation::Contents)
            | MenuLocation::Jukebox(JukeboxMenuLocation::Contents) => to_player_backwards(),
            MenuLocation::Generic9x1(Generic9x1MenuLocation::Player)
            | MenuLocation::Generic9x2(Generic9x2MenuLocation::Player)
            | MenuLocation::Generic9x3(Generic9x3MenuLocation::Player)
            | MenuLocation::Generic9x4(Generic9x4MenuLocation::Player)
            | MenuLocation::Generic9x5(Generic9x5MenuLocation::Player)
            | MenuLocation::Generic9x6(Generic9x6MenuLocation::Player)
            | MenuLocation::Generic3x3(Generic3x3MenuLocation::Player)
            | MenuLocation::Crafter3x3(Crafter3x3MenuLocation::Player)
            | MenuLocation::Hopper(HopperMenuLocation::Player)
            | MenuLocation::ShulkerBox(ShulkerBoxMenuLocation::Player)
            | MenuLocation::Jukebox(JukeboxMenuLocation::Player) => {
                vec![forwards(0..=*self.player_slots_range().start() - 1)]
            }
            // the book can't be moved by clicking on it
            MenuLocation::Lectern(_) => vec![],

            MenuLocation::Anvil(l) => match l {
                AnvilMenuLocation::Result => to_player_backwards(),
                AnvilMenuLocation::First | AnvilMenuLocation::Second => to_player(),
                AnvilMenuLocation::Player => {
                    vec![forwards(Menu::ANVIL_FIRST_SLOT..=Menu::ANVIL_SECOND_SLOT)]
                }
            },
            // the server knows which items are used for smithing, but we don't
            MenuLocation::Smithing(l) => match l {
                SmithingMenuLocation::Result => to_player_backwards(),
                SmithingMenuLocation::Player => vec![
                    forwards(Menu::SMITHING_TEMPLATE_SLOT..=Menu::SMITHING_ADDITIONAL_SLOT),
                    toggle_hotbar(),
                ],
                _ => to_player(),
            },
            MenuLocation::Beacon(l) => match l {
                BeaconMenuLocation::Payment => to_player_backwards(),
                BeaconMenuLocation::Player => {
                    let slot = Menu::BEACON_PAYMENT_SLOT;
                    if is_empty(slot) && self.may_place(slot, item) && item.count == 1 {
                        vec![forwards(slot..=slot)]
                    } else {
                        vec![toggle_hotbar()]
                    }
                }
            },
            MenuLocation::BlastFurnace(l) => match l {
                BlastFurnaceMenuLocation::Result => to_player_backwards(),
                BlastFurnaceMenuLocation::Player => vec![forwards(furnace_slot(item))],
                _ => to_player(),
            },
            MenuLocation::Furnace(l) => match l {
                FurnaceMenuLocation::Result => to_player_backwards(),
                FurnaceMenuLocation::Player => vec![forwards(furnace_slot(item))],
                _ => to_player(),
            },
            MenuLocation::Smoker(l) => match l {
                SmokerMenuLocation::Result => to_player_backwards(),
                SmokerMenuLocation::Player => vec![forwards(furnace_slot(item))],
                _ => to_player(),
            },
            MenuLocation::BrewingStand(l) => match l {
                BrewingStandMenuLocation::Player => {
                    let ingredient = Menu::BREWING_STAND_INGREDIENT_SLOT;
                    let fuel = Menu::BREWING_STAND_FUEL_SLOT;
                    if self.may_place(fuel, item) {
                        vec![forwards(fuel..=fuel), forwards(ingredient..=ingredient)]
                    } else if is_bottle(item) {
                        vec![forwards(Menu::BREWING_STAND_BOTTLES_SLOTS)]
                    } else {
                        vec![forwards(ingredient..=ingredient), toggle_hotbar()]
                    }
                }
                _ => to_player_backwards(),
            },
            MenuLocation::Crafting(l) => match l {
                CraftingMenuLocation::Result => to_player_backwards(),
                CraftingMenuLocation::Grid => to_player(),
                CraftingMenuLocation::Player => {
                    vec![forwards(Menu::CRAFTING_GRID_SLOTS), toggle_hotbar()]
                }
            },
            MenuLocation::Enchantment(l) => match l {
                EnchantmentMenuLocation::Player => {
                    let lapis = Menu::ENCHANTMENT_LAPIS_SLOT;
                    let slot = if self.may_place(lapis, item) {
                        lapis
                    } else {
                        Menu::ENCHANTMENT_ITEM_SLOT
                    };
                    vec![forwards(slot..=slot)]
                }
                _ => to_player_backwards(),
            },
            MenuLocation::Grindstone(l) => match l {
                GrindstoneMenuLocation::Result => to_player_backwards(),
                GrindstoneMenuLocation::Player => {
                    let slots = Menu::GRINDSTONE_INPUT_SLOT..=Menu::GRINDSTONE_ADDITIONAL_SLOT;
                    if slots.clone().any(is_empty) {
                        vec![forwards(slots)]
                    } else {
                        vec![toggle_hotbar()]
                    }
                }
                _ => to_player(),
            },
            MenuLocation::Loom(l) => match l {
                LoomMenuLocation::Result => to_player_backwards(),
                LoomMenuLocation::Player => {
                    to_fitting(Menu::LOOM_BANNER_SLOT..=Menu::LOOM_PATTERN_SLOT)
                }
                _ => to_player(),
            },
            MenuLocation::Merchant(l) => match l {
                MerchantMenuLocation::Result => to_player_backwards(),
                MerchantMenuLocation::Player => vec![toggle_hotbar()],
                MerchantMenuLocation::Payments => to_player(),
            },
            MenuLocation::CartographyTable(l) => match l {
                CartographyTableMenuLocation::Result => to_player_backwards(),
                CartographyTableMenuLocation::Player => to_fitting(
                    Menu::CARTOGRAPHY_TABLE_MAP_SLOT..=Menu::CARTOGRAPHY_TABLE_ADDITIONAL_SLOT,
                ),
                _ => to_player(),
            },
            // the server knows which items can be cut, but we don't
            MenuLocation::Stonecutter(l) => match l {
                StonecutterMenuLocation::Result => to_player_backwards(),
                StonecutterMenuLocation::Input => to_player(),
                StonecutterMenuLocation::Player => vec![
                    forwards(Menu::STONECUTTER_INPUT_SLOT..=Menu::STONECUTTER_INPUT_SLOT),
                    toggle_hotbar(),
                ],
            },
        }
    }

    /// Whether the given item could be placed in this slot.
    ///
    /// This is based on what's visible to the client, so it's also `true` for
    /// slots where only the server knows which items are allowed, like the
    /// ones in smithing tables.
    pub fn may_place(&self, target_slot_index: usize, item: &ItemStackData) -> bool {
        use MenuLocation as M;
        let Some(location) = self.location_for_slot(target_slot_index) else {
            return false;
        };
        let is_in = |tag: &TagKey<ItemKind>| VANILLA_TAGS[tag].contains(&item.kind);
        match location {
            M::Player(PlayerMenuLocation::CraftResult)
            | M::Anvil(AnvilMenuLocation::Result)
            | M::BlastFurnace(BlastFurnaceMenuLocation::Result)
            | M::CartographyTable(CartographyTableMenuLocation::Result)
            | M::Crafting(CraftingMenuLocation::Result)
            | M::Furnace(FurnaceMenuLocation::Result)
            | M::Grindstone(GrindstoneMenuLocation::Result)
            | M::Loom(LoomMenuLocation::Result)
            | M::Merchant(MerchantMenuLocation::Result)
            | M::Smithing(SmithingMenuLocation::Result)
            | M::Smoker(SmokerMenuLocation::Result)
            | M::Stonecutter(StonecutterMenuLocation::Result) => false,

            M::Player(PlayerMenuLocation::Armor) => worn_slot(item) == Some(target_slot_index),
            M::Beacon(BeaconMenuLocation::Payment) => is_in(tags::items::BEACON_PAYMENT_ITEMS),
            M::BlastFurnace(BlastFurnaceMenuLocation::Fuel)
            | M::Furnace(FurnaceMenuLocation::Fuel)
            | M::Smoker(SmokerMenuLocation::Fuel) => {
                item.get_component::<CookingFuel>().is_some() || item.kind == ItemKind::Bucket
            }
            M::BrewingStand(BrewingStandMenuLocation::Bottles) => is_bottle(item),
            M::BrewingStand(BrewingStandMenuLocation::Fuel) => {
                item.get_component::<BrewingFuel>().is_some()
            }
            M::Enchantment(EnchantmentMenuLocation::Lapis) => item.kind == ItemKind::LapisLazuli,
            M::Grindstone(GrindstoneMenuLocation::Input | GrindstoneMenuLocation::Additional) => {
                is_damageable(item) || has_enchantments(item)
            }
            M::Loom(LoomMenuLocation::Banner) => is_in(tags::items::BANNERS),
            M::Loom(LoomMenuLocation::Dye) => is_in(tags::items::LOOM_DYES),
            M::Loom(LoomMenuLocation::Pattern) => is_in(tags::items::LOOM_PATTERNS),
            M::ShulkerBox(ShulkerBoxMenuLocation::Contents) => !is_in(tags::items::SHULKER_BOXES),
            M::CartographyTable(CartographyTableMenuLocation::Map) => {
                item.get_component::<MapId>().is_some()
            }
            M::CartographyTable(CartographyTableMenuLocation::Additional) => matches!(
                item.kind,
                ItemKind::Paper | ItemKind::Map | ItemKind::GlassPane
            ),
            _ => true,
        }
    }

    /// Whether the item in the given slot could be clicked and picked up.
    ///
    /// This doesn't check for the things that depend on more than what's in
    /// the slots, like having enough levels to take the result of an anvil.
    pub fn may_pickup(&self, source_slot_index: usize) -> bool {
        match self.location_for_slot(source_slot_index) {
            Some(MenuLocation::Lectern(_)) | None => false,
            Some(_) => true,
        }
    }

    /// Whether the item in the slot can be picked up and placed.
    pub fn allow_modification(&self, target_slot_index: usize) -> bool {
        if !self.may_pickup(target_slot_index) {
            return false;
        }
        let item = self.slot(target_slot_index).unwrap();
        // the default here probably doesn't matter since we should only be
        // calling this if we already checked that the slot isn't empty
        item.as_present()
            .is_some_and(|item| self.may_place(target_slot_index, item))
    }

    /// Get the maximum number of the item that can be placed in this slot.
    pub fn max_stack_size(&self, target_slot_index: usize, item: &ItemStackData) -> i32 {
        use MenuLocation as M;
        let is_for_one = match self.location_for_slot(target_slot_index) {
            Some(
                M::Player(PlayerMenuLocation::Armor)
                | M::Beacon(BeaconMenuLocation::Payment)
                | M::BrewingStand(BrewingStandMenuLocation::Bottles)
                | M::Enchantment(EnchantmentMenuLocation::Item),
            ) => true,
            Some(
                M::BlastFurnace(BlastFurnaceMenuLocation::Fuel)
                | M::Furnace(FurnaceMenuLocation::Fuel)
                | M::Smoker(SmokerMenuLocation::Fuel),
            ) => item.kind == ItemKind::Bucket,
            _ => false,
        };
        if is_for_one { 1 } else { item.max_stack_size() }
    }

    /// Try moving an item to a set of slots in this menu.
    ///
    /// Like vanilla, this only fills up one empty slot at a time, so it might
    /// have to be called again to move the rest.
    ///
    /// Returns whether any of the items were moved.
    fn try_move_item_to_slots(
        &mut self,
        item_slot_index: usize,
        QuickMoveTarget {
            slots,
            is_backwards,
        }: QuickMoveTarget,
    ) -> bool {
        let Some(mut item) = self
            .slot(item_slot_index)
            .and_then(ItemStack::as_present)
            .cloned()
        else {
            return false;
        };
        let original_count = item.count;
        let mut slots = slots.collect::<Vec<_>>();
        if is_backwards {
            slots.reverse();
        }

        // first see if we can stack it with another item
        if item.stackable() {
            for &slot in &slots {
                let limit = self.max_stack_size(slot, &item);
                let Some(ItemStack::Present(target)) = self.slot_mut(slot) else {
                    continue;
                };
                if target.is_same_item_and_components(&item) {
                    let moved = item.count.min(limit - target.count).max(0);
                    item.count -= moved;
                    target.count += moved;
                }
            }
        }

        // and if not then just try putting it in an empty slot
        let empty_slot = slots.into_iter().find(|&slot| {
            self.slot(slot).is_some_and(ItemStack::is_empty) && self.may_place(slot, &item)
        });
        if item.count > 0
            && let Some(slot) = empty_slot
        {
            let limit = self.max_stack_size(slot, &item);
            let moved = item.split(item.count.min(limit) as u32);
            *self.slot_mut(slot).unwrap() = moved.into();
        }

        let is_changed = item.count != original_count;
        *self.slot_mut(item_slot_index).unwrap() = if item.is_empty() {
            ItemStack::Empty
        } else {
            item.into()
        };
        is_changed
    }
}

/// Some slots that an item might go to when it's shift-clicked.
struct QuickMoveTarget {
    slots: RangeInclusive<usize>,
    /// Whether the last slots are filled first.
    is_backwards: bool,
}
fn forwards(slots: RangeInclusive<usize>) -> QuickMoveTarget {
    QuickMoveTarget {
        slots,
        is_backwards: false,
    }
}
fn backwards(slots: RangeInclusive<usize>) -> QuickMoveTarget {
    QuickMoveTarget {
        slots,
        is_backwards: true,
    }
}

/// The slot in the player's inventory menu where the item is worn or held in
/// the offhand, or `None` if it can't be equipped by players.
fn worn_slot(item: &ItemStackData) -> Option<usize> {
    let armor = *Player::ARMOR_SLOTS.start();
    match item.get_component::<Equippable>()?.slot {
        EquipmentSlot::Head => Some(armor),
        EquipmentSlot::Chest => Some(armor + 1),
        EquipmentSlot::Legs => Some(armor + 2),
        EquipmentSlot::Feet => Some(armor + 3),
        EquipmentSlot::Offhand => Some(Player::OFFHAND_SLOT),
        EquipmentSlot::Mainhand | EquipmentSlot::Body | EquipmentSlot::Saddle => None,
    }
}

/// The slot of a furnace, blast furnace, or smoker that an item from the
/// player's inventory goes to.
///
/// The server knows which items can be smelted, but we don't, so this assumes
/// that logs are the only fuel that can also be smelted.
fn furnace_slot(item: &ItemStackData) -> RangeInclusive<usize> {
    let is_fuel = item.get_component::<CookingFuel>().is_some()
        && !VANILLA_TAGS[tags::items::LOGS_THAT_BURN].contains(&item.kind);
    let slot = if is_fuel {
        Menu::FURNACE_FUEL_SLOT
    } else {
        Menu::FURNACE_INGREDIENT_SLOT
    };
    slot..=slot
}

fn is_bottle(item: &ItemStackData) -> bool {
    matches!(
        item.kind,
        ItemKind::Potion
            | ItemKind::SplashPotion
            | ItemKind::LingeringPotion
            | ItemKind::GlassBottle
    )
}

// ItemStack.isDamageableItem
fn is_damageable(item: &ItemStackData) -> bool {
    item.get_component::<MaxDamage>().is_some()
        && item.get_component::<Damage>().is_some()
        && item.get_component::<Unbreakable>().is_none()
}

// EnchantmentHelper.hasAnyEnchantments
fn has_enchantments(item: &ItemStackData) -> bool {
    item.get_component::<Enchantments>()
        .is_some_and(|e| !e.levels.is_empty())
        || item
            .get_component::<StoredEnchantments>()
            .is_some_and(|e| !e.enchantments.is_empty())
}
