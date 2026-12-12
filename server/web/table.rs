use super::{now, Result};
use crate::actions::{byte, hex};
use serde_json::{json, Value};
use sessions::clock::Timers;
use sessions::{lobby::Table, play::Session};
use std::collections::HashSet;
use tm_core::{
    auction::{Auction, Mode},
    economy::{Building, DevelopmentTrack},
    game::{Game, RewardAction},
    maps::Layout,
    random::Random,
    rounds::{Schedule, ScoringTile, TurnOrder},
    setup::{self, Faction, Setup},
};

pub trait Match: Send {
    fn apply(&mut self, player: &str, p: &Value) -> Result<(u64, bool)>;
    fn snapshot(&self) -> Value;
    fn configure(&mut self, p: &Value) -> Result<()>;
    fn convert(&mut self, player: &str, p: &Value) -> Result<()>;
}

pub fn start(
    table: &Table,
    shuffle: bool,
    seed: u64,
    mode: Option<Mode>,
    timer: Option<(i64, i64)>,
) -> Result<Box<dyn Match>> {
    if table.players.len() != table.options.max_players
        || table
            .players
            .iter()
            .enumerate()
            .any(|(i, name)| name.trim().is_empty() || table.players[..i].contains(name))
    {
        return Err("expected a full roster of distinct players");
    }
    match table.players.len() {
        2 => Ok(Box::new(Live::<2>::new(table, shuffle, seed, mode, timer))),
        3 => Ok(Box::new(Live::<3>::new(table, shuffle, seed, mode, timer))),
        4 => Ok(Box::new(Live::<4>::new(table, shuffle, seed, mode, timer))),
        5 => Ok(Box::new(Live::<5>::new(table, shuffle, seed, mode, timer))),
        _ => Err("unsupported seat count"),
    }
}

enum Stage<const N: usize> {
    Select,
    Auction(Auction<N>),
    Setup(Setup<usize, N>),
    Play(Box<Session<N>>),
}

struct Live<const N: usize> {
    id: String,
    players: Vec<String>,
    map_id: &'static str,
    layout: Layout,
    fan: bool,
    ice: bool,
    scoring: String,
    final_tile: &'static str,
    factions: Vec<Faction>,
    cards: Vec<u8>,
    policy: TurnOrder,
    schedule: Schedule,
    mode: Option<Mode>,
    stage: Stage<N>,
    clock: Option<Timers<N>>,
    timer: Option<(i64, i64)>,
    clock_seats: [usize; N],
    revision: u64,
    seen: HashSet<String>,
    options: [Value; N],
}

fn faction(v: &Value) -> Result<Faction> {
    let name = v
        .as_str()
        .ok_or("missing faction")?
        .replace([' ', '_', '-'], "");
    Faction::PLAYABLE
        .into_iter()
        .find(|f| format!("{f:?}").eq_ignore_ascii_case(&name))
        .ok_or("unsupported faction")
}

impl<const N: usize> Live<N> {
    fn new(
        table: &Table,
        shuffle: bool,
        seed: u64,
        mode: Option<Mode>,
        timer: Option<(i64, i64)>,
    ) -> Self {
        let mut players = table.players.clone();
        let mut rng = Random(seed);
        if shuffle {
            for i in 0..N {
                players.swap(i, i + rng.index(N - i));
            }
        }
        let mut cards: Vec<_> = (0..10).collect();
        for i in 0..N + 3 {
            cards.swap(i, i + rng.index(10 - i));
        }
        cards.truncate(N + 3);
        let mut live = Self {
            timer,
            clock: timer.and_then(|(t, inc)| Timers::new(t, inc)),
            clock_seats: std::array::from_fn(|i| i),
            id: table.id.to_string(),
            players,
            map_id: table.options.board.id(),
            layout: table.options.board.layout(),
            fan: table.options.fan_factions,
            ice: table.options.fire_ice_factions,
            scoring: table.options.fire_ice_scoring.clone(),
            final_tile: if table.options.fire_ice_scoring == "on"
                || (table.options.fire_ice_scoring == "random" && rng.index(2) == 1)
            {
                ["stronghold_sanctuary", "edge", "cluster", "distance"][rng.index(4)]
            } else {
                ""
            },
            factions: vec![],
            cards,
            policy: TurnOrder::PassOrder,
            schedule: Schedule::multiplayer(&mut rng),
            mode,
            stage: mode.map_or(Stage::Select, |m| {
                Stage::Auction(Auction::new(m).expect("supported number of seats"))
            }),
            revision: 0,
            seen: HashSet::new(),
            options: std::array::from_fn(
                |_| json!({"confirmActions":true,"autoConvertOnPass":false,"autoLeechMode":"off","showIncomePreview":false}),
            ),
        };
        live.sync_clock();
        live
    }

    fn pending(&self, state: &mut Value, s: &Session<N>) {
        use RewardAction::*;
        let Some(i) = s.decision() else { return };
        let name = &self.players[i];
        let g = s.state();
        let mut rewards = g.reward_choices();
        if g.pending_towns().is_empty() {
            // A Mermaid river town is optional and must not block play.
            let rivers: std::collections::BTreeSet<_> = rewards
                .iter()
                .filter_map(|a| match a {
                    Town { at, .. } => Some(*at),
                    _ => None,
                })
                .collect();
            if !rivers.is_empty() && g.rounds().owner() == Some(i) && g.decision_owner() == Some(i)
            {
                let choices = rivers
                    .iter()
                    .map(|h| json!({"Q":h.0,"R":h.1}))
                    .collect::<Vec<_>>();
                state["pendingTownFormations"][name] = json!([{"CanBeDelayed":true,"PlayerID":name,"Hexes":choices,"SkippedRiverHex":if choices.len()==1{choices.first()}else{None}}]);
            }
            rewards.retain(|a| !matches!(a, Town { .. }));
        }
        let mut d = json!({"playerId":name});
        let variants = g.variant_choices();
        let pending = variants.first().map(|v| v.kind);
        let kind = match rewards.first() {
            None if pending == Some("chooseCult") => {
                if self.factions[i] == Faction::Djinni {
                    "djinni_start_cult_choice"
                } else {
                    d["stepsRemaining"] = json!(g.pending_cult_steps(i));
                    "goblins_cult_steps"
                }
            }
            None if pending == Some("takePriest") => {
                d["priestsRemaining"] = json!(g.pending_priests(i));
                d["coins"] = json!(g.wallet(i).resources.coins);
                d["canTakePriest"] = json!(variants.iter().any(|v| v.kind == "takePriest"));
                d["terrainOptions"]=json!((0..7).map(|t|json!({"terrain":t,"unlocked":g.unlocked(i,t),"cost":g.unlock_cost(i,t),"affordable":variants.iter().any(|a|a.kind=="unlockTerrain"&&a.value==t)})).collect::<Vec<_>>());
                d["availableTerrains"] = json!(variants
                    .iter()
                    .filter(|v| v.kind == "unlockTerrain")
                    .map(|v| v.value)
                    .collect::<Vec<_>>());
                "riverwalkers_priest_choice"
            }
            None if pending == Some("wispsDwelling") => "wisps_stronghold_dwelling",
            None if matches!(pending, Some("wispsSpade" | "skipWisps")) => "spade_followup",
            None if pending == Some("depositTreasury") => {
                let [coins, workers, priests] = g.pending_deposit(i);
                d["availableCoins"] = json!(coins);
                d["availableWorkers"] = json!(workers);
                d["availablePriests"] = json!(priests);
                "treasurers_deposit"
            }
            None if pending == Some("archivistBonus") => {
                d["returnedCards"] = json!(g
                    .rounds()
                    .available()
                    .keys()
                    .filter(|&&id| !variants
                        .iter()
                        .any(|a| a.kind == "archivistBonus" && a.value == id))
                    .collect::<Vec<_>>());
                "archivists_bonus_card"
            }
            Some(Leech(_)) => {
                let offer = g.leech_offer().unwrap();
                let amount = offer.maximum(g.wallet(i));
                d["offers"] = json!([{"Amount":amount,"FromPlayerID":self.players[offer.from],"VPCost":amount.saturating_sub(1),"sourceHex":{"Q":offer.source.0,"R":offer.source.1},"eventId":self.revision}]);
                state["pendingLeechOffers"][name] = d["offers"].clone();
                "leech_offer"
            }
            Some(Favor(_)) => {
                d["count"] = json!(g.pending_favors());
                state["pendingFavorTileSelection"] = d.clone();
                "favor_tile_selection"
            }
            Some(Town { .. }) => {
                state["pendingTownFormations"][name]=json!(g.town_members().map(|hs|json!({"PlayerID":name,"CanBeDelayed":false,"Hexes":hs.iter().map(|h|json!({"Q":h.0,"R":h.1})).collect::<Vec<_>>()})).collect::<Vec<_>>());
                "town_tile_selection"
            }
            Some(TownCultTop(mask)) => {
                let all =
                    rewards.iter().fold(
                        0,
                        |acc, r| if let TownCultTop(m) = r { acc | m } else { acc },
                    );
                d["candidateTracks"] =
                    json!((0..4).filter(|k| all & (1 << k) != 0).collect::<Vec<_>>());
                d["maxSelections"] = json!(mask.count_ones());
                d["advanceAmount"] = json!(1);
                state["pendingTownCultTopChoice"] = d.clone();
                "town_cult_top_choice"
            }
            Some(Ordination(_)) => {
                state["pendingDarklingsPriestOrdination"] = d.clone();
                "darklings_ordination"
            }
            Some(Cultists(_)) => {
                state["pendingCultistsCultSelection"] = d.clone();
                "cultists_cult_choice"
            }
            Some(HalflingSpade { .. } | HalflingDwelling(_) | HalflingSkip) => {
                d["spadesRemaining"] = json!(g.halfling_spades());
                state["pendingHalflingsSpades"] = d.clone();
                "halflings_spades"
            }
            Some(CultSpade { .. }) => {
                if let tm_core::rounds::Phase::CultSpades { remaining, .. } = g.rounds().phase() {
                    d["spadesRemaining"] = json!(remaining[i]);
                    state["pendingCultRewardSpades"][name] = json!(remaining[i]);
                }
                "cult_reward_spade"
            }
            None if s.confirmation().is_some() && !g.after_main_action() => "turn_confirmation",
            None if g.after_main_action() => {
                state["pendingFreeActionsPlayerId"] = json!(name);
                "post_action_free_actions"
            }
            None => return,
        };
        d["type"] = json!(kind);
        state["pendingDecision"] = d;
    }

    fn sync_clock(&mut self) {
        if self.clock.is_none() {
            return;
        }
        let seats = match &self.stage {
            Stage::Auction(a) => a.pending(),
            _ => self.owner().into_iter().collect(),
        };
        let active: Vec<_> = seats.into_iter().map(|s| self.clock_seats[s]).collect();
        if let Some(clock) = &mut self.clock {
            clock.sync(&active, now());
        }
    }

    fn clock_snapshot(&self) -> Value {
        let (Some((initial, inc)), Some(clock)) = (self.timer, &self.clock) else {
            return Value::Null;
        };
        let time = now();
        let clocks = clock.snapshot(time);
        let mut players = json!({});
        let mut active = vec![];
        for (seat, name) in self.players.iter().enumerate() {
            let (remaining, running) = clocks[self.clock_seats[seat]];
            players[name] = json!({"remainingMs":remaining,"isActive":running});
            if running {
                active.push(name)
            }
        }
        active.sort();
        json!({"serverNowMs":time,"initialTimeMs":initial,"incrementMs":inc,"players":players,"activePlayerIds":active})
    }

    fn owner(&self) -> Option<usize> {
        match &self.stage {
            Stage::Select => Some(self.factions.len()),
            Stage::Auction(a) => a.pending().first().copied(),
            Stage::Setup(s) => s.owner(),
            Stage::Play(s) => s.decision(),
        }
    }
    fn transition(&mut self, seat: usize, req: &Value) -> Result<()> {
        let kind = req["type"].as_str().ok_or("missing action")?;
        let p = &req["params"];
        let permitted = |v: &Value| {
            faction(v).and_then(|f| {
                if f.allowed(self.fan, self.ice) {
                    Ok(f)
                } else {
                    Err("faction disabled")
                }
            })
        };
        match &mut self.stage {
            Stage::Auction(current) => {
                // A valid final bid can still fail to produce a setup.
                let mut a = current.clone();
                match kind {
                    "auction_nominate" => a.nominate(seat, permitted(&p["faction"])?)?,
                    "auction_bid" => {
                        a.bid(seat, faction(&p["faction"])?, byte(&p["vpReduction"])?)?
                    }
                    "fast_auction_submit_bids" => {
                        let map = p["bids"].as_object().ok_or("missing bids")?;
                        if map.len() != N {
                            return Err("wrong bid count");
                        }
                        let mut bids = [None; N];
                        for (key, v) in map {
                            let f = faction(&json!(key))?;
                            let i = a
                                .nominations()
                                .iter()
                                .position(|&x| x == f)
                                .ok_or("unknown lot")?;
                            if bids[i].replace(byte(v)?).is_some() {
                                return Err("duplicate bid");
                            }
                        }
                        a.submit(seat, bids.map(Option::unwrap))?;
                    }
                    _ => return Err("expected auction action"),
                }
                if a.complete() {
                    let (order, setup) = a.finish_on(&self.cards, self.layout.clone())?;
                    self.clock_seats = order;
                    self.options = order.map(|i| self.options[i].clone());
                    self.players = order.map(|i| self.players[i].clone()).to_vec();
                    self.factions = setup.factions().to_vec();
                    self.stage = Stage::Setup(setup);
                } else {
                    *current = a;
                }
            }
            Stage::Select => {
                if kind != "select_faction" {
                    return Err("select faction first");
                }
                let f = permitted(p.get("faction").unwrap_or(&req["faction"]))?;
                if self.factions.iter().any(|x| x.color() == f.color()) {
                    return Err("color taken");
                }
                if seat + 1 == N {
                    let factions =
                        std::array::from_fn(|i| self.factions.get(i).copied().unwrap_or(f));
                    self.stage = Stage::Setup(Setup::on_map(
                        factions,
                        [20; N],
                        &self.cards,
                        self.layout.clone(),
                    )?);
                }
                self.factions.push(f);
            }
            Stage::Setup(s) => {
                let action = match kind {
                    "setup_dwelling" => setup::Action::Dwelling(hex(&p["hex"])?),
                    "setup_bonus_card" => setup::Action::BonusCard(byte(&p["bonusCard"])?),
                    _ => return Err("expected setup action"),
                };
                let mut next = s.clone();
                next.apply(seat, action)?;
                if next.owner().is_none() {
                    let mut game = Game::with_policy(&next, self.schedule, self.policy.clone())?;
                    game.enable_promo_towns(true);
                    game.set_fire_ice_scoring(self.final_tile)?;
                    self.stage = Stage::Play(Box::new(Session::new(game, [true; N], None, now())));
                } else {
                    *s = next;
                }
            }
            Stage::Play(s) => {
                // A user action and its automatic responses share one revision.
                let mut next = s.clone();
                crate::play::execute(&mut next, &self.options, &self.factions, seat, kind, p)?;
                *s = next;
            }
        }
        Ok(())
    }
}

impl<const N: usize> Match for Live<N> {
    fn convert(&mut self, player: &str, p: &Value) -> Result<()> {
        let seat = self
            .players
            .iter()
            .position(|s| s == player)
            .ok_or("not seated")?;
        let Stage::Play(s) = &mut self.stage else {
            return Err("not playing");
        };
        let sessions::play::Command::Play(tm_core::game::Action::Economic(
            tm_core::game::EconomicAction::Convert(kind, amount),
        )) = crate::actions::command("conversion", p, s.state().home(seat))?
        else {
            return Err("invalid conversion");
        };
        s.convert(seat, kind, amount)?;
        self.revision += 1;
        Ok(())
    }
    fn apply(&mut self, player: &str, p: &Value) -> Result<(u64, bool)> {
        let id = p["actionId"].as_str().unwrap_or_default();
        if !id.is_empty() && self.seen.contains(id) {
            return Ok((self.revision, true));
        }
        if p["expectedRevision"]
            .as_u64()
            .is_some_and(|rev| rev != self.revision)
        {
            return Err("revision mismatch");
        }
        let seat = self
            .players
            .iter()
            .position(|x| x == player)
            .ok_or("not seated")?;
        if p["type"] == "set_player_options" {
            let mut options = self.options.clone();
            crate::play::update_options(&mut options[seat], &p["params"])?;
            if let Stage::Play(s) = &mut self.stage {
                let mut next = s.clone();
                crate::play::automatic(&mut next, &options, &self.factions)?;
                *s = next;
            }
            self.options = options;
        } else {
            if !matches!(self.stage, Stage::Auction(_)) && self.owner() != Some(seat) {
                return Err("wrong player");
            }
            self.transition(seat, p)?;
        }
        debug_assert!((0..N).all(|i| self.clock_seats.contains(&i)));
        debug_assert!(self.owner().is_none_or(|i| i < N));
        self.sync_clock();
        if !id.is_empty() {
            self.seen.insert(id.into());
        }
        self.revision += 1;
        Ok((self.revision, false))
    }
    fn configure(&mut self, p: &Value) -> Result<()> {
        if !matches!(self.stage, Stage::Select | Stage::Auction(_)) {
            return Err("already set up");
        }
        let mut scoring = Vec::new();
        for code in p["scoringTiles"]
            .as_array()
            .ok_or("missing scoring tiles")?
        {
            let i = code
                .as_str()
                .and_then(|s| s.strip_prefix("SCORE"))
                .and_then(|s| s.parse::<usize>().ok())
                .ok_or("invalid scoring tile")?;
            let id = *[255, 7, 8, 0, 5, 1, 2, 6, 3, 4]
                .get(i)
                .ok_or("invalid scoring tile")?;
            scoring.push(
                ScoringTile::PLAYABLE
                    .into_iter()
                    .find(|&x| x as u8 == id)
                    .ok_or("unsupported tile")?,
            );
        }
        let schedule = Schedule::new(scoring.try_into().map_err(|_| "expected six tiles")?)?;
        let mut cards = vec![];
        for code in p["bonusCards"].as_array().ok_or("missing bonus cards")? {
            let card = [
                "BON-P",
                "BON-SHIP",
                "BON-DW",
                "BON-WP",
                "BON-SPD",
                "BON-TP",
                "BON-6C",
                "BON-4C",
                "BON-BB",
                "BON-SHIP-VP",
            ]
            .iter()
            .position(|&s| code == s)
            .ok_or("invalid bonus card")? as u8;
            if cards.contains(&card) {
                return Err("duplicate card");
            }
            cards.push(card);
        }
        if cards.len() != N + 3 {
            return Err("wrong number of bonus cards");
        }
        self.policy = match p["turnOrderPolicy"].as_str() {
            None | Some("" | "pass_order") => TurnOrder::PassOrder,
            Some("cyclic_from_first_passer") => TurnOrder::CyclicFromFirstPasser,
            _ => return Err("invalid turn order policy"),
        };
        self.cards = cards;
        self.schedule = schedule;
        self.revision += 1;
        Ok(())
    }
    fn snapshot(&self) -> Value {
        let game = match &self.stage {
            Stage::Play(s) => Some(s.state()),
            _ => None,
        };
        let setup = match &self.stage {
            Stage::Setup(s) => Some(s),
            _ => None,
        };
        let phase = match &self.stage {
            Stage::Select | Stage::Auction(_) => 1,
            Stage::Setup(_) => 0,
            Stage::Play(s) => {
                if s.state().scores().is_some() {
                    5
                } else {
                    3
                }
            }
        };
        let order: Vec<_> = game.map_or_else(|| (0..N).collect(), |g| g.rounds().order().to_vec());
        let mut players = json!({});
        for (i, name) in self.players.iter().enumerate() {
            let f = self.factions.get(i).copied();
            let mut player = json!({"options":self.options[i],"resources":{"coins":0,"workers":0,"priests":0,"power":{"powerI":0,"powerII":0,"powerIII":0}},"cults":{"0":0,"1":0,"2":0,"3":0},"townTiles":[],"keys":0,"specialActionsUsed":{},"victoryPoints":20,"id":name,"name":name,"faction":f.map_or(0,|f|f as u8)});
            if let Some(f) = f {
                let initial = f.starting_player();
                let r = game.map_or(initial.resources, |g| g.wallet(i).resources);
                player["resources"] = json!({"coins":r.coins,"workers":r.workers,"priests":r.priests,"power":{"powerI":r.power.one,"powerII":r.power.two,"powerIII":r.power.three}});
                player["victoryPoints"] = json!(game.map_or_else(
                    || setup.map_or(20, |s| i32::from(s.starting_points()[i])),
                    |g| g.wallet(i).points
                ));
                player["hasPassed"] = json!(game.is_some_and(|g| g.rounds().passed().contains(&i)));
                player["shipping"] = json!(
                    game.map_or(initial.shipping, |g| g.level(i, DevelopmentTrack::Shipping))
                );
                player["digging"] =
                    json!(game.map_or(0, |g| g.level(i, DevelopmentTrack::Digging)));
                let levels = game.map_or(initial.cult, |g| g.cult_positions(i));
                player["cults"] = json!({"0":levels[0],"1":levels[1],"2":levels[2],"3":levels[3]});
            }
            if let Some(t) = game
                .and_then(|g| g.starting_terrain(i))
                .or_else(|| setup?.starting_terrain(i))
            {
                player["startingTerrain"] = json!(t);
            }
            if let Some(g) = game {
                match f {
                    Some(Faction::Treasurers) => {
                        let [coins, workers, priests] = g.treasury(i);
                        player["treasuryCoins"] = json!(coins);
                        player["treasuryWorkers"] = json!(workers);
                        player["treasuryPriests"] = json!(priests);
                    }
                    Some(Faction::Djinni) => {
                        player["djinniLampTokens"] = json!(g.variant_tokens(i))
                    }
                    Some(Faction::Goblins) => {
                        player["goblinTreasureTokens"] = json!(g.variant_tokens(i))
                    }
                    Some(Faction::Riverwalkers) => {
                        for t in 0..7 {
                            player["unlockedTerrains"][t.to_string()] = json!(g.unlocked(i, t));
                        }
                    }
                    Some(Faction::ChashDallah) => {
                        player["chashIncomeTrackLevel"] = json!(g.chash_level())
                    }
                    _ => (),
                }
                player["keys"] = json!(g.key_balance(i));
                player["townTiles"] = json!(g
                    .town_tiles()
                    .values()
                    .filter_map(|&(p, t)| (i == p).then_some(t as u8))
                    .collect::<Vec<_>>());
                for k in 0..16 {
                    if g.used_special_mask(i) & (1 << k) != 0 {
                        player["specialActionsUsed"][k.to_string()] = json!(true);
                    }
                }
            }
            players[name] = player;
        }
        let mut hexes = json!({});
        for (&h, &terrain) in game.map_or_else(
            || setup.map_or(self.layout.terrain(), |s| s.terrain()),
            |g| g.terrain(),
        ) {
            let mut entry = json!({"coord":{"q":h.0,"r":h.1},"terrain":terrain});
            if let Some(label) = self.layout.display(h) {
                entry["displayCoord"] = json!(label);
            }
            let structure = game.and_then(|g| g.structure(h)).or_else(|| {
                setup?.buildings().get(&h).map(|&seat| {
                    (
                        seat,
                        if self.factions[seat] == Faction::Atlanteans {
                            Building::Stronghold
                        } else {
                            Building::Dwelling
                        },
                    )
                })
            });
            if let Some((i, b)) = structure {
                entry["building"] = json!({"ownerPlayerId":self.players[i],"type":b as u8,"faction":self.factions[i] as u8});
            }
            if let Some(&(seat, tile)) = game.and_then(|g| g.town_tiles().get(&h)) {
                entry["hasTownTile"] = json!(true);
                entry["townTileType"] = json!(tile as u8);
                entry["townTileOwnerPlayerId"] = json!(self.players[seat]);
            }
            if game.is_some_and(|g| g.board_tokens().contains(&h)) {
                if let Some(i) = self
                    .factions
                    .iter()
                    .position(|&f| f == Faction::ChildrenOfTheWyrm)
                {
                    entry["powerTokenOwnerPlayerId"] = json!(self.players[i]);
                }
            }
            hexes[format!("{},{}", h.0, h.1)] = entry;
        }
        let mut available = json!({});
        if let Some(g) = game {
            available = json!(g.rounds().available())
        } else {
            for card in setup.map_or_else(|| self.cards.clone(), |s| s.available_cards().collect())
            {
                available[card.to_string()] = json!(0);
            }
        }
        // The free-action window belongs to the previous actor while the
        // turn marker already points at the next unpassed seat.
        let mut turn = self
            .owner()
            .and_then(|p| order.iter().position(|&i| i == p))
            .unwrap_or(0);
        if let Some(g) = game {
            if g.after_main_action() {
                turn = (1..=N)
                    .map(|offset| (turn + offset) % N)
                    .find(|&idx| !g.rounds().passed().contains(&order[idx]))
                    .unwrap_or(turn);
            } else {
                turn = g
                    .rounds()
                    .owner()
                    .and_then(|p| order.iter().position(|&i| i == p))
                    .unwrap_or(turn);
            }
        }
        let mut state = json!({"id":self.id,"mapId":self.map_id,"revision":self.revision,"phase":phase,"players":players,
            "map":{"id":self.map_id,"hexes":hexes,"bridges":[]},"turnOrder":order.iter().map(|&i|&self.players[i]).collect::<Vec<_>>(),
            "currentTurn":turn,
            "round":{"round":game.map_or(0,|g|g.rounds().round())},"finished":phase==5,"setupMode":"snellman","bonusCards":{"available":available}});
        let mode = match self.mode {
            Some(Mode::Regular) => "auction",
            Some(Mode::Fast) => "fast_auction",
            None => "snellman",
        };
        state["enableFireIceFactions"] = json!(self.ice);
        state["enableFanFactions"] = json!(self.fan);
        state["fireIceFinalScoringTile"] = json!(self.final_tile);
        state["fireIceFinalScoringSetting"] = json!(self.scoring);
        state["setupMode"] = json!(mode);
        state["started"] = json!(phase != 0);
        state["turnOrderPolicy"] = json!(if self.policy == TurnOrder::PassOrder {
            "pass_order"
        } else {
            "cyclic_from_first_passer"
        });
        state["passOrder"] = json!(game.map_or(vec![], |g| g
            .rounds()
            .passed()
            .iter()
            .map(|&i| &self.players[i])
            .collect::<Vec<_>>()));
        state["scoringTiles"] =
            json!({"tiles":self.schedule.tiles().map(tile_json),"priestsSent":{}});
        state["powerActions"] = json!({"UsedActions":{}});
        let mut favor = [3u8; 12];
        favor[..4].fill(1);
        let mut town = [2u8, 2, 2, 2, 2, 2, 1, 1];
        let mut owned = json!({});
        if let Some(g) = game {
            for (seat, name) in self.players.iter().enumerate() {
                let mut tiles = vec![];
                for (idx, has) in g.favors(seat).iter().enumerate() {
                    if *has {
                        favor[idx] = favor[idx].saturating_sub(1);
                        tiles.push(idx);
                    }
                }
                owned[name] = json!(tiles);
            }
            for &(_, tile) in g.town_tiles().values() {
                let count = &mut town[tile as usize];
                *count = count.saturating_sub(1);
            }
            for k in 0..6 {
                if g.used_power_mask() & (1 << k) != 0 {
                    state["powerActions"]["UsedActions"][k.to_string()] = json!(true);
                }
            }
            state["map"]["bridges"]=json!(g.bridges().iter().map(|&((a,b),p)|json!({"ownerPlayerId":self.players[p],"faction":self.factions[p] as u8,"fromCoord":{"q":a.0,"r":a.1},"toCoord":{"q":b.0,"r":b.1}})).collect::<Vec<_>>());
        }
        let counts = |data: &[u8]| {
            data.iter()
                .enumerate()
                .map(|(i, &count)| (i.to_string(), json!(count)))
                .collect::<serde_json::Map<_, _>>()
        };
        state["favorTiles"] = json!({"available":counts(&favor),"playerTiles":owned});
        state["townTiles"] = json!({"available":counts(&town)});
        state["cultTracks"] = json!({"playerPositions":{},"position10Occupied":{},"priestsOnTrack":{},"priestsOnActionSpaces":{}});
        for name in &self.players {
            let pos = state["players"][name]["cults"].clone();
            if let Some(g) = game {
                let i = self.players.iter().position(|n| n == name).unwrap();
                let sent = g.rounds().priests_sent(i);
                if sent > 0 {
                    state["scoringTiles"]["priestsSent"][name] = json!(sent);
                }
                if let Some(c) = g.rounds().extra_card(i) {
                    state["bonusCards"]["playerExtraCards"][name] = json!(c.id());
                }
                let income = g.income_preview(i);
                state["nextRoundIncome"][name] = json!({"coins":income.coins,"power":income.power,"priests":income.priests,"workers":income.workers,"spades":0});
                for (track, [two, three]) in g.cult_priest_counts(i).into_iter().enumerate() {
                    let key = track.to_string();
                    if pos[&key] == 10 {
                        state["cultTracks"]["position10Occupied"][&key] = json!(name);
                    }
                    state["cultTracks"]["priestsOnActionSpaces"][name][&key] = json!(two + three);
                    for (spaces, count) in [("2", two), ("3", three)] {
                        let slot = &mut state["cultTracks"]["priestsOnTrack"][&key][spaces];
                        if slot.is_null() {
                            *slot = json!([]);
                        }
                        for _ in 0..count {
                            slot.as_array_mut().unwrap().push(json!(name));
                        }
                    }
                }
            }
            state["cultTracks"]["playerPositions"][name] = pos;
        }
        state["turnTimer"] = self.clock_snapshot();
        let mut held = json!({});
        let mut has = json!({});
        for (i, name) in self.players.iter().enumerate() {
            if let Some(card) = game
                .map(|g| g.rounds().card(i).id())
                .or_else(|| setup?.held_cards()[i])
            {
                held[name] = json!(card);
                has[name] = json!(true);
            }
        }
        state["bonusCards"]["playerCards"] = held;
        state["bonusCards"]["playerHasCard"] = has;
        if let Stage::Play(s) = &self.stage {
            self.pending(&mut state, s);
            state["pendingTurnConfirmationPlayerId"] = json!(s
                .confirmation()
                .map(|i| self.players[i].as_str())
                .unwrap_or(""));
        }
        if let Stage::Auction(a) = &self.stage {
            let lots: Vec<_> = a.nominations().iter().map(|f| format!("{f:?}")).collect();
            let pending = a.pending();
            let mut bids = json!({});
            let mut holders = json!({});
            let mut seated = json!({});
            let mut submitted = json!({});
            for (i, lot) in lots.iter().enumerate() {
                bids[lot] = json!(0);
                if let Some(w) = a.holders()[i] {
                    bids[lot] = json!(40 - w.starting_vp);
                    holders[lot] = json!(self.players[w.seat]);
                    seated[&self.players[w.seat]] = json!(true);
                }
            }
            if self.mode == Some(Mode::Fast) && lots.len() == N {
                for (i, name) in self.players.iter().enumerate() {
                    if !pending.contains(&i) {
                        submitted[name] = json!(true);
                    }
                }
            }
            let kind = if lots.len() < N {
                "auction_nomination"
            } else if self.mode == Some(Mode::Fast) {
                "fast_auction_bid_matrix"
            } else {
                "auction_bid"
            };
            state["pendingDecision"] = json!({"type":kind,"playerId":self.players[pending[0]],"playerIds":pending.iter().map(|&i|&self.players[i]).collect::<Vec<_>>(),"nominatedFactions":lots});
            state["auctionState"] = json!({"active":true,"mode":mode,"seatOrder":self.players,
                "nominationPhase":lots.len()<N,"nominationsComplete":lots.len(),"nominationOrder":lots,
                "currentBidderIndex":pending[0],"currentBidder":self.players[pending[0]],"currentBids":bids,
                "factionHolders":holders,"playerHasFaction":seated,"fastSubmitted":submitted});
        }
        if let Some(s) = setup {
            state["setupDwellingOrder"] = json!(s
                .dwelling_order()
                .iter()
                .map(|&i| &self.players[i])
                .collect::<Vec<_>>());
            state["setupDwellingIndex"] = json!(s.buildings().len());
            state["setupBonusOrder"] = json!(self.players.iter().rev().collect::<Vec<_>>());
            if s.buildings().len() == s.dwelling_order().len() {
                state["pendingDecision"] =
                    json!({"type":"setup_bonus_card","playerId":self.players[s.owner().unwrap()]});
            }
            state["setupBonusIndex"] = json!(s.held_cards().iter().flatten().count());
            state["setupSubphase"] = json!(if s.buildings().len() == s.dwelling_order().len() {
                "bonus_cards"
            } else {
                "dwellings"
            });
        }
        if let Some(scores) = game.and_then(|g| g.scores()) {
            for (i, score) in scores.iter().enumerate() {
                let name = &self.players[i];
                state["finalScoring"][name] = json!({"playerId":name,"playerName":name,"baseVp":score.total_vp-score.fire_ice_vp-score.area_vp-score.cult_vp-score.resource_vp,"areaVp":score.area_vp,"fireIceVp":score.fire_ice_vp,"fireIceMetricValue":score.fire_ice_metric,"cultVp":score.cult_vp,"resourceVp":score.resource_vp,"totalVp":score.total_vp,"largestAreaSize":score.largest_area,"totalResourceValue":score.resource_coins});
                state["players"][&self.players[i]]["victoryPoints"] = json!(score.total_vp);
            }
        }
        state
    }
}

pub fn tile_json(tile: ScoringTile) -> Value {
    let [action, vp, track, threshold, reward, amount] = [
        [0, 2, 1, 4, 0, 1],
        [0, 2, 0, 4, 1, 4],
        [1, 3, 1, 4, 2, 1],
        [1, 3, 3, 4, 2, 1],
        [3, 4, 0, 0, 4, 2],
        [2, 5, 0, 2, 3, 1],
        [2, 5, 3, 2, 3, 1],
        [4, 2, 2, 1, 4, 1],
        [5, 5, 2, 4, 2, 1],
    ][tile as usize];
    json!({"type":tile as u8,"actionType":action,"actionVP":vp,"cultTrack":track,"cultThreshold":threshold,"cultRewardType":reward,"cultRewardAmount":amount})
}
