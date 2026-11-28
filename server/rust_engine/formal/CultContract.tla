--------------------------- MODULE CultContract ---------------------------
EXTENDS Integers, FiniteSets

Players == 1..2
Tracks == 1..2
VARIABLES position, keys, credit
vars == <<position, keys, credit>>
InitialKeys == [p \in Players |-> IF p = 1 THEN 0 ELSE 1]
InitialCredit == [p \in Players |-> 1 - InitialKeys[p]]
Min(x, y) == IF x < y THEN x ELSE y

Init == /\ position = [p \in Players |-> [t \in Tracks |-> 0]]
        /\ keys = InitialKeys
        /\ credit = InitialCredit

Advance(p, t, steps) ==
    LET before == position[p][t]
        cap == IF before = 10 \/ (position[3 - p][t] < 10 /\ keys[p] + credit[p] > 0)
               THEN 10 ELSE 9
        after == Min(before + steps, cap)
        cost == IF before < 10 /\ after = 10 THEN 1 ELSE 0
    IN /\ position' = [position EXCEPT ![p][t] = after]
       /\ keys' = [keys EXCEPT ![p] = @ - cost]
       /\ UNCHANGED credit

ClaimTown(p) == /\ credit[p] > 0
                /\ credit' = [credit EXCEPT ![p] = @ - 1]
                /\ keys' = [keys EXCEPT ![p] = @ + 1]
                /\ UNCHANGED position

Next == \/ \E p \in Players, t \in Tracks, steps \in 1..3: Advance(p, t, steps)
        \/ \E p \in Players: ClaimTown(p)
Spec == Init /\ [][Next]_vars

PositionsBounded == position \in [Players -> [Tracks -> 0..10]]
ExclusiveTop == \A t \in Tracks: ~(position[1][t] = 10 /\ position[2][t] = 10)
KeyConservation == \A p \in Players:
    /\ keys[p] + credit[p] >= 0
    /\ keys[p] + credit[p] + Cardinality({t \in Tracks: position[p][t] = 10}) = 1
=============================================================================
