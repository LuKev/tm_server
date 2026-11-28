---------------------------- MODULE Checkpoint ------------------------------
EXTENDS Integers, Sequences
CONSTANT Cycles
VARIABLES weights, replays, lease, work
vars == <<weights, replays, lease, work>>

Init == /\ weights = <<0>>
        /\ replays = <<>>
        /\ lease = FALSE
        /\ work = "idle"

Acquire == /\ ~lease /\ lease' = TRUE /\ work = "idle"
           /\ UNCHANGED <<weights, replays, work>>

Stop == /\ lease /\ lease' = FALSE /\ work' = "idle"
        /\ UNCHANGED <<weights, replays>>

StartActor == /\ lease /\ work = "idle"
              /\ Len(weights) = Len(replays) + 1 /\ Len(weights) <= Cycles
              /\ work' = "incomplete"
              /\ UNCHANGED <<lease, weights, replays>>

FinishActor == /\ lease /\ work = "incomplete" /\ work' = "natural"
               /\ UNCHANGED <<lease, weights, replays>>

PublishReplay == /\ lease /\ work = "natural" /\ work' = "idle"
                 /\ replays' = Append(replays, weights[Len(weights)])
                 /\ UNCHANGED <<lease, weights>>

StartLearner == /\ lease /\ work = "idle" /\ Len(replays) = Len(weights)
                /\ work' = "learner" /\ UNCHANGED <<lease, weights, replays>>

PublishWeights == /\ lease /\ work = "learner" /\ work' = "idle"
                  /\ weights' = Append(weights, Len(replays))
                  /\ UNCHANGED <<lease, replays>>

Next == Acquire \/ Stop \/ StartActor \/ FinishActor \/ PublishReplay \/ StartLearner \/ PublishWeights
Spec == Init /\ [][Next]_vars

Bounds == /\ Len(weights) \in 1..(Cycles + 1)
          /\ Len(replays) \in (Len(weights) - 1)..Len(weights)
OwnActor == \A c \in 1..Len(replays) : replays[c] = weights[c]
OnlyCommittedWeights == \A c \in 2..Len(weights) : weights[c] = c - 1 /\ c - 1 <= Len(replays)
StageMatchesJournal == /\ (~lease => work = "idle")
                       /\ (work \in {"incomplete", "natural"} => Len(weights) = Len(replays) + 1)
                       /\ (work = "learner" => Len(weights) = Len(replays))
=============================================================================
