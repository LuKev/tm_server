package main

import (
	"context"
	"encoding/json"
	"flag"
	"fmt"
	"os"
	"os/signal"
	"syscall"

	"github.com/lukev/tm_server/internal/az"
)

// zeroLearnedValue is a diagnostic intervention. MCTS still handles terminal
// utility directly; only evaluator predictions are replaced.
type zeroLearnedValue struct{ az.Evaluator }

func (e zeroLearnedValue) Evaluate(ctx context.Context, requests []az.EvaluationRequest) ([]az.EvaluationResult, error) {
	results, err := e.Evaluator.Evaluate(ctx, requests)
	if err != nil {
		return nil, err
	}
	output := append([]az.EvaluationResult(nil), results...)
	for i := range output {
		output[i].Value = 0
	}
	return output, nil
}

func (e zeroLearnedValue) ModelID() string {
	identified, ok := e.Evaluator.(interface{ ModelID() string })
	if !ok || identified.ModelID() == "" {
		return ""
	}
	return identified.ModelID() + "/zero-learned-value"
}

func (e zeroLearnedValue) CheckpointSHA256() string {
	if identified, ok := e.Evaluator.(interface{ CheckpointSHA256() string }); ok {
		return identified.CheckpointSHA256()
	}
	return ""
}

func main() {
	var (
		inference           = flag.String("inference", "", "path to az_inference")
		candidateCheckpoint = flag.String("candidate-checkpoint", "", "candidate snapshot")
		candidateLatest     = flag.String("candidate-latest", "", "candidate latest.json")
		baselineCheckpoint  = flag.String("baseline-checkpoint", "", "baseline snapshot; empty uses random initialization")
		baselineLatest      = flag.String("baseline-latest", "", "baseline latest.json")
		baselineUniform     = flag.Bool("baseline-uniform", false, "use exact uniform-policy/zero-value ancestor")
		candidateZeroValue  = flag.Bool("candidate-zero-value", false, "diagnostic: replace candidate learned values with zero; retain exact terminal outcomes")
		baselineZeroValue   = flag.Bool("baseline-zero-value", false, "diagnostic: replace baseline learned values with zero; retain exact terminal outcomes")
		candidateMode       = flag.String("candidate-mode", "mcts", "candidate decision mode: mcts, policy, random, heuristic")
		baselineMode        = flag.String("baseline-mode", "mcts", "baseline decision mode: mcts, policy, random, heuristic; uniform MCTS is not random play")
		suite               = flag.String("suite", "development", "development or confirmatory; confirmatory requires a preregistered fixed sample")
		minimumEffect       = flag.Float64("minimum-effect", 0, "confirmatory minimum worthwhile score rate above 0.5")
		precisionTarget     = flag.Float64("precision-target", 0, "confirmatory maximum 95% interval half-width")
		modelConfig         = flag.String("model-config", "auto", "auto, debug, main, or large")
		inferenceDevice     = flag.String("inference-device", "cpu", "inference device: cpu, cuda, mps, or auto")
		inferenceThreads    = flag.Int("inference-torch-threads", 1, "PyTorch CPU threads; zero keeps the default")
		candidateSeed       = flag.Int64("candidate-model-seed", 1, "candidate random seed when no checkpoint is supplied")
		baselineSeed        = flag.Int64("baseline-model-seed", 0, "baseline random seed when no checkpoint is supplied")
		output              = flag.String("output", "", "immutable evaluation report directory")
		engineCommit        = flag.String("engine-commit", "", "required engine source revision")
		simulations         = flag.Int("simulations", 1, "MCTS simulations per decision")
		candidateSims       = flag.Int("candidate-simulations", 0, "candidate MCTS simulations; zero uses --simulations")
		baselineSims        = flag.Int("baseline-simulations", 0, "baseline MCTS simulations; zero uses --simulations")
		caseCount           = flag.Int("cases", 0, "number of fixed holdout cases; zero uses all")
		gamesPerBatch       = flag.Int("games-per-batch", 8, "maximum concurrent arena games; must be even")
		maxPlies            = flag.Int("max-plies", 2000, "natural-completion tripwire")
	)
	flag.Parse()
	if *output == "" || *engineCommit == "" {
		fatal(fmt.Errorf("--output and --engine-commit are required"))
	}
	for _, mode := range []string{*candidateMode, *baselineMode} {
		if mode != "mcts" && mode != "policy" && mode != "random" && mode != "heuristic" {
			fatal(fmt.Errorf("unknown decision mode %q", mode))
		}
	}
	neural := func(mode string) bool { return mode == "mcts" || mode == "policy" }
	if (*candidateZeroValue && *candidateMode != "mcts") || (*baselineZeroValue && (*baselineMode != "mcts" || *baselineUniform)) {
		fatal(fmt.Errorf("zero-value diagnostics require MCTS agents without --baseline-uniform"))
	}
	if *inference == "" && (neural(*candidateMode) || (neural(*baselineMode) && !*baselineUniform)) {
		fatal(fmt.Errorf("--inference is required for neural agents"))
	}
	candidatePath, err := az.ResolveCheckpointReference(*candidateCheckpoint, *candidateLatest)
	if err != nil {
		fatal(err)
	}
	baselinePath, err := az.ResolveCheckpointReference(*baselineCheckpoint, *baselineLatest)
	if err != nil {
		fatal(err)
	}
	if *baselineUniform && baselinePath != "" {
		fatal(fmt.Errorf("--baseline-uniform cannot be combined with a baseline checkpoint"))
	}
	if (!neural(*candidateMode) && candidatePath != "") || (!neural(*baselineMode) && (baselinePath != "" || *baselineUniform)) {
		fatal(fmt.Errorf("non-neural modes cannot use a checkpoint or --baseline-uniform"))
	}

	ctx, cancel := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer cancel()
	var candidate az.Evaluator = az.UniformEvaluator{}
	if neural(*candidateMode) {
		process, err := az.StartPythonEvaluatorWithOptions(ctx, *inference, az.PythonEvaluatorOptions{
			Checkpoint: candidatePath, ModelConfig: *modelConfig, Device: *inferenceDevice,
			Seed: *candidateSeed, TorchThreads: *inferenceThreads,
		})
		if err != nil {
			fatal(err)
		}
		defer process.Close()
		candidate = process
	}
	var baseline az.Evaluator = az.UniformEvaluator{}
	if !*baselineUniform && neural(*baselineMode) {
		if neural(*candidateMode) && baselinePath == candidatePath && *baselineSeed == *candidateSeed {
			baseline = candidate
		} else {
			baselineProcess, err := az.StartPythonEvaluatorWithOptions(ctx, *inference, az.PythonEvaluatorOptions{
				Checkpoint: baselinePath, ModelConfig: *modelConfig, Device: *inferenceDevice,
				Seed: *baselineSeed, TorchThreads: *inferenceThreads,
			})
			if err != nil {
				fatal(err)
			}
			defer baselineProcess.Close()
			baseline = baselineProcess
		}
	}

	// Apply after process sharing so an intervention on one side cannot leak
	// into the other side when both use the same underlying checkpoint process.
	if *candidateZeroValue {
		candidate = zeroLearnedValue{candidate}
	}
	if *baselineZeroValue {
		baseline = zeroLearnedValue{baseline}
	}
	cases := az.HoldoutCases()
	if *suite == "confirmatory" {
		cases = az.ConfirmatoryCases()
	} else if *suite != "development" {
		fatal(fmt.Errorf("unknown suite %q", *suite))
	}
	if *caseCount < 0 || *caseCount > len(cases) {
		fatal(fmt.Errorf("--cases must be between 0 and %d", len(cases)))
	}
	if *caseCount > 0 {
		cases = cases[:*caseCount]
	}
	holdoutSuiteID, err := az.HoldoutSuiteIdentity(cases)
	var confirmatory *az.ConfirmatoryPlan
	if *suite == "confirmatory" {
		holdoutSuiteID, err = az.ConfirmatorySuiteIdentity(cases)
		confirmatory = &az.ConfirmatoryPlan{Pairs: len(cases), MinimumEffect: *minimumEffect, PrecisionTarget: *precisionTarget, StoppingRule: "fixed_sample"}
	} else if *minimumEffect != 0 || *precisionTarget != 0 {
		fatal(fmt.Errorf("confirmatory flags require --suite confirmatory"))
	}
	if err != nil {
		fatal(err)
	}
	candidateBudget, baselineBudget := *candidateSims, *baselineSims
	if candidateBudget == 0 {
		candidateBudget = *simulations
	}
	if baselineBudget == 0 {
		baselineBudget = *simulations
	}
	report, err := az.RunPairedArena(ctx, candidate, baseline, cases, az.ArenaConfig{
		RegistrationDirectory: *output,
		HoldoutSuiteID:        holdoutSuiteID,
		Confirmatory:          confirmatory,
		CandidateMode:         *candidateMode, BaselineMode: *baselineMode,
		CandidateSimulations: candidateBudget, BaselineSimulations: baselineBudget,
		GamesPerBatch: *gamesPerBatch, CPUCT: 1.5, MaxPlies: *maxPlies,
	}, *engineCommit)
	if err != nil && report.FormatVersion != az.EvaluationFormatVersion {
		fatal(err)
	}
	ref, writeErr := az.WriteArenaReport(*output, report)
	if writeErr != nil {
		fatal(writeErr)
	}
	if err := json.NewEncoder(os.Stdout).Encode(struct {
		Report  az.ReportRef    `json:"report"`
		Summary az.ArenaSummary `json:"summary"`
	}{Report: ref, Summary: report.Summary}); err != nil {
		fatal(err)
	}
	if err != nil {
		fatal(err)
	}
	if !report.Summary.MechanicalValid {
		fatal(fmt.Errorf("arena attempt recorded failures; mechanical integrity is invalid"))
	}
}

func fatal(err error) {
	fmt.Fprintln(os.Stderr, err)
	os.Exit(1)
}
