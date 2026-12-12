----------------------------- MODULE Viewer -----------------------------
EXTENDS Naturals
CONSTANT Broken
\* 0 is the live socket, 1 and 2 are distinct component mounts, 3 is blank.
VARIABLES owner, mounted, flight, board
vars == <<owner, mounted, flight, board>>
Init == /\ owner = 0 /\ mounted = {} /\ flight = {} /\ board = 3
Mount(i) ==
    /\ i \notin mounted
    /\ mounted' = mounted \cup {i} /\ owner' = i /\ board' = 3
    /\ UNCHANGED flight
Release(i) ==
    /\ i \in mounted
    /\ owner' = IF owner = i THEN 0 ELSE owner
    /\ board' = IF owner = i THEN 3 ELSE board
    /\ UNCHANGED <<mounted,flight>>
Request(i) ==
    /\ owner = i /\ i \notin flight
    /\ flight' = flight \cup {i} /\ UNCHANGED <<owner,mounted,board>>
Deliver(i) ==
    /\ i = 0 \/ i \in flight
    /\ flight' = flight \ {i}
    /\ board' = IF Broken \/ owner = i THEN i ELSE board
    /\ UNCHANGED <<owner,mounted>>
Next == \/ \E i \in 1..2 : Mount(i) \/ Release(i) \/ Request(i)
        \/ \E i \in 0..2 : Deliver(i)
        \/ board' = 3 /\ UNCHANGED <<owner,mounted,flight>>
Spec == Init /\ [][Next]_vars
SnapshotOwner == board = 3 \/ board = owner
MountedRequests == flight \subseteq mounted
=========================================================================
