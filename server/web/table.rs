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
    position::{Move, NativePosition},
    random::Random,
    rounds::{Schedule, ScoringTile, SetupDraw, SetupProfile, TurnOrder},
    setup::{self, Faction, Setup},
    Position,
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

#[derive(Clone)]
enum Stage<const N: usize> {
    Select,
    Auction(Auction<N>),
    Setup(Setup<usize, N>),
    Play(Box<Session<N>>),
}

#[derive(Clone)]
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
    engine_setup: Option<NativePosition>,
    setup_log: Vec<Value>,
    // Display placement only. Replays and engine moves keep canonical town IDs.
    town_locations: std::collections::BTreeMap<tm_core::board::Hex, tm_core::board::Hex>,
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
            engine_setup: None,
            setup_log: vec![],
            town_locations: Default::default(),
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
        // The only legal move can be an economic discard, not a hex reward.
        if let Some((_, count)) = crate::play::cult_spades(g) {
            state["pendingDecision"] = json!({
                "type":"cult_reward_spade", "playerId":name, "spadesRemaining":count,
                "canTransform":rewards.iter().any(|r| matches!(r, CultSpade { .. }))
            });
            state["pendingCultRewardSpades"][name] = json!(count);
            return;
        }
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
        if rewards.iter().any(|r| matches!(r, Town { .. })) {
            state["pendingTownFormations"][name]=json!(g.town_members().map(|hs|json!({"PlayerID":name,"CanBeDelayed":false,"Hexes":hs.iter().map(|h|json!({"Q":h.0,"R":h.1})).collect::<Vec<_>>()})).collect::<Vec<_>>());
        }
        let kind = match rewards
            .iter()
            .find(|r| matches!(r, Favor(_)))
            .or(rewards.first())
        {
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
            Some(Town { .. }) => "town_tile_selection",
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
            None if s.confirmation().is_some() && !g.after_main_action() => "turn_confirmation",
            None if g.after_main_action() => {
                state["pendingFreeActionsPlayerId"] = json!(name);
                "post_action_free_actions"
            }
            Some(CultSpade { .. }) | None => return,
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
            Stage::Setup(_) => {
                let action = match kind {
                    "setup_dwelling" => setup::Action::Dwelling(hex(&p["hex"])?),
                    "setup_bonus_card" => setup::Action::BonusCard(byte(&p["bonusCard"])?),
                    _ => return Err("expected setup action"),
                };
                self.place(seat, action)?;
            }
            Stage::Play(s) => {
                // A user action and its automatic responses share one revision.
                let mut next = s.clone();
                crate::play::execute(&mut next, &self.options, &self.factions, seat, kind, p)?;
                if kind == "select_town_tile" {
                    let chosen = hex(&p["anchorHex"])?;
                    let anchor = s.state().town_anchor(seat, chosen);
                    self.town_locations.insert(anchor, chosen);
                }
                self.town_locations
                    .retain(|h, _| next.state().town_tiles().contains_key(h));
                *s = next;
            }
        }
        Ok(())
    }

    fn place(&mut self, seat: usize, action: setup::Action) -> Result<()> {
        let Stage::Setup(s) = &self.stage else {
            return Err("not in setup");
        };
        let mut next = s.clone();
        next.apply(seat, action)?;
        let stage = if next.owner().is_none() {
            let mut game = Game::with_policy(&next, self.schedule, self.policy.clone())?;
            game.enable_promo_towns(true);
            game.set_fire_ice_scoring(self.final_tile)?;
            Stage::Play(Box::new(Session::new(game, [true; N], None, now())))
        } else {
            Stage::Setup(next)
        };
        if let Some(position) = &mut self.engine_setup {
            position
                .apply(&Move::Setup(action))
                .map_err(|_| "engine setup mismatch")?;
            self.setup_log
                .push(json!({"player":self.players[seat], "round":0,
                "text":crate::history::setup(action,&self.layout)}));
        }
        self.stage = stage;
        Ok(())
    }
}

pub struct Solo {
    live: Live<2>,
    bot: usize,
    previous: Option<Live<2>>,
    legacy_undo: bool,
    sealed: Option<[u8; 2]>,
}

impl Solo {
    pub fn new(id: String, human: &str, name: &str, seed: u64, options: &Value) -> Result<Self> {
        use sessions::lobby::{Board, Options};
        if human.is_empty() || human == name || human.len() > 100 {
            return Err("Choose a different player name.");
        }
        let first = options.get("first").unwrap_or(&Value::Null);
        let players = match first.as_str() {
            Some("human" | "random") => vec![human.into(), name.into()],
            Some("bot") => vec![name.into(), human.into()],
            None if first.is_null() => vec![human.into(), name.into()],
            _ => return Err("Invalid first player."),
        };
        let table = Table {
            id: 0,
            created_ms: now(),
            host: human.into(),
            started: true,
            players,
            options: Options {
                name: "Solo".into(),
                max_players: 2,
                board: Board::BuiltIn(tm_core::maps::Map::Base),
                fan_factions: false,
                fire_ice_factions: false,
                fire_ice_scoring: "off".into(),
            },
        };
        let mut rng = Random(seed);
        let mut live = Live::new(
            &table,
            first.is_null() || first == "random",
            rng.next_u64(),
            None,
            None,
        );
        let bot = usize::from(live.players[0] == human);
        if options["legacyCultSpades"] == true {
            for seat in &mut live.options {
                seat["legacyCultSpades"] = json!(true);
            }
        }
        if options["legacyLeech"] == true {
            live.options[1 - bot]["legacyLeech"] = json!(true);
        } else {
            live.options[1 - bot]["autoLeechMode"] = json!("accept_1");
        }
        let pick = |key: &str| -> Result<Option<Faction>> {
            let v = &options[key];
            if v.is_null() || v == "" {
                return Ok(None);
            }
            let f = faction(v)?;
            if !Faction::ALL.contains(&f) {
                return Err("Solo games require base factions.");
            }
            Ok(Some(f))
        };
        let mut choices = [pick("humanFaction")?, pick("botFaction")?];
        if bot == 0 {
            choices.swap(0, 1);
        }
        let mut random_other = |other: Option<Faction>| {
            let legal: Vec<_> = Faction::ALL
                .into_iter()
                .filter(|f| other.is_none_or(|o| o.home() != f.home()))
                .collect();
            legal[rng.index(legal.len())]
        };
        let a = choices[0].unwrap_or_else(|| random_other(choices[1]));
        let b = choices[1].unwrap_or_else(|| random_other(Some(a)));
        if a.home() == b.home() {
            return Err("Choose factions with different home terrains.");
        }
        let factions = [a, b];
        let draw = SetupDraw::sample_for(rng.next_u64(), SetupProfile::Competitive);
        live.id = id;
        live.factions = factions.to_vec();
        live.cards = draw.cards.to_vec();
        live.schedule = draw.scoring;
        live.stage = Stage::Setup(Setup::multiplayer(factions, [20; 2], &draw.cards)?);
        live.engine_setup = Some(NativePosition::new(factions, draw)?);
        Ok(Self {
            live,
            bot,
            previous: None,
            legacy_undo: options["legacyUndo"] == true,
            sealed: None,
        })
    }

    pub fn initial_position(&self) -> &NativePosition {
        self.live.engine_setup.as_ref().expect("solo setup")
    }

    pub fn open_auction(&mut self, bids: [u8; 2]) -> Result<()> {
        if self.live.revision != 0 || self.sealed.is_some() {
            return Err("auction already started");
        }
        let mut auction = Auction::new(Mode::Fast)?;
        for (i, &f) in self.live.factions.iter().enumerate() {
            auction.nominate(i, f)?;
        }
        auction.submit(self.bot, bids)?;
        self.live.mode = Some(Mode::Fast);
        self.live.stage = Stage::Auction(auction);
        self.sealed = Some(bids);
        Ok(())
    }

    pub fn human(&self) -> &str {
        &self.live.players[1 - self.bot]
    }

    pub fn bot(&self) -> &str {
        &self.live.players[self.bot]
    }

    // Keep random choices random during replay: they consume setup RNG draws.
    pub fn replay_setup(&self, options: &Value) -> Value {
        let mut setup =
            json!({"first":options["first"],"legacyLeech":options["legacyLeech"]==true});
        for (key, seat) in [("humanFaction", 1 - self.bot), ("botFaction", self.bot)] {
            if options[key].is_string() && options[key] != "" {
                setup[key] = json!(format!("{:?}", self.live.factions[seat]));
            }
        }
        setup
    }

    // The decision owner can change for leech without ending a turn.
    // Conversely the same player may act twice when the opponent passed.
    fn in_saved_turn(&self) -> bool {
        use sessions::play::Event;
        use tm_core::game::{Action::Economic, Decision, EconomicAction::*};
        let (Some(Stage::Play(start)), Stage::Play(now)) =
            (self.previous.as_ref().map(|p| &p.stage), &self.live.stage)
        else {
            return false;
        };
        if !matches!(start.state().decision(), Decision::Main(i) if i != self.bot) {
            return false;
        }
        if now.confirmation() == Some(1 - self.bot) {
            return true;
        }
        !now.live_events()[start.live_events().len()..]
            .iter()
            .any(|e| {
                matches!(
                    e,
                    Event::Action {
                        action: Economic(FinishTurn | Pass(_)),
                        ..
                    }
                )
            })
    }

    pub fn snapshot(&self) -> Value {
        let mut state = self.live.snapshot();
        state["started"] = json!(true);
        state["canUndoSolo"] = json!(self.previous.is_some() && state["finished"] != true);
        state["canUndoSoloTurn"] = json!(self.in_saved_turn() && state["finished"] != true);
        let mut rows = self.live.setup_log.clone();
        if let Stage::Play(s) = &self.live.stage {
            crate::history::append(&mut rows, s, &self.live.players, &self.live.layout);
        }
        state["soloHistory"] = Value::Array(rows);
        state
    }

    pub fn apply(&mut self, request: &Value) -> Result<(u64, bool)> {
        let human = self.human().to_owned();
        let kind = request["type"].as_str().unwrap_or_default();
        // Older clients send undo_turn. A bot reply may have committed the
        // multiplayer checkpoint, but solo can still take back the whole move.
        let takeback = kind == "undo_turn"
            && self.previous.is_some()
            && self.live.options[1 - self.bot]["legacyLeech"] != true
            && ((!self.legacy_undo && self.in_saved_turn())
                || matches!(&self.live.stage, Stage::Play(s) if s.confirmation() == Some(1 - self.bot)));
        if kind == "solo_undo" || takeback {
            let id = request["actionId"].as_str().unwrap_or_default();
            if !id.is_empty() && self.live.seen.contains(id) {
                return Ok((self.live.revision, true));
            }
            if request["expectedRevision"]
                .as_u64()
                .is_some_and(|rev| rev != self.live.revision)
            {
                return Err("revision mismatch");
            }
            if matches!(&self.live.stage,Stage::Play(s) if s.state().scores().is_some()) {
                return Err("game finished");
            }
            let mut prev = self.previous.take().ok_or("nothing to undo")?;
            prev.revision = self.live.revision + 1;
            prev.seen = std::mem::take(&mut self.live.seen);
            if !id.is_empty() {
                prev.seen.insert(id.into());
            }
            prev.options = self.live.options.clone();
            self.live = prev;
            return Ok((self.live.revision, false));
        }
        let save = (self.legacy_undo || !self.in_saved_turn())
            && !matches!(
                kind,
                "set_player_options"
                    | "confirm_turn"
                    | "finish_turn"
                    | "undo_turn"
                    | "fast_auction_submit_bids"
            );
        let before = save.then(|| self.live.clone());
        let result = self.live.apply(&human, request)?;
        if result.1 {
            return Ok(result);
        }
        if let Some(bids) = self.sealed.take() {
            if let Stage::Setup(setup) = &self.live.stage {
                self.bot = usize::from(self.live.players[0] == human);
                let points = setup.starting_points();
                let draw = SetupDraw {
                    profile: SetupProfile::Competitive,
                    scoring: self.live.schedule,
                    cards: self
                        .live
                        .cards
                        .as_slice()
                        .try_into()
                        .expect("five solo cards"),
                };
                self.live.engine_setup = Some(NativePosition::with_starting_points(
                    [self.live.factions[0], self.live.factions[1]],
                    draw,
                    points,
                )?);
                for (i, vp) in points.into_iter().enumerate() {
                    self.live.setup_log.push(json!({"player":self.live.players[i],"round":0,
                        "text":format!("Won {:?} at {vp} VP (your bid {}, bot bid {})",
                            self.live.factions[i], request["params"]["bids"][format!("{:?}",self.live.factions[i])], bids[i])}));
                }
            } else {
                self.sealed = Some(bids);
            }
        }
        if save || kind == "undo_turn" {
            self.previous = before;
        }
        Ok(result)
    }

    // Always derive the actor's position from the current session, including
    // automatic actions, interrupts and any truncation due to human undo.
    pub fn position(&self) -> Result<Option<NativePosition>> {
        if self.live.owner() != Some(self.bot) {
            return Ok(None);
        }
        let mut pos = self
            .live
            .engine_setup
            .clone()
            .ok_or("missing engine setup")?;
        if let Stage::Play(s) = &self.live.stage {
            for &event in s.live_events() {
                let sessions::play::Event::Action { seat, action } = event else {
                    return Err("unsupported replay conversion");
                };
                if pos.decision_owner().index() != seat {
                    return Err("engine history mismatch");
                }
                pos.apply(&Move::Play(action))
                    .map_err(|_| "engine replay mismatch")?;
            }
        }
        if pos.decision_owner().index() != self.bot {
            return Err("engine turn mismatch");
        }
        Ok(Some(pos))
    }

    pub fn respond(&mut self, action: Move) -> Result<()> {
        if self.live.owner() != Some(self.bot) {
            return Err("not engine turn");
        }
        match action {
            Move::Setup(a) => self.live.place(self.bot, a)?,
            Move::Play(a) => {
                let Stage::Play(s) = &mut self.live.stage else {
                    return Err("not playing");
                };
                let mut next = s.clone();
                next.set_confirmation(self.bot, false);
                crate::play::run(&mut next, self.bot, sessions::play::Command::Play(a))?;
                crate::play::automatic(&mut next, &self.live.options, &self.live.factions)?;
                *s = next;
            }
        }
        self.live.revision += 1;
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
                player["hasStrongholdAbility"] = json!(game.is_some_and(|g| g.owns_stronghold(i)));
                player["priestCapacity"] = json!(game.map(|g| g.priest_capacity(i)));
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
        let displayed_towns: std::collections::BTreeMap<_, _> = game
            .into_iter()
            .flat_map(|g| g.town_tiles())
            .map(|(h, tile)| (*self.town_locations.get(h).unwrap_or(h), tile))
            .collect();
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
            if let Some(&&(seat, tile)) = displayed_towns.get(&h) {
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
            favor = std::array::from_fn(|i| g.favor_stock(i));
            for (seat, name) in self.players.iter().enumerate() {
                let mut tiles = vec![];
                for (idx, has) in g.favors(seat).iter().enumerate() {
                    if *has {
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
                    state["bonusCards"]["playerExtraCards"][name] = json!([c.id()]);
                }
                if let Some((income, cult)) = g.next_round_income(i) {
                    state["nextRoundIncome"][name] = json!({
                        "coins": income.coins, "power": income.power,
                        "priests": income.priests, "workers": income.workers,
                        "spades": cult.spades, "powerTokens": cult.power_tokens,
                        "cult": {
                            "coins": cult.income.coins, "power": cult.income.power,
                            "priests": cult.income.priests, "workers": cult.income.workers
                        }
                    });
                }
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
            state["canUndoTurn"] = json!(s.can_undo());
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

#[test]
fn solo_auction_swaps_seats_and_preserves_prices_in_search() {
    use tm_core::{position::Stage as Native, Player};
    let mut solo = Solo::new(
        "solo-test".into(),
        "A",
        "B",
        19,
        &json!({"first":"human","humanFaction":"Witches","botFaction":"Darklings"}),
    )
    .unwrap();
    let unpriced = solo.initial_position().key();
    solo.open_auction([25, 0]).unwrap();
    assert!(solo.position().unwrap().is_none());
    assert_eq!(solo.snapshot()["auctionState"]["currentBids"]["Witches"], 0);
    let bid = json!({"type":"fast_auction_submit_bids","actionId":"first","params":{"bids":{"Darklings":4,"Witches":1}}});
    assert_eq!(solo.apply(&bid).unwrap(), (1, false));
    assert_eq!(solo.apply(&bid).unwrap(), (1, true));
    assert_eq!((solo.human(), solo.bot()), ("A", "B"));
    assert_eq!(solo.snapshot()["turnOrder"], json!(["B", "A"]));
    assert!(solo.apply(&json!({"type":"solo_undo"})).is_err());
    assert_ne!(solo.initial_position().key(), unpriced);
    while let Stage::Setup(setup) = &solo.live.stage {
        let action = setup.legal_actions()[0];
        solo.live.place(setup.owner().unwrap(), action).unwrap();
    }
    let pos = solo.position().unwrap().unwrap();
    let Native::Play(g) = pos.stage() else {
        panic!()
    };
    assert_eq!(
        [
            g.wallet(Player::First).points,
            g.wallet(Player::Second).points
        ],
        [15, 36]
    );
    let state = solo.snapshot();
    assert_eq!(state["players"]["A"]["victoryPoints"], 36);
    assert_eq!(state["players"]["B"]["victoryPoints"], 15);
    assert_eq!(
        state["players"]["A"]["options"]["autoLeechMode"],
        "accept_1"
    );
}

#[test]
fn undo_after_the_bot_accepts_leech_does_not_strand_the_turn() {
    use tm_core::{
        board::Hex,
        cult::Track,
        game::{Action::*, EconomicAction::*},
        leech::Response,
        setup::Action::*,
    };
    let mut solo = Solo::new(
        "solo-test".into(),
        "A",
        "B",
        2266175289973744916,
        &json!({"first":"random","humanFaction":"Swarmlings","botFaction":"Halflings"}),
    )
    .unwrap();
    for (seat, action) in [
        (0, Dwelling(Hex(9, 5))),
        (1, Dwelling(Hex(8, 6))),
        (1, Dwelling(Hex(0, 3))),
        (0, Dwelling(Hex(7, 5))),
        (1, BonusCard(4)),
        (0, BonusCard(0)),
    ] {
        solo.live.place(seat, action).unwrap();
    }
    for action in [
        Economic(Burn(2)),
        Economic(Burn(2)),
        Priest {
            track: Track::Earth,
            spaces: 3,
        },
        Economic(FinishTurn),
    ] {
        solo.respond(Move::Play(action)).unwrap();
    }
    let before = solo.snapshot();
    let build = json!({"type":"transform_build","params":{"buildDwelling":true,"hex":{"q":7,"r":6},"targetTerrain":2}});
    let convert =
        json!({"type":"conversion","params":{"conversionType":"worker_to_coin","amount":1}});
    let undo_one = json!({"type":"solo_undo"});
    solo.apply(&convert).unwrap();
    solo.apply(&convert).unwrap();
    solo.apply(&undo_one).unwrap();
    assert_eq!(solo.snapshot()["players"], before["players"]);
    assert_eq!(solo.snapshot()["soloHistory"], before["soloHistory"]);
    assert_eq!(solo.snapshot()["canUndoSolo"], false);
    for undo in ["undo_turn", "solo_undo"] {
        solo.apply(&convert).unwrap();
        solo.apply(&build).unwrap();
        solo.respond(Move::Play(Reward(RewardAction::Leech(
            Response::AcceptMaximum,
        ))))
        .unwrap();
        assert_eq!(solo.snapshot()["pendingTurnConfirmationPlayerId"], "A");
        assert_eq!(solo.snapshot()["canUndoTurn"], false);
        solo.apply(&convert).unwrap();
        solo.apply(&json!({"type":undo})).unwrap();
        let restored = solo.snapshot();
        for field in [
            "map",
            "players",
            "soloHistory",
            "pendingDecision",
            "pendingTurnConfirmationPlayerId",
        ] {
            assert_eq!(restored[field], before[field], "{field}");
        }
    }
    solo.apply(&build).unwrap();
    solo.respond(Move::Play(Reward(RewardAction::Leech(
        Response::AcceptMaximum,
    ))))
    .unwrap();
    // A human opponent's accepted leech cannot be taken back. Undo may
    // only reverse later conversions, and Confirm must still end the turn.
    let mut shared = solo.live.clone();
    let accepted = shared.snapshot();
    let undo = json!({"type":"undo_turn"});
    assert_eq!(shared.apply("A", &undo), Err("nothing to undo"));
    shared
        .apply(
            "A",
            &json!({"type":"conversion","params":{"conversionType":"worker_to_coin","amount":1}}),
        )
        .unwrap();
    assert_eq!(shared.snapshot()["canUndoTurn"], true);
    shared.apply("A", &undo).unwrap();
    assert_eq!(shared.snapshot()["players"], accepted["players"]);
    assert_eq!(shared.snapshot()["canUndoTurn"], false);
    shared.apply("A", &json!({"type":"confirm_turn"})).unwrap();
    assert_eq!(shared.owner(), Some(0));
    solo.apply(&json!({"type":"confirm_turn"})).unwrap();
    assert!(solo.position().unwrap().is_some());
    assert_eq!(solo.snapshot()["canUndoSoloTurn"], false);
    let card = solo.snapshot()["bonusCards"]["available"]
        .as_object()
        .unwrap()
        .keys()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    solo.respond(Move::Play(Economic(Pass(Some(card)))))
        .unwrap();
    let next_turn = solo.snapshot();
    solo.apply(&convert).unwrap();
    assert_eq!(solo.snapshot()["canUndoSoloTurn"], true);
    solo.apply(&undo_one).unwrap();
    assert_eq!(solo.snapshot()["players"], next_turn["players"]);
    assert_eq!(solo.snapshot()["soloHistory"], next_turn["soloHistory"]);
    assert_eq!(solo.snapshot()["map"], next_turn["map"]);
}

#[test]
fn solo_undo_removes_the_reply_and_restores_the_position_once() {
    let mut solo = Solo::new(
        "solo-test".into(),
        "A",
        "B",
        42,
        &json!({"first":"human","humanFaction":"Darklings","botFaction":"Giants"}),
    )
    .unwrap();
    let start = solo.initial_position().key();
    let play = json!({"type":"setup_dwelling","actionId":"place","params":{"hex":{"q":7,"r":0}}});
    solo.apply(&play).unwrap();
    for _ in 0..2 {
        let mv = solo.position().unwrap().unwrap().legal_actions()[0];
        solo.respond(mv).unwrap();
    }
    assert_eq!(solo.snapshot()["soloHistory"].as_array().unwrap().len(), 3);
    assert!(solo
        .apply(&json!({"type":"solo_undo","expectedRevision":2}))
        .is_err());
    let undo = json!({"type":"solo_undo","actionId":"undo","expectedRevision":3});
    assert_eq!(solo.apply(&undo).unwrap(), (4, false));
    assert_eq!(solo.apply(&undo).unwrap(), (4, true));
    assert_eq!(solo.apply(&play).unwrap(), (4, true));
    assert_eq!(solo.initial_position().key(), start);
    assert_eq!(solo.snapshot()["soloHistory"], json!([]));
}

#[test]
fn solo_free_leech_defaults_to_accept_but_respects_opt_out() {
    use tm_core::{
        board::Hex,
        game::{Action, ConstructionAction},
        setup::Action::*,
    };
    for (manual, cultists, two, zero_vp, prompt) in [
        (true, false, false, false, Some(1)),
        (false, false, false, false, None),
        (false, true, false, false, Some(1)),
        (false, false, true, false, Some(2)),
        (false, false, true, true, None),
    ] {
        let (bot, at, other) = if cultists {
            ("Cultists", Hex(6, 0), Hex(0, 0))
        } else {
            ("Giants", Hex(8, 0), Hex(5, 0))
        };
        let mut solo = Solo::new(
            "solo-test".into(),
            "A",
            "B",
            42,
            &json!({"first":"bot","humanFaction":"Darklings","botFaction":bot}),
        )
        .unwrap();
        if zero_vp {
            solo.open_auction([2, 0]).unwrap();
            solo.apply(&json!({"type":"fast_auction_submit_bids","params":{"bids":{"Giants":0,"Darklings":40}}})).unwrap();
        }
        if manual {
            solo.apply(&json!({"type":"set_player_options","params":{"autoLeechMode":"off"}}))
                .unwrap();
        }
        let cards = solo.live.cards.clone();
        for (seat, action) in [
            (0, Dwelling(at)),
            (1, Dwelling(Hex(7, 0))),
            (1, Dwelling(if two { Hex(8, 1) } else { Hex(12, 0) })),
            (0, Dwelling(other)),
            (1, BonusCard(cards[0])),
            (0, BonusCard(cards[1])),
        ] {
            solo.live.place(seat, action).unwrap();
        }
        solo.respond(Move::Play(Action::Construction(
            ConstructionAction::Upgrade {
                at,
                building: Building::TradingHouse,
            },
        )))
        .unwrap();
        let state = solo.snapshot();
        assert_eq!(
            state["pendingDecision"]["type"] == "leech_offer",
            prompt.is_some()
        );
        if let Some(n) = prompt {
            assert_eq!(state["pendingLeechOffers"]["A"][0]["Amount"], n);
        } else {
            assert!(solo.position().unwrap().is_some());
            assert_eq!(
                state["soloHistory"].as_array().unwrap().last().unwrap()["text"],
                "Accepted 1 power (0 VP cost)"
            );
        }
    }
}

#[cfg(test)]
fn cult_spade_table(schedule: [ScoringTile; 6], priest_seat: usize) -> Live<2> {
    use tm_core::{board::Hex, setup::Action::*};
    let mut live = Solo::new(
        "test".into(),
        "A",
        "B",
        42,
        &json!({"first":"human","humanFaction":"Darklings","botFaction":"Giants"}),
    )
    .unwrap()
    .live;
    live.engine_setup = None;
    live.schedule = Schedule::new(schedule).unwrap();
    live.stage = Stage::Setup(
        Setup::multiplayer(
            [Faction::Darklings, Faction::Giants],
            [20; 2],
            &[0, 1, 2, 3, 4],
        )
        .unwrap(),
    );
    live.options = [Value::Null, Value::Null];
    for (i, action) in [
        (0, Dwelling(Hex(9, 4))),
        (1, Dwelling(Hex(5, 0))),
        (1, Dwelling(Hex(8, 0))),
        (0, Dwelling(Hex(12, 0))),
        (1, BonusCard(u8::from(priest_seat != 1))),
        (0, BonusCard(u8::from(priest_seat != 0))),
    ] {
        live.place(i, action).unwrap();
    }
    live
}

#[test]
fn giants_auto_forfeit_a_single_cult_spade_before_last_pass_confirmation() {
    use tm_core::rounds::ScoringTile::*;
    let mut live = cult_spade_table(
        [
            TradingHouseAir,
            StrongholdAir,
            DwellingFire,
            Spades,
            TradingHouseWater,
            Town,
        ],
        1,
    );
    live.apply("A", &json!({"type":"pass","params":{"bonusCard":2}}))
        .unwrap();
    live.apply(
        "B",
        &json!({"type":"send_priest","params":{"track":3,"spaces":3}}),
    )
    .unwrap();
    live.apply("B", &json!({"type":"finish_turn"})).unwrap();
    live.options[1] = json!({"confirmActions":true});
    let before = live.snapshot();
    assert_eq!(before["nextRoundIncome"]["B"]["spades"], 1);
    let mut legacy = live.clone();
    legacy.options[1]["legacyCultSpades"] = json!(true);
    legacy
        .apply("B", &json!({"type":"pass","params":{"bonusCard":3}}))
        .unwrap();
    assert_eq!(legacy.snapshot()["pendingCultRewardSpades"]["B"], 1);
    legacy
        .apply(
            "B",
            &json!({"type":"discard_pending_spade","params":{"count":1}}),
        )
        .unwrap();
    live.apply("B", &json!({"type":"pass","params":{"bonusCard":3}}))
        .unwrap();
    let after = live.snapshot();
    assert_eq!(after["pendingDecision"]["type"], "turn_confirmation");
    assert_eq!(after["revision"], before["revision"].as_u64().unwrap() + 1);
    assert_eq!(after["map"], before["map"]);
    assert_eq!(
        after["players"]["B"]["resources"],
        legacy.snapshot()["players"]["B"]["resources"]
    );
    assert!(after["pendingCultRewardSpades"]["B"].is_null());
    let Stage::Play(s) = &live.stage else {
        panic!()
    };
    assert!(matches!(
        s.live_events().last(),
        Some(sessions::play::Event::Action {
            seat: 1,
            action: tm_core::game::Action::Economic(
                tm_core::game::EconomicAction::DiscardCultSpades(1)
            )
        })
    ));
    live.apply("B", &json!({"type":"undo_turn"})).unwrap();
    assert_eq!(live.snapshot()["players"], before["players"]);
    live.apply("B", &json!({"type":"pass","params":{"bonusCard":3}}))
        .unwrap();
    live.apply("B", &json!({"type":"confirm_turn"})).unwrap();
    assert_eq!(live.snapshot()["round"]["round"], 2);
    assert_eq!(live.owner(), Some(0));
}

#[test]
fn giants_keep_two_cult_spades_to_transform() {
    use tm_core::rounds::ScoringTile::*;
    let mut live = cult_spade_table(
        [
            Town,
            StrongholdAir,
            DwellingFire,
            Spades,
            TradingHouseAir,
            TradingHouseWater,
        ],
        1,
    );
    for round in 1..=5 {
        let dig = round % 2 == 1;
        live.apply(
            "A",
            &json!({"type":"pass","params":{"bonusCard":if dig {2} else {1}}}),
        )
        .unwrap();
        if dig {
            live.apply("B", &json!({"type":"send_priest","params":{"track":3,"spaces":if round == 1 {3} else {2}}})).unwrap();
            live.apply("B", &json!({"type":"finish_turn"})).unwrap();
        }
        live.apply(
            "B",
            &json!({"type":"pass","params":{"bonusCard":if dig {3} else {0}}}),
        )
        .unwrap();
    }
    let state = live.snapshot();
    assert_eq!(state["pendingCultRewardSpades"]["B"], 2);
    assert_eq!(state["pendingDecision"]["canTransform"], true);
    let Stage::Play(s) = &live.stage else {
        panic!()
    };
    let RewardAction::CultSpade { at, terrain } = s.state().reward_choices()[0] else {
        panic!()
    };
    live.apply("B", &json!({"type":"use_cult_spade","params":{"hex":{"q":at.0,"r":at.1},"targetTerrain":terrain}})).unwrap();
    assert_eq!(
        live.snapshot()["map"]["hexes"][format!("{},{}", at.0, at.1)]["terrain"],
        terrain
    );
    assert_eq!(live.owner(), Some(0));
}

#[test]
fn cult_spades_commit_both_steps_or_neither() {
    use tm_core::rounds::ScoringTile::*;
    for two in [false, true] {
        let mut schedule = [
            Town,
            StrongholdAir,
            DwellingFire,
            Spades,
            TradingHouseWater,
            TradingHouseAir,
        ];
        if two {
            schedule.swap(0, 2);
        }
        let mut live = cult_spade_table(schedule, 0);
        let priest =
            |spaces: u8| json!({"type":"send_priest","params":{"track":2,"spaces":spaces}});
        let pass = |card: u8| json!({"type":"pass","params":{"bonusCard":card}});
        let finish = json!({"type":"finish_turn"});
        let initial = live.snapshot();
        assert_eq!(initial["nextRoundIncome"]["A"]["priests"], 0);
        assert_eq!(initial["nextRoundIncome"]["B"]["power"], 0);
        for (player, action) in [
            ("A", priest(3)),
            ("A", finish.clone()),
            ("B", pass(2)),
            ("A", priest(2)),
            ("A", finish.clone()),
        ] {
            live.apply(player, &action).unwrap();
        }
        let forecast = live.snapshot();
        assert_eq!(forecast["nextRoundIncome"]["B"]["coins"], 2);
        assert_eq!(forecast["nextRoundIncome"]["A"]["spades"], u8::from(!two));
        live.apply("A", &pass(3)).unwrap();
        if two {
            for (player, action) in [
                ("B", pass(1)),
                ("A", pass(0)),
                ("B", pass(2)),
                ("A", priest(2)),
                ("A", finish),
                ("A", pass(3)),
            ] {
                live.apply(player, &action).unwrap();
            }
        }
        let before = live.snapshot();
        assert_eq!(before["pendingDecision"]["canTransform"], true);
        assert_eq!(
            before["nextRoundIncome"]["A"]["spades"],
            if two { 2 } else { 1 }
        );
        assert_eq!(before["nextRoundIncome"]["A"]["power"], 3);
        assert_eq!(before["nextRoundIncome"]["A"]["cult"]["coins"], 0);
        assert_eq!(
            before["pendingCultRewardSpades"]["A"],
            if two { 2 } else { 1 }
        );
        let action = json!({"type":"use_cult_spade","actionId":"both",
            "params":{"hex":{"q":8,"r":4},"targetTerrain":1,"spades":2}});
        if two {
            live.apply("A", &action).unwrap();
            assert!(live.apply("A", &action).unwrap().1);
            let after = live.snapshot();
            assert_eq!(after["map"]["hexes"]["8,4"]["terrain"], 1);
            assert_eq!(after["round"]["round"], 4);
            let earth = &after["players"]["A"]["cults"]["2"];
            let income = &after["nextRoundIncome"]["A"];
            assert_eq!(income["cult"]["coins"], *earth);
            assert_eq!(income["coins"], *earth);
            assert_eq!(income["spades"], 0);
            assert_eq!(income["power"], 0);
            assert_eq!(after["revision"], before["revision"].as_u64().unwrap() + 1);
        } else {
            assert!(live.apply("A", &action).is_err());
            assert_eq!(live.snapshot(), before);
        }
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
