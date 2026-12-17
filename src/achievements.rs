// Achievements: ~20 goals with toasts, progress screen (L) and save persistence.

pub struct Achievement {
    pub key: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
}

pub const LIST: [Achievement; 45] = [
    Achievement { key: "wood", name: "Getting Wood", desc: "Break a tree log" },
    Achievement { key: "bench", name: "Benchmarking", desc: "Place a crafting table" },
    Achievement { key: "stone_age", name: "Stone Age", desc: "Mine stone" },
    Achievement { key: "furnace", name: "Hot Topic", desc: "Place a furnace" },
    Achievement { key: "first_tool", name: "Time to Mine", desc: "Craft any tool or weapon" },
    Achievement { key: "copper_age", name: "Copper Age", desc: "Craft a copper tool" },
    Achievement { key: "iron_age", name: "Acquire Hardware", desc: "Smelt an iron ingot" },
    Achievement { key: "diamonds", name: "DIAMONDS!", desc: "Pick up a diamond" },
    Achievement { key: "obsidian_tools", name: "Dark Steel", desc: "Craft an obsidian tool" },
    Achievement { key: "monster_hunter", name: "Monster Hunter", desc: "Kill a hostile mob" },
    Achievement { key: "nether", name: "We Need to Go Deeper", desc: "Enter the Nether" },
    Achievement { key: "the_end", name: "The End?", desc: "Enter the End" },
    Achievement { key: "dragon", name: "Free the End", desc: "Defeat the Ender Dragon" },
    Achievement { key: "trade", name: "What a Deal!", desc: "Trade with a villager" },
    Achievement { key: "potion", name: "Local Brewery", desc: "Brew a potion" },
    Achievement { key: "drink_potion", name: "Alchemist", desc: "Drink a potion" },
    Achievement { key: "food", name: "Delicious Food", desc: "Eat something" },
    Achievement { key: "tnt", name: "Demolition Expert", desc: "Ignite TNT" },
    Achievement { key: "amethyst", name: "Crystal Collector", desc: "Pick up an amethyst block" },
    Achievement { key: "backpack", name: "Pack Rat", desc: "Open a backpack" },
    Achievement { key: "caravan", name: "Caravan Trader", desc: "Trade with a wandering caravan" },
    Achievement { key: "meteor", name: "Shooting Star", desc: "Mine a fallen meteor shard" },
    Achievement { key: "crystal_warden", name: "Gem Breaker", desc: "Defeat the Crystal Warden" },
    Achievement { key: "frost_titan", name: "Thawed", desc: "Defeat the Frost Titan" },
    Achievement { key: "enchant", name: "Enchanter", desc: "Enchant an item at an anvil" },
    Achievement { key: "quest", name: "Contractor", desc: "Complete a village contract" },
    Achievement { key: "fishing", name: "Angler", desc: "Catch a fish with a fishing rod" },
    Achievement { key: "pet", name: "Best Friend", desc: "Tame a pet" },
    Achievement { key: "aether", name: "Above the Clouds", desc: "Enter the Aether" },
    Achievement { key: "sky_warden", name: "Cloudbreaker", desc: "Defeat the Sky Warden" },
    Achievement { key: "spell", name: "Apprentice", desc: "Cast a spell with a staff" },
    Achievement { key: "season", name: "Turning of the Year", desc: "Witness a new season begin" },
    Achievement { key: "year", name: "Full Circle", desc: "Live through a whole 16-day year" },
    Achievement { key: "farming", name: "Green Thumb", desc: "Plant your first crop" },
    Achievement { key: "accessory", name: "Jewelry Box", desc: "Equip an accessory" },
    Achievement { key: "lich", name: "Rest in Peace", desc: "Defeat the Ancient Lich" },
    Achievement { key: "champion", name: "Arena Victor", desc: "Defeat the Arena Champion" },
    Achievement { key: "runesmith", name: "Runesmith", desc: "Equip a rune or reforge an item" },
    Achievement { key: "zookeeper", name: "Zookeeper", desc: "Have 4 tamed pets at once" },
    Achievement { key: "skill", name: "Talented", desc: "Spend a skill point" },
    Achievement { key: "level", name: "Adventurer", desc: "Reach level 5" },
    Achievement { key: "treasure", name: "Treasure Hunter", desc: "Decode a treasure map" },
    Achievement { key: "trial", name: "Champion of Trials", desc: "Complete all 3 trial waves" },
    Achievement { key: "delver", name: "Deep Delver", desc: "Open a Crystal Vault or Deep Forge chest" },
    Achievement { key: "npc_errand", name: "Errand Runner", desc: "Complete a task for a wandering NPC" },
];

pub fn index_of(key: &str) -> Option<usize> {
    LIST.iter().position(|a| a.key == key)
}

pub fn def(key: &str) -> Option<&'static Achievement> {
    LIST.iter().find(|a| a.key == key)
}
