# Rules and position contracts

Scope is [server/core](../../server/core/). Paths below are relative to that directory.
These are implementation contracts, including caller obligations and profile limits.
The last section separates executable checks, finite models and open questions.

## Ownership and progress

```text
auction::Stage    Nominate → Raise or Sealed → Awarded
setup::Stage      Place → ChooseCard → Complete
rounds::Phase     Action → [CultSpades →] Action → … → Finished
game::Decision    Main → [Leech →] [Faction →] [Reward →] FreeActions → Main
                  Main → pass → next Main | CultSpades | Finished
                  CultSpades → spend or discard → CultSpades | Main
```

The decision diagram shows representative paths. Interrupts can recur or start
during setup handoff and income. Each action recomputes the decision from the
ledger. A passed seat can still answer a leech offer. The actor owning a decision
may differ from both the turn owner and the session confirmation owner.

| Source | Preconditions, transition and preserved facts |
|---|---|
| `lib.rs` | Two-seat search indexes First and Second as 0 and 1. Other is an involution. Multiplayer seats are dense, ordered indices in 0..N. Public indexed getters require an existing seat. Outcome is observer-relative with signed values −1, 0, 1. |
| `auction.rs` | Two to five seats nominate in lobby order, one unique faction color each. Regular bidding starts at seat zero. A nonholder may bid 0..40 on an empty lot or strictly improve its previous bid. The next nonholder is found cyclically. A holder cannot acquire a second lot. Each bid fills a lot or increases its bounded price. Sealed rows each contain N bids of at most 40, submitted once per seat in any order. Full assignment maximizes total, then the seat-order bid vector, then favors earlier lot indices. Finish requires all lots held. Nomination order becomes play order, starting VP is 40 minus bid. |
| `setup.rs` | The search profile accepts 14 base factions and five unique cards below 9. Multiplayer requires distinct faction colors and N+3 unique cards below 10. Archivists need N+4, adding the first missing ID if given N+3. Regular players place in forward then reverse order. Nomads place once more, then Chaos Magicians and Atlanteans each place once. An unoccupied legal home site is required. Variable terrain locks after the first placement, Riverwalkers need a neighboring river and ice or volcano placement updates terrain. Atlanteans start with a stronghold. Reverse seat order chooses cards without replacement. Cursor equals buildings placed plus held cards. Completed setup grants first income and one coin per leftover card. |
| `rounds.rs` | Six distinct scoring tiles, no Spades in rounds 5–6. Multiplayer includes TemplePriest. Order is a permutation. The active passed prefix has no repeats and excludes the action owner. Finishing a turn advances cyclically past passed seats, possibly to the same seat. Passing scores outgoing cards, favors and bridge bonuses, then exchanges for an available card or retains the current card. Round six also permits no exchange. Assigned, extra and available cards partition the draw. Unclaimed piles gain one coin on a nonfinal round transition. |
| `rounds.rs` interlude | All passed → finish in round six, otherwise advance the round and pay the previous tile's rewards. A nonempty spade debt suspends income. The first debtor in pass order consumes 1..remaining until every debt is zero. Income runs once, pass count resets and the first passer opens. The order policy either installs the pass sequence or rotates the old order. TemplePriest scores sent priests and resets that counter when its reward runs. |
| `game.rs`, `game/decision.rs` | Highest priority is the active leech recipient. Next is the Atlantean starting town, then seat-ordered faction decisions, then blocking rewards, cult spades, and the normal main or free window. Terminal play has no owner. Only Main permits construction, priests and normal paid advancement. Conversions and burns are possible before and after the main action. Extra actions decrement toward zero. FinishTurn requires a completed main action and no interrupt. Passing replaces a main action. Changing rounds clears shared power and per-seat special rights. Replay conversions have their own entry point and assume the caller has validated the seat and replay context. |

## Geometry, payment and construction

| Source | Contract |
|---|---|
| `maps.rs`, `board.rs` | Six built-in layouts. Custom rows alternate widths differing by one, are nonempty, and contain IDs 0..9. Height and initial width are at most 32768. Axial row offset depends on first-row parity. Land labels count nonriver cells from one in column order, rows A through Z then AA and onward. Terrain 7 is river. Hex distance uses three axial differences, edge neighbors discard out-of-range coordinates. Direct links are adjacent cells or undirected bridges. Indirect links traverse at most the shipping limit of river cells between nondirect land endpoints. Bridge endpoints are distinct land sites at distance two with two shared river neighbors and no existing edge. Traversals record visited cells. |
| `power.rs`, `resources.rs` | Charging moves bowl one to two before two to three, bounded by twice bowl one plus bowl two. Spending transfers three to one. Both preserve token count. Burning consumes two from bowl two for one active token. Payment and conversion check balances and arithmetic before committing. Positive conversion units cost 1, 3 or 5 active power per coin, worker or priest. Priests convert to workers and workers to coins one for one. Alchemists alone trade points for coins or even coin amounts for half as many points. Caller supplies remaining priest capacity. |
| `economy.rs` | Piece counts are bounded by 8 dwellings, 4 trading houses, 3 temples, 1 sanctuary and 1 stronghold per seat. Upgrade graph is dwelling → trading house → temple → sanctuary or trading house → stronghold. Cost depends on faction and neighboring opponents. Income uses occupied tracks, held cards and favors, with priests capped by seven less on-board priests. Shipping and digging advance only when the faction has another level. Cost, level and VP move together. Free shipping can be a no-op at its limit. |
| `game/construction.rs` | Start from an owned structure via direct links, permitted temporary shipping, or a paid Dwarf tunnel or Fakir flight. Only empty legal cells transform. Wheel paths stop at home or destination on 0..6. Giants use two steps to home, Riverwalkers require unlocked unchanged terrain, ice and volcano have separate permanence and payment rules. A dwelling requires a buildable destination and supply. Upgrades require the seat's own source and an allowed edge. The plan computes cost before committing payment, terrain, structure, scoring and reactions. |
| `game/power_moves.rs` | Six shared claims use mask bits. Yetis receive a discount and their stronghold allows reuse. Automatic burning must fund the shortfall. Chash Dallah coin payment requires the stronghold and sufficient coins. Bridges are ordered, touch an owned building and use at most three pieces per seat. A split two-spade move needs two distinct single-step targets, first at home, at most one skip and any dwelling on the first target. Paid extensions have their own route check. Both targets are planned before commit. |
| `game/specials.rs` | A used kind stays spent until a round change. Check the matching stronghold, favor or card and legal targets before applying. Cult advances, Witches ride, Swarmlings upgrade, Giants transform, Sandstorm and bonus spade consume a main action. Chaos double turn installs two main actions and cannot nest. |
| `cult.rs`, `game.rs` priest slots | Four tracks range from 0 to 10 with at most one seat at the top of each. A new top consumes a key. Pending towns supply advance credit, so a negative key balance can be legitimate. Crossing 3, 5, 7, 10 charges 1, 2, 2, 3 respectively. Swaps revalidate exclusivity. A one-step priest returns to supply, two-step slots share capacity three, three-step slots share capacity one per track. Slots can be consumed even when movement is capped. |

## Interrupts and faction state

- `leech.rs`, `game/construction.rs`, `game/rewards.rs` aggregate neighboring power
  by opponent and queue offers in cyclic order after the builder. A queue needs an
  active offer. Only its recipient can decline or accept the maximum allowed by
  capacity and VP plus one. Acceptance costs charged power minus one, floored at
  zero. A rejected response leaves both wallets and the offer intact. The event
  remembers acceptance until the final reply. Cultists get a single cult choice
  after acceptance or a decline bonus after all decline. Shapeshifters can spend
  a point for a token on first acceptance.
- `game/rewards.rs` prioritizes leech and then exact cult-top masks. Other
  obligations may coexist with towns. Ordination converts zero through three
  available workers. Ordinary favor choices exclude already held tiles and
  reserve IDs 0..3 globally. Halflings start with three spades. New targets
  require previous targets at home, and only the initial route may buy extra
  steps. One eligible dwelling or a skip closes the sequence.
- Town components contain owned connected structures. A new ordinary component
  cannot overlap an established town. It needs four structures, or three with
  sanctuary or qualifying Dynion stronghold, and seven power or six with the
  appropriate favor. Architects count internal bridges. Pending groups reserve
  distinct buildings. Land anchors use row then column. Optional Mermaids
  river anchors are derived from the board and do not block passing. Selecting
  a tile records its anchor and consumes supply. Points and DoubleCult have
  one copy, other tiles two. Promo availability is configurable. DoubleCult
  grants two keys and two steps. If eligible tops exceed available keys, choose
  exactly the permitted subset before advancement.
- `game/variants.rs` uses generated action membership before interpreting string
  kinds and payloads. Initial Atlantean town precedes other faction prompts.
  Within a seat pending deposits, second bonus, Wisps, cult and priest choices
  precede discretionary abilities. Ordinary power and supply accounting has
  faction-specific exceptions.

| Faction transitions in `game/variants.rs` and callers | Contract |
|---|---|
| Treasurers, Archivists | Deposit only within the offered resource vector. Income releases double the saved amounts, clears storage and opens a new deposit choice. Archivists with a stronghold reserve their first card before choosing a different available second card. That choice completes the pending pass. |
| Djinni, Riverwalkers, Goblins | Djinni apply two starting steps to one track and spend tokens on validated swaps. Each Riverwalker priest gain becomes a pending choice to take a priest or pay to unlock a previously locked terrain. Goblins spend treasure tokens on a building-count reward, potentially queuing cult steps. |
| Atlanteans, Architects, Children of the Wyrm | Atlantean town power retains its high-water mark. Crossing 7, 10 and 16 unlocks shipping, cult and points once each. Architects move owned bridges subject to endpoint checks. Wyrm tokens link structures through connected token chains, and their burn trades three tokens for two active ones. |
| Acolytes, Dragonlords, Firewalkers, Prospectors | Volcano costs depend on opposing home terrain. Payment uses cult steps, removed power tokens or VP above the Firewalker blocker. Leaving a cult top can restore a key. Converted spades respectively advance cult, add bowl-one tokens, lower the blocker, or add priests within capacity. |
| Wisps, Selkies, Snow Shamans, Shapeshifters | Wisps store a source for a dwelling or spade follow-up. Selkie spades and river builds use separate target rules. Snow shipping preference is consumed at pass. Shapeshifters change home terrain by paying active power or removing tokens. |
| Conspirators, Dynion Geifr, Chash Dallah, Enlightened, Time Travelers | Conspirators track duplicate favors separately during swaps. Dynion begins with a favor and adds benefits to priest conversion. Chash advances a paid income track. Enlightened coin conversions generate power tokens. Time Travelers score neighboring schedule tiles with wraparound. Their stronghold transfers up to four tokens from bowl one to three. |

## Search representation and scoring

| Source | Contract |
|---|---|
| `position.rs`, `game/identity.rs` | NativePosition owns one setup or boxed game and a fixed schedule. Final setup choice immediately enters play. Successful actions refresh the versioned FNV-1a-128 lookup key. Ordered fields and coordinate traversal must distinguish differences affecting legal actions or outcomes. Hash equality alone cannot establish equality. Action records have 16 bytes, little-endian fields and canonical zero padding. Decoding round-trips the bytes. Variant and coin-paid power moves are outside this encoding. Terminal owner falls back to First, so callers check outcome before expansion. |
| `features.rs`, `game/encode.rs` | Base search only. Feature version 1 uses 43 planes of 9×17 cells, 288 globals and 100 values per action, with up to two gathered cell indices. Observer comes first. Setup phases use indices 0 and 1, play phases 2 through 4. Preserve action order and fixed seat offsets. Extending factions, board, tile IDs or card lists requires checking both canonical identity and feature compatibility. |
| `random.rs` | Seeded wrapping arithmetic advances once per word. Unit samples are strictly inside (0,1). Index sampling requires a positive upper bound and rejects the biased prefix. Log-gamma sampling requires finite positive shape. Reproducibility depends on unchanged draw order. |
| `scoring.rs`, `game/expansion_scoring.rs` | Only finished rounds expose scores. Each structure participates once per connectivity traversal. Largest area pays 18/12/6. Each positive cult track pays 8/4/2. Ties split the available ranked prizes with integer division. Remaining resources use coins, workers, priests, convertible bowl two and active power, divided by three or two for Alchemists. An enabled distance, stronghold–sanctuary, edge or cluster tile ranks each seat's maximum component metric, paying 18/12/6 only for positive metrics. Total VP adds current points, area, cult, resource and expansion awards. |

## Evidence and limits

Run from `server/`.

```sh
bazel test //core:all //sessions:all //:multiplayer_scenarios_test --test_output=errors
bazel test //rust_engine:rules_parity_test //rust_engine:formal_test --test_output=errors
```

- `game/decision.rs` and `rounds.rs` check stable ledger relations on game
  creation and after successful `Game::apply` in test or debug builds. The
  duplicate-card mutation must panic. A Djinni regression checks that the
  direct economic entry point cannot bypass its pending cult choice.
- `multiplayer_tests.rs` checks 512 recorded auctions, both order policies,
  five-seat cult contention, and 96 seeded games across six maps including
  wrong-owner rejection. `game/variant_tests.rs` exercises all playable factions
  through six rounds with passes and targeted expansion setups. `power.rs`
  enumerates every three-bowl partition with up to 12 tokens and amounts 0..25.
- Models in [formal](../../server/rust_engine/formal/) abstract the implementation.
  SetupContract covers two seats, four locations per seat and five cards.
  RoundContract covers two seats, six rounds, five cards and 0..2 spades per seat.
  CultContract covers two players and two tracks. CultSlots covers one shared
  track and four initial priests per seat. PowerContract uses 12 tokens.
  Construction abstracts a two-target commit, one leech, up to two favors and
  one town. With the deliberate broken guard, EveryState 0.4.11
  returned the shortest trace `Init → Apply(TRUE,TRUE,TRUE,TRUE,1,FALSE) → Favor`.
  The promised favor has been consumed while leech remains pending and the
  answer count is zero. The normal guard blocks this transition.
- Remaining assumptions include enough legal starting sites on custom maps,
  bounded arithmetic in faction-specific bonuses, caller discipline on direct
  helper entry points, and alternate actions eventually yielding to progress.
  Finite fixtures cannot establish completeness of generated legal choices,
  equivalence of every faction combination, or a refinement proof from Rust
  to TLA+. A new pending choice needs a decision priority, a legal resolution,
  and tests covering suspension and resumption.
