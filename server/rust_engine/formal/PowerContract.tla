---------------------------- MODULE PowerContract ----------------------------
EXTENDS Integers
CONSTANT TokenCount
ASSUME TokenCount \in Nat
VARIABLES one, two, three, sacrificed
vars == <<one, two, three, sacrificed>>

Init == /\ one \in 0..TokenCount
        /\ two \in 0..(TokenCount - one)
        /\ three = TokenCount - one - two
        /\ sacrificed = 0

\* Charging always drains bowl one before bowl two.
Gain == /\ one + two > 0
        /\ IF one > 0
           THEN /\ one' = one - 1 /\ two' = two + 1 /\ UNCHANGED three
           ELSE /\ two' = two - 1 /\ three' = three + 1 /\ UNCHANGED one
        /\ UNCHANGED sacrificed

Spend(amount) == /\ amount \in 1..three
                 /\ three' = three - amount /\ one' = one + amount
                 /\ UNCHANGED <<two, sacrificed>>

Burn(amount) == /\ amount \in 1..(two \div 2)
                /\ two' = two - 2 * amount /\ three' = three + amount
                /\ sacrificed' = sacrificed + amount /\ UNCHANGED one

Next == Gain \/ (\E amount \in 1..TokenCount : Spend(amount) \/ Burn(amount))
        \/ UNCHANGED vars
Spec == Init /\ [][Next]_vars
Nonnegative == \A count \in {one, two, three, sacrificed} : count \in Nat
Conservation == one + two + three + sacrificed = TokenCount
=============================================================================
