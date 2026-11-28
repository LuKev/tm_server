----------------------------- MODULE CultSlots ------------------------------
EXTENDS Integers
Seats == 1..2
VARIABLES slot2, slot3, priests, bumps
vars == <<slot2, slot3, priests, bumps>>

Init == /\ slot2 = [p \in Seats |-> 0] /\ slot3 = slot2
        /\ priests = [p \in Seats |-> 4]
        /\ bumps = [p \in Seats |-> 0]

Place(p, spaces, advanced) ==
    /\ priests[p] > 0
    /\ spaces = 2 => slot2[1] + slot2[2] < 3
    /\ spaces = 3 => slot3[1] + slot3[2] < 1
    /\ slot2' = IF spaces = 2 THEN [slot2 EXCEPT ![p] = @ + 1] ELSE slot2
    /\ slot3' = IF spaces = 3 THEN [slot3 EXCEPT ![p] = @ + 1] ELSE slot3
    /\ priests' = [priests EXCEPT ![p] = @ - 1]
    /\ bumps' = [bumps EXCEPT ![p] = @ + advanced]

Next == \E p \in Seats, spaces \in 1..3 : \E advanced \in 0..spaces : Place(p, spaces, advanced)
Spec == Init /\ [][Next]_vars

SharedCapacity == /\ slot2[1] + slot2[2] <= 3 /\ slot3[1] + slot3[2] <= 1
Conservation == \A p \in Seats : priests[p] >= 0 /\ priests[p] + slot2[p] + slot3[p] <= 4
=============================================================================
