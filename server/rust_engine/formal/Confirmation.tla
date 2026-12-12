------------------------ MODULE Confirmation ------------------------
EXTENDS Naturals, Sequences
VARIABLES history, committed, checkpoint, phase, owner
vars == <<history, committed, checkpoint, phase, owner>>
Init == /\ history = <<>> /\ committed = <<>> /\ checkpoint = 0
        /\ phase = "free" /\ owner = 0
Begin(p, kind) ==
    /\ phase = "free" /\ Len(history) < 5
    /\ phase' = kind /\ owner' = p /\ history' = Append(history, p)
    /\ checkpoint' = Len(history) /\ UNCHANGED committed
Respond(accept) ==
    /\ phase \in {"reaction", "income"} /\ Len(history) < 6
    /\ history' = Append(history, 3-owner)
    /\ phase' = "ready" /\ UNCHANGED owner
    /\ IF accept /\ phase = "reaction"
       THEN /\ checkpoint' = Len(history') /\ committed' = history'
       ELSE UNCHANGED <<committed, checkpoint>>
Close(p, undo) ==
    /\ phase = "ready" /\ p = owner
    /\ history' = IF undo THEN SubSeq(history, 1, checkpoint) ELSE history
    /\ committed' = history' /\ checkpoint' = Len(history')
    /\ phase' = "free" /\ owner' = 0
Next == \/ \E p \in 1..2, kind \in {"reaction", "income", "ready"} : Begin(p, kind)
        \/ \E a \in BOOLEAN : Respond(a)
        \/ \E p \in 1..2, u \in BOOLEAN : Close(p,u)
        \/ UNCHANGED vars
Spec == Init /\ [][Next]_vars
VisiblePrefix == /\ Len(committed) = checkpoint /\ checkpoint <= Len(history)
                 /\ committed = SubSeq(history, 1, checkpoint)
NoOrphan == IF phase = "free" THEN owner = 0 /\ history = committed ELSE owner \in 1..2
NeverRetract == [][committed = SubSeq(committed', 1, Len(committed))]_vars
======================================================================
