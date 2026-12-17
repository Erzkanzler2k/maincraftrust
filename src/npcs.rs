// Wandering NPCs: merchants and hermits with dialogue, shops and errands.

use glam::Vec3;

use crate::items::{self, ItemStack};
use crate::noise::{hash2, Rng};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NpcKind {
    Merchant,
    Hermit,
}

impl NpcKind {
    pub fn name(self, seed: u32) -> &'static str {
        match self {
            NpcKind::Merchant => ["BRAM THE TRADER", "MIRA THE PEDDLER", "OTTO THE PACKMAN"][(seed as usize) % 3],
            NpcKind::Hermit => ["OLD SAGE", "HEDGE WITCH", "FOREST HERMIT"][(seed as usize) % 3],
        }
    }
    pub fn greeting(self, seed: u32) -> &'static str {
        match (self, seed % 3) {
            (NpcKind::Merchant, 0) => "Rare goods from far roads! Care to trade?",
            (NpcKind::Merchant, 1) => "Everything has a price, friend. Ask for a task too.",
            (NpcKind::Merchant, _) => "You look like someone who knows a good deal.",
            (NpcKind::Hermit, 0) => "The forest whispers to those who listen.",
            (NpcKind::Hermit, 1) => "Herbs, charms... and advice, if you need it.",
            (NpcKind::Hermit, _) => "Sit a while. I can brew what you need.",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Wanderer {
    pub kind: NpcKind,
    pub pos: Vec3,
    pub yaw: f32,
    pub phase: f32,
    /// temporary encounter countdown (0 = persistent site NPC)
    pub timer: f32,
    /// deterministic visual/name seed
    pub seed: u32,
    /// site key for persistent NPCs (cell x, cell z, kind), None for roaming encounters
    pub site: Option<(i32, i32, u8)>,
}

impl Wanderer {
    pub fn name(&self) -> &'static str {
        self.kind.name(self.seed)
    }
}

/// Deterministic shop offers: (give stack, receive stack, stock).
pub fn shop_offers(kind: NpcKind, seed: u32) -> Vec<(ItemStack, ItemStack, u8)> {
    match kind {
        NpcKind::Merchant => vec![
            (ItemStack::new(items::ITEM_GOLD_INGOT, 4), ItemStack::new(items::ITEM_BLANK_RUNE, 2), 3),
            (ItemStack::new(items::ITEM_DIAMOND, 2), ItemStack::new(items::ITEM_RUNE_STORM, 1), 1),
            (ItemStack::new(items::ITEM_STRING, 8), ItemStack::new(items::ITEM_BACKPACK, 1), 1),
            (ItemStack::new(items::ITEM_GOLD_INGOT, 3), ItemStack::new(items::ITEM_HEALING_SALVE, 2), 2),
            (ItemStack::new(items::ITEM_WHEAT, 10), ItemStack::new(items::ITEM_GOLDEN_BREAD, 1), 2),
        ],
        NpcKind::Hermit => {
            let shift = (seed % 2) as usize;
            let mut v = vec![
                (ItemStack::new(items::ITEM_WHEAT, 4), ItemStack::new(items::ITEM_POTION_REGEN, 1), 2),
                (ItemStack::new(items::ITEM_RAW_FISH, 3), ItemStack::new(items::ITEM_POTION_NIGHT_VISION, 1), 1),
                (ItemStack::new(items::ITEM_STRING, 6), ItemStack::new(items::ITEM_FISHING_NET, 1), 1),
                (ItemStack::new(items::ITEM_GOLD_INGOT, 2), ItemStack::new(items::ITEM_PEARL, 1), 2),
                (ItemStack::new(items::ITEM_WHEAT, 5), ItemStack::new(items::ITEM_FERTILIZER, 3), 2),
            ];
            if shift == 1 {
                v.rotate_left(2);
            }
            v
        }
    }
}

/// Deterministic errand: (item to bring, count, reward stack).
pub fn pick_task(seed: u32) -> (ItemStack, ItemStack) {
    let mut rng = Rng::new((seed as u64).wrapping_mul(2654435761) | 1);
    let demands: [(u16, u8, u16, u8); 6] = [
        (items::ITEM_WHEAT, 8, items::ITEM_GOLD_INGOT, 2),
        (items::ITEM_RAW_FISH, 4, items::ITEM_DIAMOND, 1),
        (items::ITEM_COAL, 10, items::ITEM_IRON_INGOT, 3),
        (items::ITEM_STRING, 8, items::ITEM_PEARL, 1),
        (items::ITEM_STRAWBERRY, 6, items::ITEM_GOLD_INGOT, 2),
        (items::ITEM_BONE, 6, items::ITEM_AMETHYST_SHARD, 3),
    ];
    let i = rng.int(demands.len() as i32) as usize % demands.len();
    let (need, need_n, rew, rew_n) = demands[i];
    (ItemStack::new(need, need_n), ItemStack::new(rew, rew_n))
}

/// Pick a random errand seed from world/player context.
pub fn task_seed(world_seed: u32, x: i32, y: i32, z: i32) -> u32 {
    hash2(x.wrapping_mul(31).wrapping_add(z), y, world_seed.wrapping_add(0xE44A))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn npc_shops_and_errands_are_valid_and_deterministic() {
        for kind in [NpcKind::Merchant, NpcKind::Hermit] {
            assert!(!kind.name(1).is_empty());
            assert!(!kind.greeting(2).is_empty());
            for seed in [0u32, 5, 77] {
                let offers = shop_offers(kind, seed);
                assert!(offers.len() >= 4);
                for (give, get, stock) in offers {
                    assert_ne!(items::item_props(give.id).name, "UNKNOWN");
                    assert_ne!(items::item_props(get.id).name, "UNKNOWN");
                    assert_ne!(give.id, get.id);
                    assert!(give.count > 0 && get.count > 0 && stock > 0);
                }
            }
        }
        let (need, reward) = pick_task(42);
        let (need2, reward2) = pick_task(42);
        assert_eq!((need.id, need.count), (need2.id, need2.count));
        assert_eq!((reward.id, reward.count), (reward2.id, reward2.count));
        assert_ne!(need.id, reward.id);
        assert!(need.count >= 4 && reward.count >= 1);
        assert_ne!(items::item_props(need.id).name, "UNKNOWN");
    }
}
