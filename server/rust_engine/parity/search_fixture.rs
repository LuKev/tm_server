//! Test adapter for recorded rules traces and search graphs with fixed evaluator responses.

use engine::search::{search_batch, Config, Evaluation, Evaluator, Request};
use engine::{Outcome, Player, Position};
use std::collections::HashMap;
use std::io::{self, Read};

type Key = [u8; 16];

#[derive(Clone)]
struct Action {
    key: Vec<u8>,
    child: Key,
    logit: f32,
}

struct Node {
    owner: Player,
    outcome: Option<Outcome>,
    value: f32,
    actions: Vec<Action>,
}

#[derive(Clone)]
struct Graph<'a> {
    key: Key,
    nodes: &'a HashMap<Key, Node>,
}

impl Position for Graph<'_> {
    type Action = Action;
    fn decision_owner(&self) -> Player {
        self.nodes[&self.key].owner
    }
    fn key(&self) -> Key {
        self.key
    }
    fn legal_actions(&self) -> Vec<Action> {
        self.nodes[&self.key].actions.clone()
    }
    fn action_key(action: &Action) -> Vec<u8> {
        action.key.clone()
    }
    fn apply(&mut self, action: &Action) -> Result<(), String> {
        if !self.nodes.contains_key(&action.child) {
            return Err("Rust explored an unrecorded child".into());
        }
        self.key = action.child;
        Ok(())
    }
    fn outcome(&self, player: Player) -> Option<Outcome> {
        self.nodes[&self.key]
            .outcome
            .map(|value| match (player, value) {
                (Player::Second, Outcome::Win) => Outcome::Loss,
                (Player::Second, Outcome::Loss) => Outcome::Win,
                (_, v) => v,
            })
    }
}

struct ReplayEvaluation;

impl Evaluator<Graph<'_>> for ReplayEvaluation {
    fn evaluate(&mut self, batch: &[Request<'_, Graph<'_>>]) -> Result<Vec<Evaluation>, String> {
        Ok(batch
            .iter()
            .map(|request| Evaluation {
                logits: request.actions.iter().map(|a| a.logit).collect(),
                value: request.position.nodes[&request.position.key].value,
            })
            .collect())
    }
}

fn bytes(hex: &str) -> Vec<u8> {
    hex.as_bytes()
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

fn main() -> Result<(), String> {
    let mut input = String::new();
    io::stdin()
        .read_to_string(&mut input)
        .map_err(|err| err.to_string())?;
    let mut fields = input.split_whitespace();
    match std::env::args().nth(1).as_deref() {
        Some("score") => return score_fixture(fields),
        Some("setup") => return setup_fixture(fields),
        Some("cult") => return cult_fixture(fields),
        Some("board") => return board_fixture(fields),
        Some("economy") => return economy_fixture(fields),
        _ => (),
    }
    let simulations = fields.next().unwrap().parse().unwrap();
    let seed = fields.next().unwrap().parse().unwrap();
    let root: Key = bytes(fields.next().unwrap()).try_into().unwrap();
    let mut nodes = HashMap::new();
    while let Some(id) = fields.next() {
        let key: Key = bytes(id).try_into().unwrap();
        let owner = match fields.next().unwrap() {
            "0" => Player::First,
            "1" => Player::Second,
            _ => return Err("invalid owner".into()),
        };
        let outcome = match fields.next().unwrap() {
            "l" => Some(Outcome::Loss),
            "d" => Some(Outcome::Draw),
            "w" => Some(Outcome::Win),
            "p" => None,
            _ => return Err("invalid outcome".into()),
        };
        let value = fields.next().unwrap().parse().unwrap();
        let count = fields.next().unwrap().parse().unwrap();
        let mut actions = Vec::new();
        for _ in 0..count {
            actions.push(Action {
                key: bytes(fields.next().unwrap()),
                child: bytes(fields.next().unwrap()).try_into().unwrap(),
                logit: fields.next().unwrap().parse().unwrap(),
            });
        }
        nodes.insert(
            key,
            Node {
                owner,
                outcome,
                value,
                actions,
            },
        );
    }
    let graph = Graph {
        key: root,
        nodes: &nodes,
    };
    let results = search_batch(
        &[graph],
        Config {
            simulations,
            seed,
            c_puct: 1.5,
            root_noise: None,
        },
        &[],
        &mut ReplayEvaluation,
        &|| false,
    )?;
    let r = &results[0];
    let selected = r.visit_policy(0.0)?;
    println!("{}", r.root_value);
    for (choice, chosen) in r.choices.iter().zip(selected) {
        let key: String = choice
            .action
            .key
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        println!(
            "{key} {} {} {} {chosen}",
            choice.visits, choice.prior, choice.q
        );
    }
    Ok(())
}

fn number<T: std::str::FromStr>(fields: &mut std::str::SplitWhitespace<'_>) -> T {
    fields
        .next()
        .and_then(|value| value.parse().ok())
        .expect("numeric fixture field")
}

fn economy_fixture(mut fields: std::str::SplitWhitespace<'_>) -> Result<(), String> {
    use engine::economy::{
        round_income, BonusCard, Building, Buildings, Development, DevelopmentTrack,
    };
    use engine::resources::Wallet;
    use engine::setup::Faction;
    for faction in Faction::ALL {
        for building in Building::ALL {
            let cost = building.cost(faction, false);
            let adjacent = building.cost(faction, true);
            println!(
                "building {} {} {} {} {}",
                cost.coins, cost.workers, cost.priests, cost.power, adjacent.coins
            );
        }
        for track in [DevelopmentTrack::Shipping, DevelopmentTrack::Digging] {
            let mut development = Development::new(faction);
            let mut wallet = Wallet {
                resources: faction.starting_player().resources,
                points: 20,
            };
            (
                wallet.resources.coins,
                wallet.resources.workers,
                wallet.resources.priests,
            ) = (100, 100, 7);
            while development.advance(track).is_some() {
                development.buy(track, &mut wallet)?;
                println!(
                    "track {} {} {} {} {}",
                    development.level(track),
                    wallet.resources.coins,
                    wallet.resources.workers,
                    wallet.resources.priests,
                    wallet.points
                );
            }
            assert!(development.buy(track, &mut wallet).is_err());
            println!("track end");
        }
        let count: usize = number(&mut fields);
        for _ in 0..count {
            let buildings = Buildings::new(std::array::from_fn(|_| number(&mut fields)))?;
            let card = BonusCard::from_id(number(&mut fields))?;
            let mask: u16 = number(&mut fields);
            let income = round_income(
                faction,
                buildings,
                card,
                std::array::from_fn(|i| mask & (1 << i) != 0),
            );
            println!(
                "income {} {} {} {}",
                income.coins, income.workers, income.priests, income.power
            );
        }
    }
    Ok(())
}

fn board_fixture(mut fields: std::str::SplitWhitespace<'_>) -> Result<(), String> {
    use engine::board::{terraform_steps, Board, Hex};
    fn hex(fields: &mut std::str::SplitWhitespace<'_>) -> Hex {
        Hex(number(fields), number(fields))
    }
    let river = (0..number::<usize>(&mut fields))
        .map(|_| hex(&mut fields))
        .collect();
    let land = (0..number::<usize>(&mut fields))
        .map(|_| hex(&mut fields))
        .collect();
    let bridges: Vec<_> = (0..number::<usize>(&mut fields))
        .map(|_| (hex(&mut fields), hex(&mut fields)))
        .collect();
    let board = Board {
        river: &river,
        bridges: &bridges,
    };
    for _ in 0..number::<usize>(&mut fields) {
        let (a, b) = (hex(&mut fields), hex(&mut fields));
        print!("{} {}", board.direct(a, b), board.can_bridge(a, b, &land));
        for limit in 0..=5 {
            print!(" {}", board.indirect(a, b, limit));
        }
        println!();
    }
    while let Some(from) = fields.next() {
        let route = terraform_steps(
            from.parse().unwrap(),
            number(&mut fields),
            number(&mut fields),
            number(&mut fields),
        );
        println!("{}", route.map_or(-1, i32::from));
    }
    Ok(())
}

fn cult_fixture(mut fields: std::str::SplitWhitespace<'_>) -> Result<(), String> {
    use engine::cult::{Cults, Track};
    use engine::power::Power;

    while let Some(before) = fields.next() {
        let before = before.parse().unwrap();
        let rival = number(&mut fields);
        let spaces = number(&mut fields);
        let mut keys = number(&mut fields);
        let credit = number(&mut fields);
        let mut power = Power {
            one: number(&mut fields),
            two: number(&mut fields),
            three: number(&mut fields),
        };
        let mut cults = Cults::new([[before, 0, 0, 0], [rival, 0, 0, 0]])?;
        let delta = cults.advance(
            Player::First,
            Track::Fire,
            spaces,
            &mut keys,
            credit,
            &mut power,
        )?;
        println!(
            "{} {} {keys} {} {} {}",
            delta.spaces,
            cults.positions(Player::First)[0],
            power.one,
            power.two,
            power.three
        );
    }
    Ok(())
}

fn score_fixture(mut fields: std::str::SplitWhitespace<'_>) -> Result<(), String> {
    use engine::board::{Board, Hex};
    use engine::scoring::{score, Connection, PlayerScoreInput};
    fn hex(fields: &mut std::str::SplitWhitespace<'_>) -> Hex {
        Hex(number(fields), number(fields))
    }
    let river_count: usize = number(&mut fields);
    let river = (0..river_count).map(|_| hex(&mut fields)).collect();
    let bridge_count: usize = number(&mut fields);
    let bridges: Vec<_> = (0..bridge_count)
        .map(|_| (hex(&mut fields), hex(&mut fields)))
        .collect();
    let mut inputs = Vec::new();
    let mut buildings = Vec::new();
    for _ in 0..2 {
        let connection = match fields.next() {
            Some("f") => Connection::Fakirs {
                flight_range: number(&mut fields),
            },
            Some("d") => Connection::Dwarves,
            Some("s") => Connection::Shipping(number(&mut fields)),
            _ => return Err("invalid connectivity mode".into()),
        };
        let vp = number(&mut fields);
        let coins = number(&mut fields);
        let workers = number(&mut fields);
        let priests = number(&mut fields);
        let bowl_two = number(&mut fields);
        let bowl_three = number(&mut fields);
        let alchemist = number::<u8>(&mut fields) == 1;
        let cult = std::array::from_fn(|_| number(&mut fields));
        let count: usize = number(&mut fields);
        buildings.push((0..count).map(|_| hex(&mut fields)).collect::<Vec<_>>());
        inputs.push(PlayerScoreInput {
            buildings: &[],
            connection,
            cult,
            vp,
            coins,
            workers,
            priests,
            bowl_two,
            bowl_three,
            alchemist,
        });
    }
    inputs[0].buildings = &buildings[0];
    inputs[1].buildings = &buildings[1];
    for score in score::<2>(
        &Board {
            river: &river,
            bridges: &bridges,
        },
        inputs.try_into().ok().unwrap(),
    ) {
        println!(
            "{} {} {} {} {} {}",
            score.largest_area,
            score.area_vp,
            score.cult_vp,
            score.resource_coins,
            score.resource_vp,
            score.total_vp
        );
    }
    Ok(())
}

fn setup_fixture(mut fields: std::str::SplitWhitespace<'_>) -> Result<(), String> {
    use archive_core::{self as engine, Player};
    use engine::board::Hex;
    use engine::setup::{Action, Faction, Setup};
    let factions = std::array::from_fn(|_| {
        let id: u8 = number(&mut fields);
        Faction::ALL.into_iter().find(|&f| f as u8 == id).unwrap()
    });
    let cards = std::array::from_fn(|_| number(&mut fields));
    let mut setup = Setup::new(factions, cards)?;
    for (&Hex(q, r), terrain) in setup.terrain() {
        println!("terrain {q} {r} {terrain}");
    }
    while let Some(owner) = setup.owner() {
        let seat = usize::from(owner == Player::Second);
        println!("owner {seat}");
        let mut legal: Vec<_> = setup
            .legal_actions()
            .into_iter()
            .map(|action| match action {
                Action::Dwelling(Hex(q, r)) => format!("d {q} {r}"),
                Action::BonusCard(card) => format!("b {card}"),
            })
            .collect();
        legal.sort();
        for row in legal {
            println!("{row}");
        }
        let next = match fields.next() {
            Some("d") => Action::Dwelling(Hex(number(&mut fields), number(&mut fields))),
            Some("b") => Action::BonusCard(number(&mut fields)),
            _ => return Err("missing setup decision".into()),
        };
        setup.apply(owner, next)?;
    }
    for (&Hex(q, r), &owner) in setup.buildings() {
        println!("structure {q} {r} {}", usize::from(owner == Player::Second));
    }
    for card in setup.held_cards() {
        println!("card {}", card.ok_or("missing held card")?);
    }
    let round = setup.round_one()?;
    println!("opener {}", usize::from(round.opener == Player::Second));
    for player in round.players {
        let r = player.resources;
        let [fire, water, earth, air] = player.cult;
        println!(
            "income {} {} {} {} {} {} {fire} {water} {earth} {air} {} {}",
            r.coins,
            r.workers,
            r.priests,
            r.power.one,
            r.power.two,
            r.power.three,
            player.shipping,
            player.points
        );
    }
    for (card, coins) in round.leftover_coins {
        println!("leftover {card} {coins}");
    }
    match fields.next() {
        Some("rounds") => rounds_fixture(fields, &setup),
        Some("game") => game_fixture(fields, &setup),
        _ => Err("missing post-setup fixture".into()),
    }
}

fn read_schedule(
    fields: &mut std::str::SplitWhitespace<'_>,
) -> Result<archive_core::rounds::Schedule, &'static str> {
    use archive_core::rounds::{Schedule, ScoringTile};
    Schedule::new(std::array::from_fn(|_| {
        let id: u8 = number(fields);
        ScoringTile::ALL
            .into_iter()
            .find(|&tile| tile as u8 == id)
            .unwrap()
    }))
}

fn game_fixture(
    mut fields: std::str::SplitWhitespace<'_>,
    setup: &archive_core::setup::Setup,
) -> Result<(), String> {
    use archive_core::{self as engine, Player};
    use engine::economy::DevelopmentTrack::{Digging, Shipping};
    use engine::game::{Action, ConstructionAction::*, EconomicAction::*, Game, RewardAction::*};
    use engine::game::{PowerMove, SpecialMove};
    use engine::leech::Response;
    use engine::resources::Conversion::*;
    use engine::rounds::Phase;
    let conversions = [
        PowerToCoins,
        PowerToWorkers,
        PowerToPriests,
        PriestsToWorkers,
        WorkersToCoins,
        AlchemistPointsToCoins,
        AlchemistCoinsToPoints,
    ];
    let mut game = Game::from_setup(setup, read_schedule(&mut fields)?)?;
    while let Some(owner) = game.decision_owner() {
        println!(
            "turn {} {} {}",
            game.rounds().round(),
            owner.index(),
            u8::from(game.after_main_action())
        );
        if let Phase::CultSpades { remaining, .. } = game.rounds().phase() {
            println!("rewards {} {}", remaining[0], remaining[1]);
        }
        if let Some(offer) = game.leech_offer() {
            println!(
                "offer {} {} {} {}",
                offer.from.index(),
                offer.source.0,
                offer.source.1,
                offer.amount()
            );
        }
        println!(
            "rights {} {} {} {}",
            game.used_power_mask(),
            game.used_special_mask(Player::First),
            game.used_special_mask(Player::Second),
            game.extra_actions()
        );
        for player in Player::ALL {
            let p = game.wallet(player);
            let r = p.resources;
            let [fire, water, earth, air] = game.cult_positions(player);
            let favors = game
                .favors(player)
                .iter()
                .enumerate()
                .fold(0u16, |bits, (i, &f)| bits | (u16::from(f) << i));
            print!("priests");
            for n in game.cult_priest_counts(player).into_iter().flatten() {
                print!(" {n}");
            }
            println!();
            println!(
                "wallet {} {} {} {} {} {} {} {} {} {} {fire} {water} {earth} {air} {favors}",
                r.coins,
                r.workers,
                r.priests,
                r.power.one,
                r.power.two,
                r.power.three,
                p.points,
                game.level(player, Shipping),
                game.level(player, Digging),
                game.key_balance(player)
            );
        }
        for &((a, b), seat) in game.bridges() {
            println!("bridge {} {} {} {} {}", a.0, a.1, b.0, b.1, seat.index());
        }
        for (&h, &t) in game.terrain() {
            let (seat, kind) = game
                .structure(h)
                .map_or((-1, -1), |(p, b)| (p.index() as i32, b as i32));
            let tile = game.town_tiles().get(&h).map_or(-1, |(_, t)| *t as i32);
            println!(
                "board {} {} {} {seat} {kind} {} {tile}",
                h.0,
                h.1,
                t,
                game.town_buildings().contains(&h)
            );
        }
        let legal = game.choices();
        let choices: std::collections::BTreeMap<_, _> = legal
            .iter()
            .copied()
            .map(|action| {
                game.clone()
                    .apply(owner, action)
                    .map_err(|err| format!("offered illegal action {action:?}: {err}"))?;
                let native = engine::position::Move::Play(action);
                assert_eq!(
                    engine::position::Move::from_bytes(native.bytes()),
                    Some(native)
                );
                let key = match action {
                    Action::Economic(a) => match a {
                        Burn(n) => format!("b,{n}"),
                        Convert(c, n) => format!(
                            "c,{},{n}",
                            conversions.iter().position(|&k| k == c).unwrap()
                        ),
                        Advance(Shipping) => "h".into(),
                        Advance(Digging) => "d".into(),
                        FinishTurn => "f".into(),
                        Pass(c) => format!("p,{}", c.map_or(-1, i32::from)),
                        DiscardCultSpades(n) => format!("s,{n}"),
                    },
                    Action::Construction(a) => match a {
                        Transform {
                            at,
                            terrain,
                            steps,
                            build,
                            skip,
                        } => format!("t,{},{},{terrain},{steps},{build},{skip}", at.0, at.1),
                        Upgrade { at, building } => {
                            format!("u,{},{},{}", at.0, at.1, building as u8)
                        }
                    },
                    Action::Reward(a) => match a {
                        Leech(Response::AcceptMaximum) => "la".into(),
                        Leech(Response::Decline) => "ld".into(),
                        Favor(id) => format!("fr,{id}"),
                        Ordination(n) => format!("ord,{n}"),
                        Cultists(track) => format!("cl,{}", track as u8),
                        Town { at, tile } => format!("town,{},{},{}", at.0, at.1, tile as u8),
                        TownCultTop(mask) => format!("top,{mask}"),
                        HalflingSpade { at, terrain } => format!("hs,{},{},{terrain}", at.0, at.1),
                        HalflingDwelling(at) => format!("hd,{},{}", at.0, at.1),
                        HalflingSkip => "hx".into(),
                        CultSpade { at, terrain } => format!("cs,{},{},{terrain}", at.0, at.1),
                    },
                    Action::Priest { track, spaces } => format!("pr,{},{}", track as u8, spaces),
                    Action::Power(a) => match a {
                        PowerMove::Block(kind) => format!("pb,{}", kind as u8),
                        PowerMove::Gain(kind) => format!("pg,{}", kind as u8),
                        PowerMove::Bridge { a, b, workers } => {
                            format!("br,{workers},{},{},{},{}", a.0, a.1, b.0, b.1)
                        }
                        PowerMove::Spades {
                            double,
                            first,
                            second,
                            build,
                        } => {
                            let n = 4 + u8::from(double);
                            if let Some(a) = first {
                                let mut key = format!(
                                    "ps,{n},{},{},{},{build},{}",
                                    a.at.0, a.at.1, a.terrain, a.skip
                                );
                                if let Some(b) = second {
                                    key.push_str(&format!(
                                        ",{},{},{},{}",
                                        b.at.0, b.at.1, b.terrain, b.skip
                                    ));
                                }
                                key
                            } else {
                                format!("ps,{n}")
                            }
                        }
                    },
                    Action::Variant(_) | Action::PowerWithCoins(_) => {
                        panic!("unexpected expansion action in base game")
                    }
                    Action::Special(a) => {
                        let id = a.kind();
                        match a {
                            SpecialMove::ChaosDoubleTurn => format!("sp,{id}"),
                            SpecialMove::Cult { track, .. } => format!("sp,{id},{}", track as u8),
                            SpecialMove::SwarmlingsUpgrade(h) | SpecialMove::WitchesRide(h) => {
                                format!("sp,{id},{},{}", h.0, h.1)
                            }
                            SpecialMove::GiantsTransform { at, build }
                            | SpecialMove::Sandstorm { at, build } => {
                                format!("sp,{id},{},{},{build}", at.0, at.1)
                            }
                            SpecialMove::BonusSpade { first, build } => format!(
                                "sp,{id},{},{},{},{build},{}",
                                first.at.0, first.at.1, first.terrain, first.skip
                            ),
                        }
                    }
                };
                Ok::<_, String>((key, action))
            })
            .collect::<Result<_, _>>()?;
        assert_eq!(choices.len(), legal.len(), "duplicate legal action keys");
        for key in choices.keys() {
            println!("choice {key}");
        }
        let key = fields.next().ok_or("missing test decision")?;
        let action = *choices
            .get(key)
            .ok_or_else(|| format!("action {key} missing at round {}", game.rounds().round()))?;
        let previous = game.clone();
        assert!(game.apply(owner.other(), action).is_err());
        assert_eq!(game, previous);
        game.apply(owner, action)?;
    }
    if fields.next().is_some() {
        return Err("game ended earlier than reference".into());
    }
    for score in game.scores().ok_or("game missing terminal scores")? {
        println!(
            "score {} {} {} {} {} {}",
            score.largest_area,
            score.area_vp,
            score.cult_vp,
            score.resource_coins,
            score.resource_vp,
            score.total_vp
        );
    }
    Ok(())
}
fn rounds_fixture(
    mut fields: std::str::SplitWhitespace<'_>,
    setup: &archive_core::setup::Setup,
) -> Result<(), String> {
    use archive_core::{self as engine, Player};
    use engine::cult::Cults;
    use engine::economy::Buildings;
    use engine::rounds::{IncomeContext, Phase, Rounds};
    let schedule = read_schedule(&mut fields)?;
    let cults = Cults::new(std::array::from_fn(|_| {
        std::array::from_fn(|_| number(&mut fields))
    }))?;
    let context = Player::ALL.map(|seat| IncomeContext {
        buildings: Buildings::new([
            setup.buildings().values().filter(|&&p| p == seat).count() as u8,
            0,
            0,
            0,
            0,
        ])
        .unwrap(),
        ..Default::default()
    });
    let mut rounds = Rounds::new(setup, schedule)?;
    loop {
        let owner = rounds.owner();
        let (phase, remaining) = match rounds.phase() {
            Phase::Action { .. } => ("a", [0; 2]),
            Phase::CultSpades { remaining, .. } => ("i", remaining),
            Phase::Finished => ("f", [0; 2]),
        };
        println!(
            "round {} {phase} {} {} {}",
            rounds.round(),
            owner.map_or(-1, |p| p.index() as i32),
            remaining[0],
            remaining[1]
        );
        for seat in Player::ALL {
            let p = rounds.wallet(seat);
            let r = p.resources;
            println!(
                "wallet {} {} {} {} {} {} {} {}",
                rounds.card(seat).id(),
                r.coins,
                r.workers,
                r.priests,
                r.power.one,
                r.power.two,
                r.power.three,
                p.points
            );
        }
        for (card, coins) in rounds.available() {
            println!("pool {card} {coins}");
        }
        let Some(owner) = owner else {
            break;
        };
        for choice in rounds.pass_choices() {
            println!("pass {}", choice.map_or(-1, i32::from));
        }
        let command = fields.next().ok_or("missing round decision")?;
        let amount: i16 = number(&mut fields);
        let snapshot = rounds.clone();
        match command {
            "p" => {
                let choice = u8::try_from(amount).ok();
                assert!(rounds.pass(owner.other(), choice, cults, context).is_err());
                assert_eq!(rounds, snapshot);
                rounds.pass(owner, choice, cults, context)?;
            }
            "s" => {
                let count = u8::try_from(amount).unwrap();
                assert!(rounds
                    .consume_reward_spades(owner.other(), count, context)
                    .is_err());
                assert_eq!(rounds, snapshot);
                rounds.consume_reward_spades(owner, count, context)?;
            }
            _ => return Err("invalid round decision".into()),
        }
    }
    if fields.next().is_some() {
        return Err("rounds ended earlier than reference".into());
    }
    Ok(())
}
