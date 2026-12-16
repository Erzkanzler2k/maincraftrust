# Deeper trading: limits, demand, reputation, Alchemist, MCR8 — Technical Spec

## Context
Villager barter becomes stateful: per-offer use limits with restocking, demand-driven price
increases, village reputation affecting prices/refusal, a fifth profession (Alchemist) and richer
pools, persisted in MCR8.

## Professions & pools
- `Profession::Alchemist` (index 4, name ALCHEMIST): offers
  quartz 2 -> redstone dust 4; glass 8 -> glowstone 2; gold ingot 2 -> quartz 6; obsidian 2 -> quartz 4.
- Pools grow to 5 entries each (extra: Farmer quartz 2 -> cooked porkchop 4; Smith redstone dust 12
  -> diamond; Trader glowstone 2 -> gold ingot 2; Shepherd redstone dust 6 -> red wool 4).
- Each village now has 5 villagers (one per house, one per profession).
- `trades_for` deterministically picks 3 distinct offers of 5 (partial Fisher-Yates with seeded Rng)
  and assigns each `max_uses` in 4..=8.

## OfferState & rules
- `OfferState { offer, uses, max_uses, demand }`; `exhausted()`, `uses_left()`,
  `effective_offer(rep)`: give = base + demand - (rep >= 20 ? 1 : 0), clamped to 1..=base+4.
- `record_trade`: uses += 1; every 2nd trade demand += 1 (cap 4).
- Restock: when any offer is exhausted the villager arms `restock_timer = 120 s`; ticking in
  `update_villagers` resets all offers (uses/demand = 0) and clears persisted trade state.
- Reputation per village (`World::reputation`, region cell key): +2 per trade (cap 50), -10 per
  hit on a villager; rep <= -20 refuses trades; rep >= 20 gives -1 give discount.
- `Villager::try_trade(idx, rep, inv) -> Result<Option<ItemStack>, TradeError>`
  (NotEnough / OutOfStock / Refuses / NoOffer) applies effective offer and records the trade.

## Persistence (MCR8)
- MCR8 = MCR7 payload + for main and other world:
  reputation list (rx, rz, value) and trade-state list (rx, rz, villager index, offer index,
  uses, demand). MCR1..MCR7 still load (no saved states).
- Renderer applies saved states to villagers when a village spawns and writes back after trades.

## UI
- Trade panel header shows profession and `REPUTATION {rep}` (plus `DISCOUNT`/`REFUSES TO TRADE`).
- Rows show effective price, `USES left/max`, `DEMAND +n`, `READY / NOT ENOUGH / OUT OF STOCK -
  RESTOCKING {s}s / REFUSES TO TRADE`; click applies rules and updates persisted state.

## Tests
- 5 villagers, 5 distinct professions; pools len 5, valid items, 3 distinct offers, deterministic,
  max_uses 4..8.
- OfferState: demand grows per 2 trades capped 4; discount/penalty clamp; exhaustion.
- try_trade errors; restock after 120 s resets uses/demand and persisted state; reputation caps and
  thresholds (refuse/discount).
- MCR8 save/load roundtrip of reputation + trade states (and MCR7 tests updated to expect MCR8).
