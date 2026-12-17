// Magic & staffs: spell definitions, mana costs and cooldowns.

use crate::items;

pub const MANA_MAX: f32 = 100.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spell {
    Fireball = 0,
    IceLance = 1,
    Heal = 2,
    Blink = 3,
}

pub const SPELL_NAMES: [&str; 4] = ["FIREBALL", "ICE LANCE", "HEALING LIGHT", "BLINK"];

pub fn staff_spell(item_id: u16) -> Option<Spell> {
    match item_id {
        items::ITEM_FIRE_STAFF => Some(Spell::Fireball),
        items::ITEM_ICE_STAFF => Some(Spell::IceLance),
        items::ITEM_HEAL_STAFF => Some(Spell::Heal),
        items::ITEM_TELEPORT_STAFF => Some(Spell::Blink),
        _ => None,
    }
}

pub fn mana_cost(spell: Spell) -> f32 {
    match spell {
        Spell::Fireball => 25.0,
        Spell::IceLance => 20.0,
        Spell::Heal => 35.0,
        Spell::Blink => 18.0,
    }
}

pub fn cooldown(spell: Spell) -> f32 {
    match spell {
        Spell::Fireball => 0.9,
        Spell::IceLance => 0.65,
        Spell::Heal => 2.2,
        Spell::Blink => 1.1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_staff_maps_to_a_distinct_spell_with_cost_and_cooldown() {
        let staves = [
            items::ITEM_FIRE_STAFF,
            items::ITEM_ICE_STAFF,
            items::ITEM_HEAL_STAFF,
            items::ITEM_TELEPORT_STAFF,
        ];
        let mut seen = Vec::new();
        for id in staves {
            let sp = staff_spell(id).expect("staff spell");
            assert!(!seen.contains(&sp));
            seen.push(sp);
            assert!(mana_cost(sp) > 0.0 && mana_cost(sp) <= MANA_MAX);
            assert!(cooldown(sp) > 0.0);
        }
        assert_eq!(seen.len(), 4);
        assert!(staff_spell(items::ITEM_STICK).is_none());
    }
}
