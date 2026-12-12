--------------------------- MODULE Seating ---------------------------
EXTENDS Naturals, FiniteSets
VARIABLES members, started, open
vars == <<members, started, open>>
Tables == 1..2
Names == 1..3
Init == /\ members = [t \in Tables |-> {}]
        /\ started = {} /\ open = [n \in Names |-> 0]
Join(t,n) ==
    /\ t \notin started /\ open[n] = 0 /\ Cardinality(members[t]) < 2
    /\ members' = [members EXCEPT ![t] = @ \cup {n}]
    /\ open' = [open EXCEPT ![n] = t] /\ UNCHANGED started
Leave(t,n) ==
    /\ t \notin started /\ n \in members[t]
    /\ members' = [members EXCEPT ![t] = @ \ {n}]
    /\ open' = [open EXCEPT ![n] = 0] /\ UNCHANGED started
Start(t) ==
    /\ t \notin started /\ Cardinality(members[t]) = 2
    /\ started' = started \cup {t} /\ UNCHANGED members
    /\ open' = [n \in Names |-> IF n \in members[t] THEN 0 ELSE open[n]]
Next == \/ \E t \in Tables, n \in Names : Join(t,n) \/ Leave(t,n)
        \/ \E t \in Tables : Start(t)
        \/ UNCHANGED vars
Spec == Init /\ [][Next]_vars
IndexExact == \A n \in Names, t \in Tables : (open[n] = t) <=> (t \notin started /\ n \in members[t])
Capacity == \A t \in Tables : IF t \in started THEN Cardinality(members[t]) = 2 ELSE Cardinality(members[t]) <= 2
======================================================================
