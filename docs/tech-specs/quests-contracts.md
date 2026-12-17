# Quest board & contracts — Spec

## quests.rs
- QuestKind { Collect = 0, Hunt = 1 }.
- QuestDef { kind, target, need, reward_item, reward_count } with title/desc/reward_label.
- ActiveQuest { kind, target, need, progress, reward_item, reward_count } with def(),
  progress_for(inv) (Collect = min(inv.count(target), need), Hunt = min(progress, need)),
  ready(inv).
- offers(seed, day, anchor, completed) -> 3 deterministic unique contracts using Rng seeded from
  hash mix; Collect pool (planks/cobble/wheat/iron/coal/copper with need ranges) 55%,
  Hunt pool (zombie/skeleton/spider/creeper/scorpion/raider) 45% with 2x reward multiplier;
  rewards: iron ingot, gold ingot, diamond, amethyst shard, bread. Unit test determinism,
  uniqueness and day variation.

## Block / items
- QUEST_BOARD id 138 (BLOCK_COUNT 139); cube top/bottom planks, side bookshelf, hardness 1.2,
  drop itself; MOD_BLOCK_BASE shifted to 139, MOD_BLOCK_COUNT 9 (mod tiles len 9, max 9).
- Recipe: 3 planks + 2 sticks pattern ["PPP"," S "," S "].
- Sound family Wood; Village build_village stamps a Quest Board beside the well (wx+3, wz+1).

## World persistence
- World fields active_quest: Option<QuestKind.. ActiveQuest>, quests_completed: u32.
- Save trailing section tag 0xED after enchantments: u32 completed, u8 has_active,
  then kind u8, target u16, need u32, progress u32, reward_item u16, reward_count u8.
  Enchantment loader now peeks data[r.pos] == 0xEC instead of consuming arbitrary tags so
  both sections can coexist. Old saves default to None/0.

## Renderer
- InvUi::Quests; UiSlot QuestOffer(u8)/QuestClaim/QuestAbandon; field open_quest_pos set on
  right-click of QUEST_BOARD (opens UI, OpenStation sound).
- build_quests_ui: title + completed counter; active contract card with live progress, reward,
  CLAIM/ABANDON buttons; otherwise 3 clickable offer rows; E/Esc closes.
- accept_quest_offer(idx) sets active quest from offers(); claim_quest checks ready(), consumes
  Collect items, gives reward stack (give_or_drop), increments quests_completed, clears active,
  achievement "quest", toast; abandon_quest clears active.
- Kill hook in MobTick::killed loop increments Hunt progress for matching MobKind index, toasts.
- Achievement LIST 25 -> 26 ("quest"/"Contractor").
