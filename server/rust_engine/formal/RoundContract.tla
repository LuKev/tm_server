--------------------------- MODULE RoundContract ---------------------------
EXTENDS Naturals, FiniteSets

Seats == 1..2
Cards == 1..5
Other(p) == 3 - p
VARIABLES round, held, phase, owner, first, debt, income
vars == <<round, held, phase, owner, first, debt, income>>
Available == Cards \ {held[p] : p \in Seats}

Init == /\ round = 1
        /\ held = [p \in Seats |-> p]
        /\ phase = "action"
        /\ owner = 1 /\ first = 0
        /\ debt = [p \in Seats |-> 0]
        /\ income = 1

EndTurn == /\ phase = "action"
           /\ owner' = IF first = 0 THEN Other(owner) ELSE owner
           /\ UNCHANGED <<round, held, phase, first, debt, income>>

PassOptions == IF round = 6 THEN {0} ELSE Available

Pass(card) ==
    /\ phase = "action"
    /\ card \in PassOptions
    /\ held' = IF card = 0 THEN held ELSE [held EXCEPT ![owner] = card]
    /\ IF first = 0
       THEN /\ first' = owner /\ owner' = Other(owner)
            /\ UNCHANGED <<round, phase, debt, income>>
       ELSE IF round = 6
            THEN /\ phase' = "end"
                 /\ UNCHANGED <<round, owner, first, debt, income>>
            ELSE /\ round' = round + 1 /\ owner' = first /\ first' = 0
                 /\ debt' \in [Seats -> 0..2]
                 /\ phase' = IF \A p \in Seats : debt'[p] = 0 THEN "action" ELSE "spades"
                 /\ income' = IF phase' = "action" THEN round' ELSE income

Discard(n) ==
    /\ phase = "spades"
    /\ LET actor == IF debt[owner] > 0 THEN owner ELSE Other(owner)
       IN /\ n \in 1..debt[actor]
          /\ debt' = [debt EXCEPT ![actor] = @ - n]
    /\ phase' = IF \A p \in Seats : debt'[p] = 0 THEN "action" ELSE "spades"
    /\ income' = IF phase' = "action" THEN round ELSE income
    /\ UNCHANGED <<round, held, owner, first>>

Next == EndTurn \/ (\E c \in 0..5: Pass(c)) \/ (\E n \in 1..2: Discard(n))
        \/ (phase = "end" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars

CardPartition == /\ held \in [Seats -> Cards] /\ Cardinality(Available) = 3
LegalExchange == phase = "action" =>
                 IF round = 6 THEN PassOptions = {0}
                 ELSE /\ Cardinality(PassOptions) = 3
                      /\ PassOptions \subseteq Cards
                      /\ \A p \in Seats : held[p] \notin PassOptions
PassOrder == /\ owner \in Seats /\ first \in 0..2
             /\ first # 0 => owner = Other(first)
             /\ phase = "spades" => first = 0
IncomeOrder == /\ round \in 1..6
               /\ IF phase = "spades"
                   THEN /\ \E p \in Seats: debt[p] > 0
                        /\ income + 1 = round
                   ELSE /\ \A p \in Seats: debt[p] = 0
                        /\ income = round
               /\ phase = "end" => round = 6
=============================================================================
