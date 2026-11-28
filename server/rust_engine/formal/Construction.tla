---------------------------- MODULE Construction ----------------------------
EXTENDS Naturals
CONSTANT Broken
VARIABLES board, commit, spent, leech, favor, town, answer, window, promised
vars == <<board, commit, spent, leech, favor, town, answer, window, promised>>

Init == /\ board = <<FALSE,FALSE>> /\ commit = FALSE /\ spent = 0
        /\ leech = FALSE /\ favor = 0 /\ town = FALSE /\ answer = 0
        /\ window = "main" /\ promised = <<0,FALSE>>

Apply(first,second,power,respond,favors,towns) ==
   /\ window = "main" /\ ~commit
   /\ first /\ second /\ power
   /\ board' = <<TRUE,TRUE>> /\ commit' = TRUE /\ spent' = 1
   /\ leech' = respond /\ favor' = favors /\ town' = towns
   /\ promised' = <<favors,towns>>
   /\ window' = "obligations" /\ answer' = 0

Leech == /\ window = "obligations" /\ leech
         /\ leech' = FALSE /\ answer' = answer + 1
         /\ UNCHANGED <<board,commit,spent,favor,town,window,promised>>

Favor == /\ window = "obligations" /\ favor > 0 /\ (~leech \/ Broken)
         /\ favor' = favor - 1
         /\ UNCHANGED <<board,commit,spent,leech,town,answer,window,promised>>

Town == /\ window = "obligations" /\ town /\ ~leech
        /\ town' = FALSE
        /\ UNCHANGED <<board,commit,spent,leech,favor,answer,window,promised>>

Open == /\ window = "obligations" /\ ~leech /\ favor = 0 /\ ~town
        /\ window' = "free"
        /\ UNCHANGED <<board,commit,spent,leech,favor,town,answer,promised>>

Finish == /\ window = "free" /\ window' = "next"
          /\ UNCHANGED <<board,commit,spent,leech,favor,town,answer,promised>>

Next == \/ \E a,b,p,l,t \in BOOLEAN, f \in 0..2: Apply(a,b,p,l,f,t)
        \/ Leech \/ Favor \/ Town \/ Open \/ Finish
        \/ (window = "next" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars

AtomicPayment ==
    /\ commit = (board = <<TRUE,TRUE>>)
    /\ spent = (IF commit THEN 1 ELSE 0)
    /\ board[1] = board[2]
ReactionBeforeReward ==
    /\ answer <= 1
    /\ (leech => (answer = 0 /\ promised = <<favor,town>>))
    /\ (window \in {"free","next"} => (~leech /\ favor = 0 /\ ~town))
=============================================================================
