------------------------- MODULE Navigation -------------------------
EXTENDS Naturals, Sequences
VARIABLES cursor, rendered, source
vars == <<cursor, rendered, source>>
\* 0 represents unresolved information. All other events have stable IDs.
Logs == {<<1,0,3>>, <<1,2,3>>, <<1,4,3>>}
Init == /\ cursor = 0 /\ rendered = <<>> /\ source \in Logs
Readable(log,n) == n <= Len(log) /\ \A i \in 1..n : log[i] # 0
Seek(n) ==
    /\ Readable(source,n)
    /\ rendered' = IF n < cursor THEN SubSeq(source,1,n)
                   ELSE rendered \o SubSeq(source,cursor+1,n)
    /\ cursor' = n /\ UNCHANGED source
Provide(log) ==
    /\ Readable(log,cursor) /\ source' = log
    /\ rendered' = SubSeq(log,1,cursor) /\ UNCHANGED cursor
Next == \/ \E n \in 0..4 : Seek(n)
        \/ \E log \in Logs : Provide(log)
        \/ UNCHANGED vars
Spec == Init /\ [][Next]_vars
Reproducible == rendered = SubSeq(source,1,cursor)
ResolvedPrefix == Readable(source,cursor) /\ Len(rendered) = cursor
=====================================================================
