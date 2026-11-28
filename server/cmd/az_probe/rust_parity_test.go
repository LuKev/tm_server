package azparity

import (
	"bytes"
	"context"
	"fmt"
	"math"
	"math/rand"
	"os"
	"os/exec"
	"path/filepath"
	"sort"
	"strings"
	"testing"

	"github.com/lukev/tm_server/internal/az"
	"github.com/lukev/tm_server/internal/game"
	"github.com/lukev/tm_server/internal/game/board"
	"github.com/lukev/tm_server/internal/game/factions"
	"github.com/lukev/tm_server/internal/models"
)

func TestRustEconomyMatchesAllBaseFactions(t *testing.T) {
	path := filepath.Join(os.Getenv("TEST_SRCDIR"), os.Getenv("TEST_WORKSPACE"), "rust_engine", "search_parity_fixture")
	var input, want strings.Builder
	for kind := models.FactionNomads; kind <= models.FactionDwarves; kind++ {
		f := factions.NewFaction(kind)
		for i, cost := range []factions.Cost{f.GetDwellingCost(), f.GetTradingHouseCost(), f.GetTempleCost(), f.GetSanctuaryCost(), f.GetStrongholdCost()} {
			adjacent := cost.Coins
			if i == 1 {
				adjacent /= 2
			}
			fmt.Fprintln(&want, "building", cost.Coins, cost.Workers, cost.Priests, cost.Power, adjacent)
		}
		for _, shipping := range []bool{true, false} {
			state := game.NewGameState()
			if err := state.AddPlayer("p0", factions.NewFaction(kind)); err != nil {
				t.Fatal(err)
			}
			state.Phase = game.PhaseAction
			state.TurnOrder = []string{"p0"}
			p := state.GetPlayer("p0")
			p.Resources.Coins, p.Resources.Workers, p.Resources.Priests = 100, 100, 7
			var a game.Action = game.NewAdvanceDiggingAction("p0")
			if shipping {
				a = game.NewAdvanceShippingAction("p0")
			}
			for n := 0; a.Validate(state) == nil; n++ {
				if n >= 5 {
					t.Fatal("development track did not reach cap")
				}
				if err := a.Execute(state); err != nil {
					t.Fatal(err)
				}
				level := p.DiggingLevel
				if shipping {
					level = p.ShippingLevel
				}
				fmt.Fprintln(&want, "track", level, p.Resources.Coins, p.Resources.Workers, p.Resources.Priests, p.VictoryPoints)
			}
			fmt.Fprintln(&want, "track end")
		}
		fmt.Fprintln(&input, 9*5*4*2*2)
		for d := 0; d <= 8; d++ {
			for th := 0; th <= 4; th++ {
				for tp := 0; tp <= 3; tp++ {
					for sa := 0; sa <= 1; sa++ {
						for sh := 0; sh <= 1; sh++ {
							n := d + 2*th + 3*tp + 4*sa + 5*sh
							card := game.BonusCardType(n % 9)
							var mask uint16
							var favorTiles []game.FavorTileType
							for i, tile := range []game.FavorTileType{game.FavorEarth2, game.FavorAir2, game.FavorFire1} {
								if n&(1<<i) != 0 {
									mask |= 1 << tile
									favorTiles = append(favorTiles, tile)
								}
							}
							fmt.Fprintln(&input, d, th, tp, sa, sh, int(card), mask)
							c, w, p, pw := game.GetBonusCardIncomeBonus(card)
							fc, fw, fpw := game.GetFavorTileIncomeBonus(favorTiles)
							c, w, pw = c+fc, w+fw, pw+fpw
							incomes := []factions.Income{f.GetBaseFactionIncome(), f.GetDwellingIncome(d), f.GetTradingHouseIncome(th), f.GetTempleIncome(tp)}
							if sa == 1 {
								incomes = append(incomes, f.GetSanctuaryIncome())
							}
							if sh == 1 {
								incomes = append(incomes, f.GetStrongholdIncome())
							}
							for _, add := range incomes {
								c, w, p, pw = c+add.Coins, w+add.Workers, p+add.Priests, pw+add.Power
							}
							fmt.Fprintln(&want, "income", c, w, p, pw)
						}
					}
				}
			}
		}
	}
	cmd := exec.Command(path, "economy")
	cmd.Stdin = strings.NewReader(input.String())
	var stderr bytes.Buffer
	cmd.Stderr = &stderr
	actual, err := cmd.Output()
	if err != nil {
		t.Fatalf("economy fixture: %v: %s", err, stderr.String())
	}
	gotRows, wantRows := strings.Split(string(actual), "\n"), strings.Split(want.String(), "\n")
	if len(gotRows) != len(wantRows) {
		t.Fatalf("economy rows Rust %d Go %d", len(gotRows), len(wantRows))
	}
	for i, want := range wantRows {
		if gotRows[i] != want {
			t.Fatalf("economy row %d: Rust %q; Go %q", i, gotRows[i], want)
		}
	}
}

func TestRustSetupMatchesReferenceLegalActionsAndPlacements(t *testing.T) {
	path := filepath.Join(os.Getenv("TEST_SRCDIR"), os.Getenv("TEST_WORKSPACE"), "rust_engine", "search_parity_fixture")
	matchups := [][2]models.FactionType{
		{models.FactionWitches, models.FactionEngineers},
		{models.FactionNomads, models.FactionChaosMagicians},
		{models.FactionFakirs, models.FactionGiants},
		{models.FactionAuren, models.FactionDwarves},
		{models.FactionMermaids, models.FactionAlchemists},
		{models.FactionHalflings, models.FactionDarklings},
		{models.FactionCultists, models.FactionSwarmlings},
	}
	coveredWindows := 0
	for _, pair := range matchups {
		for _, matchup := range [][2]models.FactionType{pair, {pair[1], pair[0]}} {
			t.Run(fmt.Sprintf("%s_vs_%s", matchup[0], matchup[1]), func(t *testing.T) {
				compareSetup(t, path, matchup, 734+int64(matchup[0]), false, nil)
				t.Run("economic_actions", func(t *testing.T) {
					if compareSetup(t, path, matchup, 734+int64(matchup[0]), true, nil) {
						coveredWindows++
					}
				})
			})
		}
	}
	if coveredWindows < 10 {
		t.Fatalf("fixture coverage regressed: %d of 14 traces exercised a post-action conversion and handoff", coveredWindows)
	}
}

func TestRustArchivedSelfPlay(t *testing.T) {
	dirs := os.Getenv("TM_RUST_ARCHIVE_DIRS")
	if dirs == "" {
		t.Skip("archived run directories are not Bazel test data; set TM_RUST_ARCHIVE_DIRS for the external corpus")
	}
	path := filepath.Join(os.Getenv("TEST_SRCDIR"), os.Getenv("TEST_WORKSPACE"), "rust_engine", "search_parity_fixture")
	seen := [2]map[models.FactionType]bool{{}, {}}
	games, steps, incompatible := 0, 0, 0
	for _, dir := range filepath.SplitList(dirs) {
		paths, err := filepath.Glob(filepath.Join(dir, "trajectory-*.json.gz"))
		if err != nil || len(paths) == 0 {
			t.Fatalf("no self-play shards in %s: %v", dir, err)
		}
		for _, shard := range paths {
			archived, ref, err := az.ReadTrajectoryShard(shard)
			if err != nil {
				t.Fatal(err)
			}
			f := archived.Manifest.Factions
			if seen[0][f[0]] && seen[1][f[1]] {
				continue
			}
			// Historical Go omitted occupancy limits. Those trajectories remain
			// intact but are not valid games under the corrected Rust contract.
			var slots [4][4]int
			var invalid bool
			for _, step := range archived.Steps {
				a := step.Actions[step.ChosenIndex]
				if a.Kind == game.ActionSendPriestToCult && a.Amount >= 2 {
					slots[a.Track][a.Amount]++
					invalid = invalid || slots[a.Track][a.Amount] > cultSlotLimit(a.Amount)
				}
			}
			if invalid {
				incompatible++
				continue
			}
			t.Run(fmt.Sprintf("%s_vs_%s_%s", f[0], f[1], ref.SHA256[:12]), func(t *testing.T) {
				if err := verifyArchivedTrajectory(archived); err != nil {
					t.Fatalf("source archive does not replay against Go: %v", err)
				}
				compareSetup(t, path, f, archived.Manifest.Seed, true, &archived)
			})
			games++
			steps += len(archived.Steps)
			seen[0][f[0]], seen[1][f[1]] = true, true
			if len(seen[0]) == 14 && len(seen[1]) == 14 {
				t.Logf("verified archive: %d natural games, %d decisions, all 14 factions in both seats; %d incompatible candidates used an occupied cult priest slot", games, steps, incompatible)
				return
			}
		}
	}
	t.Fatalf("incomplete bilateral archive coverage: %d and %d factions in %d games", len(seen[0]), len(seen[1]), games)
}

func verifyArchivedTrajectory(t az.Trajectory) error {
	p, err := az.NewBaseGame(t.Manifest.Seed, t.Manifest.Factions[0], t.Manifest.Factions[1])
	if err != nil {
		return err
	}
	for ply, step := range t.Steps {
		if p.CanonicalHash().String() != step.StateHash || string(p.DecisionPlayer()) != fmt.Sprintf("p%d", step.DecisionSeat) {
			return fmt.Errorf("replay state/owner mismatch at ply %d", ply)
		}
		actions := p.LegalActions()
		if len(actions) != len(step.Actions) {
			return fmt.Errorf("legal action count mismatch at ply %d", ply)
		}
		for i, action := range actions {
			if action.Key() != step.Actions[i].Key() {
				return fmt.Errorf("legal action identity mismatch at ply %d index %d", ply, i)
			}
		}
		if err := p.Apply(actions[step.ChosenIndex]); err != nil {
			return err
		}
		if p.CanonicalHash().String() != step.NextStateHash {
			return fmt.Errorf("next state mismatch at ply %d", ply)
		}
	}
	if !p.IsTerminal() || p.CanonicalHash().String() != t.TerminalStateHash {
		return fmt.Errorf("terminal replay mismatch")
	}
	return nil
}

func cultSlotLimit(spaces int) int {
	if spaces == 2 {
		return 3
	}
	return 1
}

func compareSetup(t *testing.T, path string, matchup [2]models.FactionType, seed int64, economic bool, archive *az.Trajectory) bool {
	t.Helper()
	position, err := az.NewBaseGame(seed, matchup[0], matchup[1])
	if err != nil {
		t.Fatal(err)
	}
	state := position.StateClone()
	var input, want strings.Builder
	fmt.Fprintln(&input, int(matchup[0]), int(matchup[1]))
	var all []board.Hex
	for hex := range state.Map.Hexes {
		all = append(all, hex)
	}
	sort.Slice(all, func(i, j int) bool {
		if all[i].Q != all[j].Q {
			return all[i].Q < all[j].Q
		}
		return all[i].R < all[j].R
	})
	for _, hex := range all {
		fmt.Fprintln(&want, "terrain", hex.Q, hex.R, int(state.Map.Hexes[hex].Terrain))
	}
	for card := range state.BonusCards.Available {
		fmt.Fprintln(&input, int(card))
	}
	encode := func(action az.SearchAction) string {
		if action.Kind == game.ActionSetupDwelling {
			return fmt.Sprintf("d %d %d", action.Hexes[0].Q, action.Hexes[0].R)
		}
		if action.Kind == game.ActionSetupBonusCard {
			return fmt.Sprintf("b %d", action.Card)
		}
		t.Fatalf("unexpected setup action %s", action.Key())
		return ""
	}
	decisions := 0
	for ; position.StateClone().Phase == game.PhaseSetup; decisions++ {
		if decisions >= 7 {
			t.Fatal("setup did not end")
		}
		owner := 0
		if position.DecisionPlayer() == "p1" {
			owner = 1
		}
		fmt.Fprintln(&want, "owner", owner)
		actions := position.LegalActions()
		rows := make([]string, 0, len(actions))
		for _, action := range actions {
			rows = append(rows, encode(action))
		}
		sort.Strings(rows)
		for _, row := range rows {
			fmt.Fprintln(&want, row)
		}
		chosen := actions[len(actions)/2]
		if archive != nil {
			s := archive.Steps[decisions]
			chosen = s.Actions[s.ChosenIndex]
		}
		fmt.Fprintln(&input, encode(chosen))
		if err := position.Apply(chosen); err != nil {
			t.Fatal(err)
		}
	}
	state = position.StateClone()
	var structures []board.Hex
	for hex, tile := range state.Map.Hexes {
		if tile.Building != nil {
			structures = append(structures, hex)
		}
	}
	sort.Slice(structures, func(i, j int) bool {
		if structures[i].Q != structures[j].Q {
			return structures[i].Q < structures[j].Q
		}
		return structures[i].R < structures[j].R
	})
	for _, hex := range structures {
		owner := 0
		if state.Map.Hexes[hex].Building.PlayerID == "p1" {
			owner = 1
		}
		fmt.Fprintln(&want, "structure", hex.Q, hex.R, owner)
	}
	for _, id := range []string{"p0", "p1"} {
		fmt.Fprintln(&want, "card", int(state.BonusCards.PlayerCards[id]))
	}
	if state.Phase != game.PhaseAction || position.DecisionPlayer() != "p0" {
		t.Fatalf("unexpected round-one decision owner: %v %s", state.Phase, position.DecisionPlayer())
	}
	fmt.Fprintln(&want, "opener", 0)
	for _, id := range []string{"p0", "p1"} {
		p := state.GetPlayer(id)
		r, c := p.Resources, p.CultPositions
		fmt.Fprintln(&want, "income", r.Coins, r.Workers, r.Priests, r.Power.Bowl1, r.Power.Bowl2, r.Power.Bowl3,
			c[game.CultFire], c[game.CultWater], c[game.CultEarth], c[game.CultAir], p.ShippingLevel, p.VictoryPoints)
	}
	for card := game.BonusCardPriest; card <= game.BonusCardStrongholdSanctuary; card++ {
		if coins, ok := state.BonusCards.Available[card]; ok {
			fmt.Fprintln(&want, "leftover", int(card), coins)
		}
	}
	coveredWindows := false
	if economic {
		var chosen []az.SearchAction
		if archive != nil {
			for _, step := range archive.Steps[decisions:] {
				chosen = append(chosen, step.Actions[step.ChosenIndex])
			}
		}
		coveredWindows = compareEconomicSequence(t, position, &input, &want, chosen)
	} else {
		comparePassSequence(t, position, &input, &want, seed%2 == 0)
	}
	cmd := exec.Command(path, "setup")
	cmd.Stdin = strings.NewReader(input.String())
	actual, err := cmd.CombinedOutput()
	if err != nil {
		rows := strings.Split(strings.TrimSpace(string(actual)), "\n")
		t.Fatalf("setup fixture exited: %v: %s", err, rows[len(rows)-1])
	}
	gotRows, wantRows := strings.Split(string(actual), "\n"), strings.Split(want.String(), "\n")
	for i := 0; i < len(gotRows) && i < len(wantRows); i++ {
		if gotRows[i] != wantRows[i] {
			t.Fatalf("setup/round parity row %d: Rust %q; Go %q", i, gotRows[i], wantRows[i])
		}
	}
	if len(gotRows) != len(wantRows) {
		t.Fatalf("setup/round parity length: Rust %d; Go %d", len(gotRows), len(wantRows))
	}
	return coveredWindows
}

func compareEconomicSequence(t *testing.T, position *az.GamePosition, input, want *strings.Builder, archived []az.SearchAction) bool {
	t.Helper()
	state := position.StateClone()
	fmt.Fprint(input, "game")
	for _, tile := range state.ScoringTiles.Tiles {
		fmt.Fprint(input, " ", int(tile.Type))
	}
	fmt.Fprintln(input)
	conversions := map[game.ConversionType]int{
		game.ConversionPowerToCoin: 0, game.ConversionPowerToWorker: 1, game.ConversionPowerToPriest: 2,
		game.ConversionPriestToWorker: 3, game.ConversionWorkerToCoin: 4,
		game.ConversionAlchVPToCoin: 5, game.ConversionAlchCoinToVP: 6,
	}
	encode := func(a az.SearchAction) string {
		switch a.Kind {
		case game.ActionBurnPower:
			return fmt.Sprintf("b,%d", a.Amount)
		case game.ActionConversion:
			if id, ok := conversions[a.Conversion]; ok {
				return fmt.Sprintf("c,%d,%d", id, a.Amount)
			}
		case game.ActionAdvanceShipping:
			return "h"
		case game.ActionAdvanceDigging:
			return "d"
		case game.ActionFinishTurn:
			return "f"
		case game.ActionPass:
			return fmt.Sprintf("p,%d", a.Card)
		case game.ActionDiscardPendingSpade:
			return fmt.Sprintf("s,%d", a.Amount)
		case game.ActionTransformAndBuild:
			h := a.Hexes[0]
			return fmt.Sprintf("t,%d,%d,%d,%d,%t,%t", h.Q, h.R, a.Terrain, a.TerrainSteps, a.Build, a.UseSkip)
		case game.ActionUpgradeBuilding:
			h := a.Hexes[0]
			return fmt.Sprintf("u,%d,%d,%d", h.Q, h.R, a.Building)
		case game.ActionAcceptPowerLeech:
			return "la"
		case game.ActionDeclinePowerLeech:
			return "ld"
		case game.ActionSelectFavorTile:
			return fmt.Sprintf("fr,%d", a.FavorTile)
		case game.ActionUseDarklingsPriestOrdination:
			return fmt.Sprintf("ord,%d", a.Amount)
		case game.ActionSelectCultistsCultTrack:
			return fmt.Sprintf("cl,%d", a.Track)
		case game.ActionSelectTownTile:
			h := a.Hexes[0]
			return fmt.Sprintf("town,%d,%d,%d", h.Q, h.R, int(a.TownTile))
		case game.ActionSelectTownCultTop:
			mask := 0
			for _, track := range a.Tracks {
				mask |= 1 << track
			}
			return fmt.Sprintf("top,%d", mask)
		case game.ActionApplyHalflingsSpade:
			h := a.Hexes[0]
			return fmt.Sprintf("hs,%d,%d,%d", h.Q, h.R, a.Terrain)
		case game.ActionBuildHalflingsDwelling:
			h := a.Hexes[0]
			return fmt.Sprintf("hd,%d,%d", h.Q, h.R)
		case game.ActionSkipHalflingsDwelling:
			return "hx"
		case game.ActionUseCultSpade:
			h := a.Hexes[0]
			return fmt.Sprintf("cs,%d,%d,%d", h.Q, h.R, a.Terrain)
		case game.ActionSendPriestToCult:
			return fmt.Sprintf("pr,%d,%d", a.Track, a.Amount)
		case game.ActionEngineersBridge:
			x, y := a.Hexes[0], a.Hexes[1]
			return fmt.Sprintf("br,true,%d,%d,%d,%d", x.Q, x.R, y.Q, y.R)
		case game.ActionPowerAction:
			if a.DeclineReward {
				return fmt.Sprintf("pb,%d", a.Power)
			}
			if a.Power == game.PowerActionBridge {
				x, y := a.Hexes[0], a.Hexes[1]
				return fmt.Sprintf("br,false,%d,%d,%d,%d", x.Q, x.R, y.Q, y.R)
			}
			if a.Power < game.PowerActionSpade1 {
				return fmt.Sprintf("pg,%d", a.Power)
			}
			if len(a.Hexes) == 0 {
				return fmt.Sprintf("ps,%d", a.Power)
			}
			h := a.Hexes[0]
			key := fmt.Sprintf("ps,%d,%d,%d,%d,%t,%t", a.Power, h.Q, h.R, a.Terrain, a.Build, a.UseSkip)
			if len(a.Hexes) == 2 {
				h2 := a.Hexes[1]
				key += fmt.Sprintf(",%d,%d,%d,%t", h2.Q, h2.R, a.Terrain2, a.UseSkip2)
			}
			return key
		case game.ActionSpecialAction:
			id := a.Special
			switch id {
			case game.SpecialActionChaosMagiciansDoubleTurn:
				return fmt.Sprintf("sp,%d", id)
			case game.SpecialActionAurenCultAdvance, game.SpecialActionWater2CultAdvance, game.SpecialActionBonusCardCultAdvance:
				return fmt.Sprintf("sp,%d,%d", id, a.Track)
			case game.SpecialActionSwarmlingsUpgrade, game.SpecialActionWitchesRide:
				h := a.Hexes[0]
				return fmt.Sprintf("sp,%d,%d,%d", id, h.Q, h.R)
			case game.SpecialActionGiantsTransform, game.SpecialActionNomadsSandstorm:
				h := a.Hexes[0]
				return fmt.Sprintf("sp,%d,%d,%d,%t", id, h.Q, h.R, a.Build)
			case game.SpecialActionBonusCardSpade:
				h := a.Hexes[0]
				return fmt.Sprintf("sp,%d,%d,%d,%d,%t,%t", id, h.Q, h.R, a.Terrain, a.Build, a.UseSkip)
			}
		}
		return ""
	}
	var hexes []board.Hex
	for h := range state.Map.Hexes {
		hexes = append(hexes, h)
	}
	sort.Slice(hexes, func(i, j int) bool { a, b := hexes[i], hexes[j]; return a.Q < b.Q || a.Q == b.Q && a.R < b.R })
	before, after, handedOff := 0, 0, 0
	coverage := map[string]int{}
	last := ""
	for step := 0; step <= max(420, len(archived)); step++ {
		state = position.StateClone()
		if position.IsTerminal() {
			for _, id := range []string{"p0", "p1"} {
				s := state.FinalScoring[id]
				fmt.Fprintln(want, "score", s.LargestAreaSize, s.AreaVP, s.CultVP, s.TotalResourceValue, s.ResourceVP, s.TotalVP)
			}
			if archived == nil && before == 0 {
				t.Fatal("no before-action conversion")
			}
			if archived != nil && step != len(archived) {
				t.Fatalf("reached terminal at %d, archive has %d decisions", step, len(archived))
			}
			t.Logf("construction trace coverage: %v", coverage)
			return after > 0 && handedOff > 0
		}
		playerID := string(position.DecisionPlayer())
		seat, window := 0, 0
		if playerID == "p1" {
			seat = 1
		}
		if state.PendingFreeActionsPlayerID != "" {
			window = 1
		}
		fmt.Fprintln(want, "turn", state.Round, seat, window)
		if state.Phase == game.PhaseIncome {
			fmt.Fprintln(want, "rewards", state.PendingCultRewardSpades["p0"], state.PendingCultRewardSpades["p1"])
		}
		if offers := state.PendingLeechOffers[playerID]; len(offers) > 0 {
			o := offers[0]
			fmt.Fprintln(want, "offer", 1-seat, o.SourceHex.Q, o.SourceHex.R, o.Amount)
		}
		var power, extra int
		for i, used := range state.PowerActions.UsedActions {
			if used {
				power |= 1 << i
			}
		}
		if pending := state.PendingChaosMagiciansDoubleTurn; pending != nil {
			extra = pending.ActionsRemaining
		}
		var specials [2]int
		for p, id := range []string{"p0", "p1"} {
			for i, used := range state.GetPlayer(id).SpecialActionsUsed {
				if used {
					specials[p] |= 1 << i
				}
			}
		}
		fmt.Fprintln(want, "rights", power, specials[0], specials[1], extra)
		for _, id := range []string{"p0", "p1"} {
			p := state.GetPlayer(id)
			r, c := p.Resources, p.CultPositions
			mask := 0
			for _, tile := range state.FavorTiles.GetPlayerTiles(id) {
				mask |= 1 << tile
			}
			fmt.Fprint(want, "priests")
			for track := game.CultFire; track <= game.CultAir; track++ {
				for spaces := 2; spaces <= 3; spaces++ {
					n := 0
					for _, p := range state.CultTracks.PriestsOnTrack[track][spaces] {
						if p == id {
							n++
						}
					}
					fmt.Fprint(want, " ", n)
				}
			}
			fmt.Fprintln(want)
			fmt.Fprintln(want, "wallet", r.Coins, r.Workers, r.Priests, r.Power.Bowl1, r.Power.Bowl2, r.Power.Bowl3, p.VictoryPoints, p.ShippingLevel, p.DiggingLevel, p.Keys, c[game.CultFire], c[game.CultWater], c[game.CultEarth], c[game.CultAir], mask)
		}
		lessHex := func(a, b board.Hex) bool { return a.R < b.R || a.R == b.R && a.Q < b.Q }
		type edge struct {
			a, b board.Hex
			seat int
		}
		var bridges []edge
		for e, p := range state.Map.Bridges {
			a, b := e.H1, e.H2
			if lessHex(b, a) {
				a, b = b, a
			}
			seat := 0
			if p == "p1" {
				seat = 1
			}
			bridges = append(bridges, edge{a, b, seat})
		}
		sort.Slice(bridges, func(i, j int) bool {
			a, b := bridges[i], bridges[j]
			return a.a.Q < b.a.Q || a.a.Q == b.a.Q && (a.a.R < b.a.R || a.a.R == b.a.R && (a.b.Q < b.b.Q || a.b.Q == b.b.Q && a.b.R < b.b.R))
		})
		for _, e := range bridges {
			fmt.Fprintln(want, "bridge", e.a.Q, e.a.R, e.b.Q, e.b.R, e.seat)
		}
		for _, hex := range hexes {
			h := state.Map.GetHex(hex)
			seat, kind, tile := -1, -1, -1
			if h.Building != nil {
				seat, kind = 0, int(h.Building.Type)
				if h.Building.PlayerID == "p1" {
					seat = 1
				}
			}
			if h.HasTownTile {
				tile = int(h.TownTileType)
			}
			fmt.Fprintln(want, "board", hex.Q, hex.R, int(h.Terrain), seat, kind, h.PartOfTown, tile)
		}
		var keys []string
		actions := map[string]az.SearchAction{}
		for _, a := range position.LegalActions() {
			if a.Kind == game.ActionSendPriestToCult && a.Amount >= 2 && len(state.CultTracks.PriestsOnTrack[a.Track][a.Amount]) >= cultSlotLimit(a.Amount) {
				continue
			}
			if key := encode(a); key != "" {
				if _, dup := actions[key]; dup {
					t.Fatalf("duplicate parity key %s", key)
				}
				keys = append(keys, key)
				actions[key] = a
			} else {
				t.Fatalf("unrepresented reference action in native fixture: %s", a.Key())
			}
		}
		sort.Strings(keys)
		for _, key := range keys {
			fmt.Fprintln(want, "choice", key)
		}
		if archived != nil {
			if step >= len(archived) {
				t.Fatal("archive ended before reaching terminal")
			}
			choice := archived[step]
			fmt.Fprintln(input, encode(choice))
			if err := position.Apply(choice); err != nil {
				t.Fatal(err)
			}
			continue
		}
		var order []string
		switch {
		case state.Phase == game.PhaseIncome:
			for _, key := range keys {
				if strings.HasPrefix(key, "cs,") {
					order = append(order, key)
				}
			}
			order = append(order, "s,1")
		case window != 0:
			if last == "d" || last == "h" || strings.HasPrefix(last, "u,") || strings.HasPrefix(last, "t,") {
				order = append(order, "c,4,1")
			}
			order = append(order, "f")
		default:
			if (coverage["la"]+coverage["ld"])%2 == 0 {
				order = append(order, "la", "ld")
			} else {
				order = append(order, "ld", "la")
			}
			for _, prefix := range []string{"ord,3", "ord,2", "ord,1", "ord,0", "fr,4", "town,", "top,", "fr,", "cl,", "hd,", "hs,", "hx"} {
				for _, key := range keys {
					if strings.HasPrefix(key, prefix) {
						order = append(order, key)
					}
				}
			}
			r := state.GetPlayer(playerID).Resources
			if before == 0 && !strings.HasPrefix(last, "c,4") {
				order = append(order, "c,4,1")
			}
			for _, key := range keys {
				if strings.HasPrefix(key, "sp,") {
					order = append(order, key)
				}
			}
			if state.Round >= 2 {
				for _, key := range keys {
					a := actions[key]
					if a.Kind == game.ActionEngineersBridge || a.Kind == game.ActionPowerAction && len(a.Hexes) == 2 {
						order = append(order, key)
					}
				}
				order = append(order, "pg,1", "pg,2", "pg,3")
			}
			for _, building := range []models.BuildingType{models.BuildingStronghold, models.BuildingSanctuary, models.BuildingTemple, models.BuildingTradingHouse} {
				for _, key := range keys {
					if a := actions[key]; a.Kind == game.ActionUpgradeBuilding && a.Building == building {
						order = append(order, key)
					}
				}
			}
			// Prioritize new buildings with adjacency to one of our own structures.
			for _, key := range keys {
				if a := actions[key]; a.Kind == game.ActionTransformAndBuild && a.Build {
					if h := a.Hexes[0]; len(h.Neighbors()) == 6 {
						for _, n := range h.Neighbors() {
							if m := state.Map.GetHex(n); m != nil && m.Building != nil && m.Building.PlayerID == playerID {
								order = append(order, key)
								break
							}
						}
					}
				}
			}
			for _, key := range keys {
				if a := actions[key]; a.Kind == game.ActionTransformAndBuild && a.Build {
					order = append(order, key)
				}
			}
			order = append(order, "d", "h")
			for _, key := range keys {
				if strings.HasPrefix(key, "pr,") {
					order = append(order, key)
				}
			}
			if r.Priests == 0 && !strings.HasPrefix(last, "c,2") {
				order = append(order, "c,2,1")
				if deficit := 5 - r.Power.Bowl3; deficit > 0 {
					order = append(order, fmt.Sprintf("b,%d", deficit))
				}
			}
			for _, key := range keys {
				if strings.HasPrefix(key, "p,") {
					order = append(order, key)
				}
			}
		}
		chosen := ""
		for _, candidate := range order {
			if _, ok := actions[candidate]; ok {
				chosen = candidate
				break
			}
		}
		if chosen == "" {
			t.Fatalf("no supported action in round %d, legal subset %v", state.Round, keys)
		}
		kind, _, _ := strings.Cut(chosen, ",")
		coverage[kind]++
		if chosen == "f" {
			handedOff++
		} else if kind == "c" {
			if window == 0 {
				before++
			} else {
				after++
			}
		}
		fmt.Fprintln(input, chosen)
		if err := position.Apply(actions[chosen]); err != nil {
			t.Fatal(err)
		}
		last = chosen
	}
	t.Fatal("construction trace did not end within 420 decisions")
	return false
}
func comparePassSequence(t *testing.T, position *az.GamePosition, input, want *strings.Builder, elevatedCults bool) {
	t.Helper()
	state := position.StateClone()
	fmt.Fprint(input, "rounds")
	for _, tile := range state.ScoringTiles.Tiles {
		fmt.Fprint(input, " ", int(tile.Type))
	}
	fmt.Fprintln(input)
	for i, id := range []string{"p0", "p1"} {
		for _, track := range []game.CultTrack{game.CultFire, game.CultWater, game.CultEarth, game.CultAir} {
			if elevatedCults {
				// A synthetic scenario guarantees the cult thresholds exercise spade interludes.
				state.CultTracks.PlayerPositions[id][track] = 8 - i
				state.GetPlayer(id).CultPositions[track] = 8 - i
			}
			fmt.Fprint(input, state.CultTracks.GetPosition(id, track), " ")
		}
		fmt.Fprintln(input)
	}
	var err error
	position, err = az.NewPosition(state)
	if err != nil {
		t.Fatal(err)
	}
	for step := 0; step < 40; step++ {
		state = position.StateClone()
		phase, owner := "a", -1
		switch state.Phase {
		case game.PhaseAction:
		case game.PhaseIncome:
			phase = "i"
		case game.PhaseEnd:
			phase = "f"
		default:
			t.Fatalf("unexpected phase %v", state.Phase)
		}
		if player := position.DecisionPlayer(); player == "p0" {
			owner = 0
		} else if player == "p1" {
			owner = 1
		}
		fmt.Fprintln(want, "round", state.Round, phase, owner, state.PendingCultRewardSpades["p0"], state.PendingCultRewardSpades["p1"])
		for _, id := range []string{"p0", "p1"} {
			p := state.GetPlayer(id)
			vp := p.VictoryPoints
			if state.Phase == game.PhaseEnd {
				vp = state.FinalScoring[id].BaseVP
			}
			r := p.Resources
			fmt.Fprintln(want, "wallet", int(state.BonusCards.PlayerCards[id]), r.Coins, r.Workers, r.Priests, r.Power.Bowl1, r.Power.Bowl2, r.Power.Bowl3, vp)
		}
		for card := game.BonusCardPriest; card <= game.BonusCardStrongholdSanctuary; card++ {
			if coins, ok := state.BonusCards.Available[card]; ok {
				fmt.Fprintln(want, "pool", int(card), coins)
			}
		}
		if position.IsTerminal() {
			return
		}
		var candidates []az.SearchAction
		if phase == "i" {
			for _, action := range position.LegalActions() {
				if action.Kind == game.ActionDiscardPendingSpade {
					candidates = append(candidates, action)
				}
			}
			if len(candidates) == 0 {
				t.Fatal("missing cult-spade discard")
			}
			fmt.Fprintln(input, "s", candidates[0].Amount)
		} else {
			for _, action := range position.LegalActions() {
				if action.Kind == game.ActionPass {
					candidates = append(candidates, action)
				}
			}
			if len(candidates) == 0 {
				t.Fatal("missing legal pass")
			}
			sort.Slice(candidates, func(i, j int) bool { return candidates[i].Card < candidates[j].Card })
			for _, action := range candidates {
				fmt.Fprintln(want, "pass", int(action.Card))
			}
			choice := 0
			if elevatedCults && state.Round == 6 {
				choice = len(candidates) - 1
			}
			fmt.Fprintln(input, "p", int(candidates[choice].Card))
			candidates[0] = candidates[choice]
		}
		if err := position.Apply(candidates[0]); err != nil {
			t.Fatal(err)
		}
	}
	t.Fatal("round fixture did not end naturally")
}

func TestRustCultAdvancementMatchesReference(t *testing.T) {
	path := filepath.Join(os.Getenv("TEST_SRCDIR"), os.Getenv("TEST_WORKSPACE"), "rust_engine", "search_parity_fixture")
	var input, want strings.Builder
	for before := 0; before <= 10; before++ {
		for _, rival := range []int{0, 10} {
			if before == 10 && rival == 10 {
				continue
			}
			for spaces := 0; spaces <= 10; spaces++ {
				for keys := -1; keys <= 1; keys++ {
					for credit := 0; credit <= 2; credit++ {
						for _, bowls := range [][3]int{{5, 7, 0}, {0, 5, 7}, {0, 0, 12}} {
							cults := game.NewCultTrackState()
							cults.InitializePlayer("p0")
							cults.InitializePlayer("p1")
							cults.PlayerPositions["p0"][game.CultFire] = before
							cults.PlayerPositions["p1"][game.CultFire] = rival
							if before == 10 {
								cults.Position10Occupied[game.CultFire] = "p0"
							} else if rival == 10 {
								cults.Position10Occupied[game.CultFire] = "p1"
							}
							pending := []*game.PendingTownFormation{{CanBeDelayed: true}, nil}
							for range credit {
								pending = append(pending, &game.PendingTownFormation{})
							}
							gs := &game.GameState{PendingTownFormations: map[string][]*game.PendingTownFormation{"p0": pending}}
							power := game.NewPowerSystem(bowls[0], bowls[1], bowls[2])
							player := &game.Player{Keys: keys, CultPositions: map[game.CultTrack]int{game.CultFire: before}, Resources: &game.ResourcePool{Power: power}}
							advanced, err := cults.AdvancePlayer("p0", game.CultFire, spaces, player, gs)
							if err != nil {
								t.Fatal(err)
							}
							fmt.Fprintln(&input, before, rival, spaces, keys, credit, bowls[0], bowls[1], bowls[2])
							fmt.Fprintln(&want, advanced, cults.GetPosition("p0", game.CultFire), player.Keys, power.Bowl1, power.Bowl2, power.Bowl3)
						}
					}
				}
			}
		}
	}
	cmd := exec.Command(path, "cult")
	cmd.Stdin = strings.NewReader(input.String())
	actual, err := cmd.Output()
	if err != nil {
		t.Fatal(err)
	}
	wantRows := strings.Split(want.String(), "\n")
	gotRows := strings.Split(string(actual), "\n")
	if len(wantRows) != len(gotRows) {
		t.Fatalf("expected %d rows, got %d", len(wantRows), len(gotRows))
	}
	cases := strings.Split(input.String(), "\n")
	for i, row := range wantRows {
		if row != gotRows[i] {
			t.Fatalf("case %s: expected %s, got %s", cases[i], row, gotRows[i])
		}
	}
}

func TestRustBoardGeometryMatchesReference(t *testing.T) {
	path := filepath.Join(os.Getenv("TEST_SRCDIR"), os.Getenv("TEST_WORKSPACE"), "rust_engine", "search_parity_fixture")
	position, err := az.NewBaseGame(734, models.FactionWitches, models.FactionEngineers)
	if err != nil {
		t.Fatal(err)
	}
	m := position.StateClone().Map
	var land, river, all []board.Hex
	for hex, tile := range m.Hexes {
		all = append(all, hex)
		if tile.Terrain == models.TerrainRiver || m.RiverHexes[hex] {
			river = append(river, hex)
		} else {
			land = append(land, hex)
		}
	}
	sort.Slice(land, func(i, j int) bool {
		if land[i].Q != land[j].Q {
			return land[i].Q < land[j].Q
		}
		return land[i].R < land[j].R
	})
	place := func() bool {
		for _, a := range land {
			for _, b := range land {
				if m.BuildBridge(a, b, "p0") == nil {
					return true
				}
			}
		}
		return false
	}
	if !place() {
		t.Fatal("base map must have a legal bridge")
	}
	var input, want strings.Builder
	for _, group := range [][]board.Hex{river, land} {
		fmt.Fprintln(&input, len(group))
		for _, hex := range group {
			fmt.Fprintln(&input, hex.Q, hex.R)
		}
	}
	fmt.Fprintln(&input, len(m.Bridges))
	for bridge := range m.Bridges {
		fmt.Fprintln(&input, bridge.H1.Q, bridge.H1.R, bridge.H2.Q, bridge.H2.R)
	}
	fmt.Fprintln(&input, len(all)*len(all))
	for _, a := range all {
		for _, b := range all {
			fmt.Fprintln(&input, a.Q, a.R, b.Q, b.R)
			fmt.Fprint(&want, m.IsDirectlyAdjacent(a, b), " ", m.ValidateBridgePlacement(a, b) == nil)
			for limit := 0; limit <= 5; limit++ {
				fmt.Fprint(&want, " ", m.IsIndirectlyAdjacent(a, b, limit))
			}
			fmt.Fprintln(&want)
		}
	}
	for from := models.TerrainPlains; from <= models.TerrainRiver; from++ {
		for to := models.TerrainPlains; to <= models.TerrainRiver; to++ {
			for home := models.TerrainPlains; home <= models.TerrainRiver; home++ {
				for requested := 0; requested <= 7; requested++ {
					steps, err := board.TerraformSteps(from, to, home, requested)
					if err != nil {
						steps = -1
					}
					fmt.Fprintln(&input, int(from), int(to), int(home), requested)
					fmt.Fprintln(&want, steps)
				}
			}
		}
	}
	cmd := exec.Command(path, "board")
	cmd.Stdin = strings.NewReader(input.String())
	var stderr bytes.Buffer
	cmd.Stderr = &stderr
	actual, err := cmd.Output()
	if err != nil {
		t.Fatalf("%v: %s", err, stderr.String())
	}
	wantRows := strings.Split(want.String(), "\n")
	gotRows := strings.Split(string(actual), "\n")
	if len(wantRows) != len(gotRows) {
		t.Fatalf("expected %d rows, got %d", len(wantRows), len(gotRows))
	}
	for i, row := range wantRows {
		if row != gotRows[i] {
			t.Fatalf("case %d: expected %s, got %s", i, row, gotRows[i])
		}
	}
}

type parityFixture struct {
	rows map[az.Hash128]string
}

func TestRustFinalScoreMatchesNaturallyCompletedGames(t *testing.T) {
	path := filepath.Join(os.Getenv("TEST_SRCDIR"), os.Getenv("TEST_WORKSPACE"), "rust_engine", "search_parity_fixture")
	matchups := [][2]models.FactionType{
		{models.FactionNomads, models.FactionGiants},
		{models.FactionFakirs, models.FactionDwarves},
		{models.FactionAlchemists, models.FactionMermaids},
	}
	for i, matchup := range matchups {
		seed := int64(734 + i)
		position, err := az.NewBaseGame(seed, matchup[0], matchup[1])
		if err != nil {
			t.Fatal(err)
		}
		rng := rand.New(rand.NewSource(912 + seed))
		for ply := 0; !position.IsTerminal() && ply < 1024; ply++ {
			actions := position.LegalActions()
			if len(actions) == 0 {
				t.Fatalf("no legal actions at ply %d", ply)
			}
			if err := position.Apply(actions[rng.Intn(len(actions))]); err != nil {
				t.Fatal(err)
			}
		}
		if !position.IsTerminal() {
			t.Fatal("expected a completed game")
		}
		compareFinalScore(t, path, position.StateClone())
	}
}

func compareFinalScore(t *testing.T, path string, state *game.GameState) {
	t.Helper()
	scores := state.CalculateFinalScoring()
	var rivers []board.Hex
	structures := map[string][]board.Hex{}
	for hex, tile := range state.Map.Hexes {
		if state.Map.RiverHexes[hex] || tile.Terrain == models.TerrainRiver {
			rivers = append(rivers, hex)
		}
		if tile.Building != nil {
			structures[tile.Building.PlayerID] = append(structures[tile.Building.PlayerID], hex)
		}
	}
	var input, want strings.Builder
	fmt.Fprintln(&input, len(rivers))
	for _, hex := range rivers {
		fmt.Fprintln(&input, hex.Q, hex.R)
	}
	fmt.Fprintln(&input, len(state.Map.Bridges))
	for bridge := range state.Map.Bridges {
		fmt.Fprintln(&input, bridge.H1.Q, bridge.H1.R, bridge.H2.Q, bridge.H2.R)
	}
	for _, id := range []string{"p0", "p1"} {
		player, score := state.GetPlayer(id), scores[id]
		faction := player.Faction.GetType()
		if fakirs, ok := player.Faction.(interface{ GetFlightRange() int }); ok {
			fmt.Fprintln(&input, "f", fakirs.GetFlightRange())
		} else if faction == models.FactionDwarves {
			fmt.Fprintln(&input, "d")
		} else {
			fmt.Fprintln(&input, "s", player.ShippingLevel)
		}
		r := player.Resources
		alchemist := 0
		if faction == models.FactionAlchemists {
			alchemist = 1
		}
		fmt.Fprintln(&input, score.BaseVP, r.Coins, r.Workers, r.Priests, r.Power.Bowl2, r.Power.Bowl3, alchemist)
		for _, track := range []game.CultTrack{game.CultFire, game.CultWater, game.CultEarth, game.CultAir} {
			fmt.Fprintln(&input, state.CultTracks.GetPosition(id, track))
		}
		fmt.Fprintln(&input, len(structures[id]))
		for _, hex := range structures[id] {
			fmt.Fprintln(&input, hex.Q, hex.R)
		}
		fmt.Fprintln(&want, score.LargestAreaSize, score.AreaVP, score.CultVP, score.TotalResourceValue, score.ResourceVP, score.TotalVP)
	}
	cmd := exec.Command(path, "score")
	cmd.Stdin = strings.NewReader(input.String())
	actual, err := cmd.CombinedOutput()
	if err != nil || string(actual) != want.String() {
		t.Fatalf("scoring mismatch: %v\nRust:\n%sGo:\n%s", err, actual, want.String())
	}
}

func (f parityFixture) Evaluate(_ context.Context, batch []az.EvaluationRequest) ([]az.EvaluationResult, error) {
	results := make([]az.EvaluationResult, len(batch))
	for i, request := range batch {
		position := request.Position
		hash := position.CanonicalHash()
		value := float32(int(hash[0])%11-5) / 8
		logits := make([]float32, len(request.Actions))
		var row strings.Builder
		owner := 0
		if position.DecisionPlayer() == "p1" {
			owner = 1
		}
		fmt.Fprintf(&row, "%s %d p %g %d\n", hash, owner, value, len(request.Actions))
		for a, action := range request.Actions {
			child := position.Clone()
			if err := child.Apply(action); err != nil {
				return nil, err
			}
			childHash := child.CanonicalHash()
			logits[a] = float32(a%5) / 4
			fmt.Fprintf(&row, "%x %s %g\n", action.Key(), childHash, logits[a])
			if child.IsTerminal() {
				kind := map[float32]string{-1: "l", 0: "d", 1: "w"}[child.Outcome("p0")]
				f.rows[childHash] = fmt.Sprintf("%s 0 %s 0 0\n", childHash, kind)
			}
		}
		f.rows[hash] = row.String()
		results[i] = az.EvaluationResult{PolicyLogits: logits, Value: value}
	}
	return results, nil
}

func TestRustSearchMatchesReferenceOnTerraMysticaGraph(t *testing.T) {
	path := filepath.Join(os.Getenv("TEST_SRCDIR"), os.Getenv("TEST_WORKSPACE"), "rust_engine", "search_parity_fixture")
	position, err := az.NewBaseGame(734, models.FactionNomads, models.FactionGiants)
	if err != nil {
		t.Fatal(err)
	}
	for _, ply := range []int{0, 1, 2, 3, 4, 5, 6, 7} {
		if ply == 0 || ply == 2 || ply == 4 || ply == 7 {
			t.Run(fmt.Sprintf("ply_%d", ply), func(t *testing.T) {
				for _, budget := range []int{0, 8, 32} {
					compareSearch(t, path, position, budget, int64(1107+ply))
				}
			})
		}
		if err := position.Apply(position.LegalActions()[0]); err != nil {
			t.Fatal(err)
		}
	}
}

func compareSearch(t *testing.T, fixturePath string, position az.Position, budget int, seed int64) {
	t.Helper()
	fixture := parityFixture{rows: make(map[az.Hash128]string)}
	search, err := az.NewMCTS(fixture, az.SearchConfig{Simulations: budget, CPUCT: 1.5, Seed: seed})
	if err != nil {
		t.Fatal(err)
	}
	want, err := search.Search(context.Background(), position)
	if err != nil {
		t.Fatal(err)
	}
	policy, err := want.VisitPolicy(0)
	if err != nil {
		t.Fatal(err)
	}
	var input bytes.Buffer
	fmt.Fprintf(&input, "%d %d %s\n", budget, seed, position.CanonicalHash())
	for _, row := range fixture.rows {
		input.WriteString(row)
	}
	cmd := exec.Command(fixturePath)
	cmd.Stdin = &input
	output, err := cmd.CombinedOutput()
	if err != nil {
		t.Fatalf("Rust fixture failed at budget %d: %v\n%s", budget, err, output)
	}
	lines := strings.Split(strings.TrimSpace(string(output)), "\n")
	var rootValue float32
	if _, err := fmt.Sscan(lines[0], &rootValue); err != nil || rootValue != want.RootValue || len(lines) != len(want.Actions)+1 {
		t.Fatalf("root mismatch at budget %d: %v", budget, lines)
	}
	for i, line := range lines[1:] {
		var action string
		var visits int
		var prior, q, selected float32
		if _, err := fmt.Sscan(line, &action, &visits, &prior, &q, &selected); err != nil {
			t.Fatal(err)
		}
		if action != fmt.Sprintf("%x", want.Actions[i].Key()) || visits != want.Visits[i] || selected != policy[i] ||
			math.Abs(float64(prior-want.Priors[i])) > 1e-7 || math.Abs(float64(q-want.QValues[i])) > 1e-7 {
			t.Fatalf("budget %d action %d: Rust %q, Go %s %d %g %g %g", budget, i, line, want.Actions[i].Key(), want.Visits[i], want.Priors[i], want.QValues[i], policy[i])
		}
	}
}
