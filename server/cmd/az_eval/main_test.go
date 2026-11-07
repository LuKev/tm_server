package main

import (
	"context"
	"errors"
	"reflect"
	"testing"

	"github.com/lukev/tm_server/internal/az"
)

type fixedEvaluator struct {
	results []az.EvaluationResult
	err     error
}

func (e fixedEvaluator) Evaluate(context.Context, []az.EvaluationRequest) ([]az.EvaluationResult, error) {
	return e.results, e.err
}
func (fixedEvaluator) ModelID() string          { return "model-original" }
func (fixedEvaluator) CheckpointSHA256() string { return "original-checkpoint-hash" }

func TestZeroLearnedValuePreservesPolicyAndUnderlyingEvaluator(t *testing.T) {
	underlying := fixedEvaluator{results: []az.EvaluationResult{
		{PolicyLogits: []float32{.3, -.7}, Value: -.8},
		{PolicyLogits: []float32{1}, Value: .9},
	}}
	wrapped := zeroLearnedValue{underlying}
	output, err := wrapped.Evaluate(context.Background(), nil)
	if err != nil {
		t.Fatal(err)
	}
	for i := range output {
		if output[i].Value != 0 || !reflect.DeepEqual(output[i].PolicyLogits, underlying.results[i].PolicyLogits) {
			t.Fatalf("unexpected diagnostic output: %+v", output[i])
		}
	}
	if underlying.results[0].Value != -.8 || underlying.results[1].Value != .9 {
		t.Fatal("diagnostic mutated shared evaluator results")
	}
	if wrapped.ModelID() != "model-original/zero-learned-value" || wrapped.CheckpointSHA256() != underlying.CheckpointSHA256() {
		t.Fatal("diagnostic provenance lost")
	}
}

func TestZeroLearnedValuePreservesErrors(t *testing.T) {
	want := errors.New("inference failed")
	output, err := (zeroLearnedValue{fixedEvaluator{err: want}}).Evaluate(context.Background(), nil)
	if output != nil || !errors.Is(err, want) {
		t.Fatal("inference failure was hidden")
	}
}
