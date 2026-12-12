--------------------------- MODULE Delivery ---------------------------
EXTENDS Naturals, Sequences, FiniteSets
CONSTANT Broken
VARIABLES seen, history, revision
vars == <<seen, history, revision>>
Ids == 1..3
Init == /\ seen = {} /\ history = <<>> /\ revision = 0
\* Zero is an anonymous command; 4 means no expectedRevision supplied.
Receive(id, expected, valid) ==
    IF valid /\ (expected = 4 \/ expected = revision)
             /\ (id = 0 \/ id \notin seen \/ Broken)
             /\ revision < 3
    THEN /\ history' = Append(history, id)
         /\ seen' = IF id = 0 THEN seen ELSE seen \cup {id}
         /\ revision' = revision + 1
    ELSE UNCHANGED vars
Next == \E id \in 0..3, expected \in 0..4, valid \in BOOLEAN : Receive(id, expected, valid)
Spec == Init /\ [][Next]_vars
AtMostOnce == \A id \in Ids : Cardinality({i \in DOMAIN history : history[i] = id}) <= 1
ReceiptIndex == seen = {history[i] : i \in DOMAIN history} \ {0}
RevisionCountsCommits == revision = Len(history)
=======================================================================
