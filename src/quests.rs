// Village contracts / quest board: deterministic offers, active contract state and labels.

use crate::items::{self, Inventory};
use crate::mobs::MobKind;
use crate::noise::Rng;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum QuestKind {
    Collect = 0,
    Hunt = 1,
}

#[derive(Clone, Copy, Debug)]
pub struct QuestDef {
    pub kind: QuestKind,
    /// item id for Collect, MobKind index for Hunt
    pub target: u16,
    pub need: u32,
    pub reward_item: u16,
    pub reward_count: u8,
}

#[derive(Clone, Debug)]
pub struct ActiveQuest {
    pub kind: QuestKind,
    pub target: u16,
    pub need: u32,
    pub progress: u32,
    pub reward_item: u16,
    pub reward_count: u8,
}

impl QuestDef {
    pub fn title(&self) -> String {
        match self.kind {
            QuestKind::Collect => format!("SUPPLY: {} x{}", items::item_props(self.target).name, self.need),
            QuestKind::Hunt => format!("HUNT: {} x{}", mob_name(self.target), self.need),
        }
    }
    pub fn desc(&self) -> String {
        match self.kind {
            QuestKind::Collect => format!("Bring {} {} to the quest board", self.need, items::item_props(self.target).name),
            QuestKind::Hunt => format!("Defeat {} {} and return for the reward", self.need, mob_name(self.target)),
        }
    }
    pub fn reward_label(&self) -> String {
        format!("{} x{}", items::item_props(self.reward_item).name, self.reward_count)
    }
}

fn mob_name(target: u16) -> String {
    MobKind::from_index(target as u8)
        .map(|k| k.name().to_string())
        .unwrap_or_else(|| "MOB".to_string())
}

impl ActiveQuest {
    pub fn def(&self) -> QuestDef {
        QuestDef {
            kind: self.kind,
            target: self.target,
            need: self.need,
            reward_item: self.reward_item,
            reward_count: self.reward_count,
        }
    }
    pub fn title(&self) -> String {
        self.def().title()
    }
    pub fn desc(&self) -> String {
        self.def().desc()
    }
    pub fn reward_label(&self) -> String {
        self.def().reward_label()
    }
    /// Current progress: live inventory count for Collect, stored counter for Hunt.
    pub fn progress_for(&self, inv: &Inventory) -> u32 {
        match self.kind {
            QuestKind::Collect => inv.count(self.target).min(self.need),
            QuestKind::Hunt => self.progress.min(self.need),
        }
    }
    pub fn ready(&self, inv: &Inventory) -> bool {
        self.progress_for(inv) >= self.need
    }
}

/// Three deterministic contract offers for a board at `anchor` on `day`.
pub fn offers(seed: u32, day: i64, anchor: (i32, i32, i32), completed: u32) -> Vec<QuestDef> {
    let mut mix = seed as u64;
    mix ^= (day as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    mix ^= (anchor.0 as i64 as u64).wrapping_mul(0x100_0000_01B3);
    mix ^= (anchor.1 as u64).rotate_left(17);
    mix ^= (anchor.2 as u64).rotate_left(33);
    mix ^= (completed as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    let mut rng = Rng::new(mix | 1);

    let collect: [(u16, u32, u32); 6] = [
        (crate::block::OAK_PLANKS as u16, 16, 32),
        (crate::block::COBBLE as u16, 16, 32),
        (crate::items::ITEM_WHEAT, 12, 24),
        (crate::items::ITEM_IRON_INGOT, 4, 10),
        (crate::items::ITEM_COAL, 8, 16),
        (crate::items::ITEM_COPPER_INGOT, 6, 14),
    ];
    let hunt: [(u16, u32, u32); 6] = [
        (MobKind::Zombie.index() as u16, 4, 8),
        (MobKind::Skeleton.index() as u16, 4, 8),
        (MobKind::Spider.index() as u16, 4, 8),
        (MobKind::Creeper.index() as u16, 3, 5),
        (MobKind::Scorpion.index() as u16, 4, 7),
        (MobKind::Raider.index() as u16, 3, 5),
    ];
    let rewards: [(u16, u8); 5] = [
        (crate::items::ITEM_IRON_INGOT, 3),
        (crate::items::ITEM_GOLD_INGOT, 2),
        (crate::items::ITEM_DIAMOND, 1),
        (crate::items::ITEM_AMETHYST_SHARD, 6),
        (crate::items::ITEM_BREAD, 4),
    ];

    let mut out: Vec<QuestDef> = Vec::new();
    for _ in 0..12 {
        if out.len() >= 3 {
            break;
        }
        let kind = if rng.f32() < 0.55 { QuestKind::Collect } else { QuestKind::Hunt };
        let (target, need, mult) = match kind {
            QuestKind::Collect => {
                let (t, lo, hi) = collect[rng.int(collect.len() as i32) as usize];
                let n = lo + rng.int((hi - lo + 1) as i32) as u32;
                (t, n, 1u8)
            }
            QuestKind::Hunt => {
                let (t, lo, hi) = hunt[rng.int(hunt.len() as i32) as usize];
                let n = lo + rng.int((hi - lo + 1) as i32) as u32;
                (t, n, 2u8)
            }
        };
        if out.iter().any(|q| q.kind == kind && q.target == target) {
            continue;
        }
        let (ri, rc) = rewards[rng.int(rewards.len() as i32) as usize];
        out.push(QuestDef {
            kind,
            target,
            need,
            reward_item: ri,
            reward_count: (rc as u16 * mult as u16).min(64) as u8,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_are_deterministic_unique_and_nonzero() {
        let a = offers(42, 3, (10, 70, -5), 0);
        let b = offers(42, 3, (10, 70, -5), 0);
        assert_eq!(a.len(), 3);
        assert_eq!(b.len(), 3);
        for (x, y) in a.iter().zip(b.iter()) {
            assert_eq!(x.kind, y.kind);
            assert_eq!(x.target, y.target);
            assert_eq!(x.need, y.need);
            assert_eq!(x.reward_count, y.reward_count);
            assert!(x.need > 0 && x.reward_count > 0);
        }
        for i in 0..a.len() {
            for j in i + 1..a.len() {
                assert!(!(a[i].kind == a[j].kind && a[i].target == a[j].target), "duplicate offer");
            }
        }
        let c = offers(42, 4, (10, 70, -5), 0);
        let differs = c.iter().zip(a.iter()).any(|(x, y)| x.kind != y.kind || x.target != y.target || x.need != y.need);
        assert!(differs, "offers should change with the day");
    }
}
