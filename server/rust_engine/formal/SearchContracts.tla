--------------------------- MODULE SearchContracts ---------------------------
EXTENDS Integers, Sequences, FiniteSets

CONSTANTS MaxDepth, MaxTrials, ChildCount
ASSUME /\ MaxDepth \in Nat \ {0}
       /\ MaxTrials \in Nat \ {0}
       /\ ChildCount \in Nat \ {0}

Players == {1, 2}
WDL == {-1, 0, 1}
Edges == 1..MaxDepth
Children == 1..ChildCount
VARIABLES traces, visits, sums
vars == <<traces, visits, sums>>

Samples == [owners : UNION {[1..n -> Players] : n \in Edges},
            leaf : Players, value : WDL]

Oriented(value, from, to) == IF from = to THEN value ELSE -value

Init == /\ traces = <<>>
        /\ visits = [e \in Edges |-> 0]
        /\ sums = [e \in Edges |-> 0]

BackUp(sample) ==
    /\ Len(traces) < MaxTrials
    /\ traces' = Append(traces, sample)
    /\ visits' = [e \in Edges |-> visits[e] + (IF e \in DOMAIN sample.owners THEN 1 ELSE 0)]
    /\ sums' = [e \in Edges |-> sums[e] +
        (IF e \in DOMAIN sample.owners
         THEN Oriented(sample.value, sample.leaf, sample.owners[e]) ELSE 0)]

Next == (\E sample \in Samples : BackUp(sample))
        \/ (Len(traces) = MaxTrials /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars

Accounting == \A e \in Edges :
    visits[e] = Cardinality({i \in 1..Len(traces) : e \in DOMAIN traces[i].owners})

\* Decode the leaf's winner independently of the backup sign calculation.
Winner(sample) == CASE sample.value = 1 -> sample.leaf
                    [] sample.value = -1 -> CHOOSE p \in Players : p # sample.leaf
                    [] OTHER -> 0

Perspective == \A e \in Edges :
    LET wins == {i \in 1..Len(traces) :
                  IF e \in DOMAIN traces[i].owners
                  THEN Winner(traces[i]) = traces[i].owners[e] ELSE FALSE}
        losses == {i \in 1..Len(traces) :
                    IF e \in DOMAIN traces[i].owners
                    THEN Winner(traces[i]) \in Players \ {traces[i].owners[e]}
                    ELSE FALSE}
    IN sums[e] = Cardinality(wins) - Cardinality(losses)

Extremum(values, maximizing) ==
    IF maximizing THEN CHOOSE v \in values : \A w \in values : w <= v
                  ELSE CHOOSE v \in values : \A w \in values : w >= v

\* The known subset may be empty or incomplete after a cutoff. A decisive
\* extremum is a proof regardless of every hidden child's actual result.
PruningIsSound ==
    \A truth \in [Children -> WDL], seen \in SUBSET Children, maximizing \in BOOLEAN :
        LET decisive == IF maximizing THEN 1 ELSE -1
            observed == {truth[c] : c \in seen}
            reported == IF decisive \in observed THEN decisive
                        ELSE IF seen = Children THEN Extremum(observed, maximizing)
                        ELSE 2
        IN reported \in WDL => reported = Extremum({truth[c] : c \in Children}, maximizing)
=============================================================================
