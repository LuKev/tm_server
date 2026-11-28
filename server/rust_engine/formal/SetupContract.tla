--------------------------- MODULE SetupContract ---------------------------
EXTENDS Naturals, Sequences, FiniteSets

Seats == 1..2
Locations == Seats \X (1..4)
Cards == 1..5
Standard == 0
Nomads == 1
Chaos == 2
VARIABLES factions, dwellings, cards
vars == <<factions, dwellings, cards>>

Init == /\ factions \in [Seats -> {Standard, Nomads, Chaos}]
        /\ factions[1] # factions[2] \/ factions[1] = Standard
        /\ dwellings = <<>>
        /\ cards = <<>>

Normal(seq) == SelectSeq(seq, LAMBDA p: factions[p] # Chaos)
Special(f) == SelectSeq(<<2, 1>>, LAMBDA p: factions[p] = f)
DwellingOrder == Normal(<<1, 2>>) \o Normal(<<2, 1>>) \o Special(Nomads) \o Special(Chaos)
CardOrder == <<2, 1>>

Occupied == {dwellings[i] : i \in 1..Len(dwellings)}
Taken == {cards[i] : i \in 1..Len(cards)}
ExpectedDwellings(p) == CASE factions[p] = Nomads -> 3
                          [] factions[p] = Chaos -> 1
                          [] OTHER -> 2

Place(hex) == /\ Len(dwellings) < Len(DwellingOrder)
              /\ hex[1] = DwellingOrder[Len(dwellings) + 1]
              /\ hex \notin Occupied
              /\ dwellings' = Append(dwellings, hex)
              /\ UNCHANGED <<factions, cards>>

Choose(card) == /\ Len(dwellings) = Len(DwellingOrder)
                /\ Len(cards) < Len(CardOrder)
                /\ card \notin Taken
                /\ cards' = Append(cards, card)
                /\ UNCHANGED <<factions, dwellings>>

Complete == Len(dwellings) = Len(DwellingOrder) /\ Len(cards) = Len(CardOrder)
Next == \/ \E hex \in Locations: Place(hex)
        \/ \E card \in Cards: Choose(card)
        \/ Complete /\ UNCHANGED vars
Spec == Init /\ [][Next]_vars

UniqueChoices == Cardinality(Occupied) = Len(dwellings) /\ Cardinality(Taken) = Len(cards)
HomeTerrain == \A i \in 1..Len(dwellings): dwellings[i][1] = DwellingOrder[i]
Handoff == /\ Len(dwellings) < Len(DwellingOrder) => Len(cards) = 0
           /\ Complete =>
                  /\ Cardinality(Cards \ Taken) = 3
                  /\ \A p \in Seats:
                         Cardinality({hex \in Occupied : hex[1] = p}) = ExpectedDwellings(p)
=============================================================================
