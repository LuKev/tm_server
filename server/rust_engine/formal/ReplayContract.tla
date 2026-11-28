--------------------------- MODULE ReplayContract ---------------------------
EXTENDS Integers, Sequences
CONSTANT MaxPlies
ASSUME MaxPlies \in Nat \ {0}
Players == {1, 2}
WDL == -1..1
VARIABLES status, owners, result, published
vars == <<status, owners, result, published>>

Init == /\ status = "playing"
        /\ owners = <<>>
        /\ result = 2
        /\ published = <<>>

Advance(owner) == /\ status = "playing" /\ Len(owners) < MaxPlies
                  /\ owners' = Append(owners, owner)
                  /\ UNCHANGED <<status, result, published>>

Finish(wdl) == /\ status = "playing" /\ Len(owners) > 0
               /\ status' = "finished" /\ result' = wdl
               /\ UNCHANGED <<owners, published>>

Abort == /\ status = "playing"
         /\ status' = "aborted"
         /\ UNCHANGED <<owners, result, published>>

Publish == /\ status = "finished"
           /\ published' = [i \in 1..Len(owners) |-> IF owners[i] = 1 THEN result ELSE -result]
           /\ status' = "published"
           /\ UNCHANGED <<owners, result>>

Next == \/ (\E owner \in Players : Advance(owner))
        \/ (\E wdl \in WDL : Finish(wdl))
        \/ Abort
        \/ Publish
        \/ (status \in {"aborted", "published"} /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars

CompleteOnly == IF status = "published"
    THEN result \in WDL /\ Len(published) = Len(owners)
    ELSE published = <<>>

Winner == CASE result = 1 -> 1 [] result = -1 -> 2 [] OTHER -> 0
OwnerLabels == status = "published" => \A i \in 1..Len(owners) :
    published[i] = (IF Winner = 0 THEN 0 ELSE IF Winner = owners[i] THEN 1 ELSE -1)
=============================================================================
