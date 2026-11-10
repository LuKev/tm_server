package main

import (
	"context"
	"fmt"
	"github.com/lukev/tm_server/internal/az"
)

type exactAction struct {
	Action az.SearchAction `json:"action"`
	Value  *float32        `json:"value"`
}
type exactResult struct {
	Solved  bool          `json:"solved"`
	Nodes   int           `json:"nodes"`
	Cutoffs int           `json:"cutoffs"`
	Actions []exactAction `json:"actions"`
}
type exactSolver struct {
	ctx                          context.Context
	owner                        az.PlayerID
	limit, depth, nodes, cutoffs int
	cache                        map[az.Hash128]float32
	path                         map[az.Hash128]bool
}

// Exact minimax uses the actual decision owner, including consecutive decisions.
// Only fully solved subtrees enter the cache; cutoffs are unknown, never draws.
func (s *exactSolver) visit(p az.Position, depth int) (float32, bool, error) {
	if err := s.ctx.Err(); err != nil {
		return 0, false, err
	}
	if s.nodes >= s.limit {
		s.cutoffs++
		return 0, false, nil
	}
	s.nodes++
	if p.IsTerminal() {
		return p.Outcome(s.owner), true, nil
	}
	h := p.CanonicalHash()
	if v, ok := s.cache[h]; ok {
		return v, true, nil
	}
	if depth >= s.depth || s.path[h] {
		s.cutoffs++
		return 0, false, nil
	}
	s.path[h] = true
	defer delete(s.path, h)
	actions := p.LegalActions()
	if len(actions) == 0 {
		return 0, false, fmt.Errorf("nonterminal without actions")
	}
	best := float32(-2)
	maximize := p.DecisionPlayer() == s.owner
	if !maximize {
		best = 2
	}
	complete := true
	for _, a := range actions {
		c := p.Clone()
		if err := c.Apply(a); err != nil {
			return 0, false, err
		}
		v, ok, err := s.visit(c, depth+1)
		if err != nil {
			return 0, false, err
		}
		if !ok {
			complete = false
			continue
		}
		if (maximize && v > best) || (!maximize && v < best) {
			best = v
		}
	}
	if !complete {
		return 0, false, nil
	}
	s.cache[h] = best
	return best, true, nil
}

func solveExact(ctx context.Context, p az.Position, limit, depth int) (exactResult, error) {
	if limit < 1 || depth < 1 {
		return exactResult{}, fmt.Errorf("positive exact budgets required")
	}
	s := exactSolver{ctx: ctx, owner: p.DecisionPlayer(), limit: limit, depth: depth, cache: map[az.Hash128]float32{}, path: map[az.Hash128]bool{p.CanonicalHash(): true}}
	r := exactResult{Solved: true, Actions: []exactAction{}}
	for _, a := range p.LegalActions() {
		c := p.Clone()
		if err := c.Apply(a); err != nil {
			return r, err
		}
		v, ok, err := s.visit(c, 1)
		if err != nil {
			return r, err
		}
		row := exactAction{Action: a}
		if ok {
			value := v
			row.Value = &value
		} else {
			r.Solved = false
		}
		r.Actions = append(r.Actions, row)
	}
	r.Nodes = s.nodes
	r.Cutoffs = s.cutoffs
	return r, nil
}
