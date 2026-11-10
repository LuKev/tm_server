package main

import (
	"context"
	"github.com/lukev/tm_server/internal/az"
	"testing"
)

type exactTree struct {
	n     int
	same  bool
	cycle bool
}

func (p *exactTree) Clone() az.Position { c := *p; return &c }
func (p *exactTree) DecisionPlayer() az.PlayerID {
	if p.n == 1 && !p.same {
		return "b"
	}
	return "a"
}
func (p *exactTree) CanonicalHash() az.Hash128 { return az.Hash128{byte(p.n)} }
func (p *exactTree) IsTerminal() bool          { return p.n >= 2 }
func (p *exactTree) Outcome(owner az.PlayerID) float32 {
	v := float32(-1)
	if p.n == 3 {
		v = 1
	}
	if owner != "a" {
		v = -v
	}
	return v
}
func (p *exactTree) LegalActions() []az.SearchAction {
	if p.IsTerminal() {
		return nil
	}
	if p.n == 0 {
		return []az.SearchAction{{Amount: 1}}
	}
	if p.cycle {
		return []az.SearchAction{{Amount: 1}}
	}
	return []az.SearchAction{{Amount: 2}, {Amount: 3}}
}
func (p *exactTree) Apply(a az.SearchAction) error { p.n = a.Amount; return nil }
func TestExactOwnerBudgetAndCycle(t *testing.T) {
	for _, same := range []bool{false, true} {
		p := &exactTree{same: same}
		r, e := solveExact(context.Background(), p, 100, 10)
		want := float32(-1)
		if same {
			want = 1
		}
		if e != nil || !r.Solved || *r.Actions[0].Value != want || p.n != 0 {
			t.Fatalf("owner/mutation failure %+v %v", r, e)
		}
	}
	for _, p := range []*exactTree{{}, {cycle: true}} {
		r, e := solveExact(context.Background(), p, 1, 10)
		if e != nil || r.Solved || r.Actions[0].Value != nil || r.Nodes > 1 {
			t.Fatalf("budget converted to result %+v", r)
		}
	}
	r, e := solveExact(context.Background(), &exactTree{cycle: true}, 100, 10)
	if e != nil || r.Solved || r.Cutoffs == 0 {
		t.Fatalf("cycle %+v %v", r, e)
	}
	r, e = solveExact(context.Background(), &exactTree{}, 100, 1)
	if e != nil || r.Solved {
		t.Fatal("depth cutoff solved")
	}
	ctx, cancel := context.WithCancel(context.Background())
	cancel()
	if _, e := solveExact(ctx, &exactTree{}, 100, 10); e == nil {
		t.Fatal("cancel ignored")
	}
}
