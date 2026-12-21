# Assigned-faction 1v1 rules

Two players, original base map, distinct home terrains from the 14 base
factions. No auction, draft, expansion factions, maps, or final scoring.
Assigned factions and seat order are public inputs; both start at 20 VP
with printed faction resources. Base uses the five original town types.
Competitive also uses both shipping tiles, the 11 VP tile and the
double-cult tile, whether or not the shipping bonus card is drawn.

Place free dwellings forward then reverse; Nomads place their third after
that, Chaos Magicians their only dwelling last. No construction rewards or
leech in setup. Choose bonus cards in reverse initial order, then take
income. Draw five of nine bonus cards (ten in competitive, including
shipping VP) and six of eight base scoring
tiles. Draw scoring tiles backwards, withholding Spades in rounds 6 and 5;
exclude the promotional Temple/Priest tile.

Play six rounds. Score the outgoing bonus card on every pass. In rounds
1–5, take one of the three previously available cards and its coins. The
returned card is available to later players, not to the passer. In round 6
pass without a card, coins or new income. The first passer opens the next round; stored pass
order is equivalent to clockwise for two players only. No cult income after
round six. Final VP decides WDL; equal VP draws. Do not score cutoffs,
resignations, or infrastructure failures as natural outcomes.

## Timing and edge cases

- Resolve each leech offer once, taking the affordable amount up to charging
  capacity, or decline. Resolve leech before the builder's rewards even if
  the responder has passed. Mandatory reactions block handoff. The owner
  may order simultaneous favor, town, and Darklings ordination choices.
- A town supplies its key immediately. The owner orders simultaneous town
  rewards and must use available keys to reach eligible cult tops when an
  all-track reward advances them; choose tracks if keys are insufficient.
- Mermaid river towns use the current board; expose every legal anchor.
  Connecting to an existing town can invalidate another claim. Claim before
  or after the owner's main action, never after passing or out of turn.
  A before-action claim and its rewards do not consume the main action.
- `FinishTurn` ends the free-action window, not the round. Chaos double turns
  are consecutive turns with intervening reactions, rewards and conversions.
- Two-spade power actions are atomic: check both targets before building;
  permit one dwelling at the first target or discard unused spades.
  Subsequent hexes cannot top up allocated spades with workers (including
  Halflings). Halflings may discard remaining spades and build on a valid
  transformed home hex.
- Cult reward spades may leave intermediate terrain and use permanent
  shipping only. Final Fakir/Dwarf networks chain legal flights/tunnels
  without payment.
- Alchemists cannot use spade power earned by an action to fund its dwelling.
  A priest town is legal at the piece limit; forgo only the priest.
- Permanent priest placements and, by user adjudication, cult special
  actions can give zero advancement. The latter supersedes an earlier
  reading of FAQ 2.12 for this profile.

**Tentative:** cult spades may reverse on the same hex, including Halflings
VP; simultaneous Halflings town rewards and stronghold spades can resolve
in either order. Do not label these independently confirmed.

The web API requires atomic `spadeActionVersion: 2`; tolerant notation
import and old Go/Python checkpoints are not native training inputs. Store
the generated setup and format/runtime version; a seed alone does not
identify the same cross-version game.

Sources: [publisher base rulebook](https://www.feuerland-spiele.de/fileadmin/game/Terra_Mystica/Terra_Mystica_rules_EN_Web.pdf),
[separate later VP recommendations](https://capstone-games.com/wp-content/uploads/2020/09/TM_new-starting-VP_US_Letter.pdf),
and user clarifications from September 20, 2026. See the
[rules evidence](terra-mystica-rules-conformance.md) and
[verification commands](terra-mystica-rust-migration.md).
