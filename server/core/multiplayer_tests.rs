use crate::auction::{Auction, Mode};
use crate::setup::{Faction::*, Setup};

#[test]
fn go_auction_traces() {
    let traces = include_str!("auctions.txt");
    assert_eq!(traces.lines().count(), 512);
    for line in traces.lines() {
        let mut fields = line.split_whitespace().map(|x| x.parse::<usize>().unwrap());
        match fields.next().unwrap() {
            2 => run::<2>(&mut fields),
            3 => run::<3>(&mut fields),
            4 => run::<4>(&mut fields),
            5 => run::<5>(&mut fields),
            _ => panic!("invalid fixture"),
        }
        assert_eq!(fields.next(), None);
    }
}

fn run<const N: usize>(fields: &mut impl Iterator<Item = usize>) {
    let mode = if fields.next() == Some(0) {
        Mode::Fast
    } else {
        Mode::Regular
    };
    let mut auction = Auction::<N>::new(mode).unwrap();
    let lots = [Nomads, ChaosMagicians, Swarmlings, Witches, Halflings];
    for (i, &f) in lots[..N].iter().enumerate() {
        auction.nominate(i, f).unwrap();
    }
    while !auction.complete() {
        let seat = fields.next().unwrap();
        assert!(auction.pending().contains(&seat));
        match mode {
            Mode::Regular => {
                let f = lots[fields.next().unwrap()];
                auction.bid(seat, f, fields.next().unwrap() as u8).unwrap();
            }
            Mode::Fast => {
                let bids = std::array::from_fn(|_| fields.next().unwrap() as u8);
                auction.submit(seat, bids).unwrap();
            }
        }
    }
    let (order, mut setup) = auction.finish(&[0, 1, 2, 3, 4, 5, 6, 7][..N + 3]).unwrap();
    let mut expected = [0; N];
    for i in 0..N {
        assert_eq!(order[i], fields.next().unwrap());
        expected[i] = fields.next().unwrap() as u8;
    }
    let normal: Vec<_> = (0..N).filter(|&i| i != 1).collect();
    for owner in normal
        .iter()
        .copied()
        .chain(normal.iter().copied().rev())
        .chain([0, 1])
        .chain((0..N).rev())
    {
        assert_eq!(setup.owner(), Some(owner));
        setup.apply(owner, setup.legal_actions()[0]).unwrap();
    }
    assert_eq!(setup.owner(), None);
    let start = setup.round_one().unwrap();
    assert_eq!(start.players.map(|p| p.points), expected);
    assert_eq!(start.leftover_coins.len(), 3);
}

#[test]
fn invalid_actions_do_not_change_auction() {
    let mut a = Auction::<2>::new(Mode::Regular).unwrap();
    a.nominate(0, Nomads).unwrap();
    assert!(a.nominate(1, Fakirs).is_err());
    a.nominate(1, Mermaids).unwrap();
    a.bid(0, Nomads, 0).unwrap();
    let before = a.clone();
    assert!(a.bid(1, Nomads, 0).is_err());
    assert!(a.bid(1, Mermaids, 41).is_err());
    assert!(a.submit(1, [1, 2]).is_err());
    assert_eq!(a, before);
    a.bid(1, Nomads, 40).unwrap();
    a.bid(0, Mermaids, 0).unwrap();
    assert_eq!(a.pending(), Vec::<usize>::new());
    assert!(a.bid(0, Nomads, 40).is_err());
    assert!(Setup::multiplayer([Nomads, Fakirs], [20; 2], &[0, 1, 2, 3, 4]).is_err());
    assert!(Setup::multiplayer([Nomads, Mermaids], [20; 2], &[0, 1, 2, 3, 3]).is_err());
}

#[test]
fn multiplayer_pass_order_spades_and_six_rounds() {
    use crate::cult::Cults;
    use crate::rounds::{IncomeContext, Phase, Rounds, Schedule, ScoringTile::*, TurnOrder};
    let schedule = Schedule::new([
        Town,
        DwellingWater,
        DwellingFire,
        StrongholdAir,
        StrongholdFire,
        TradingHouseAir,
    ])
    .unwrap();
    let mut setup = Setup::multiplayer(
        [Witches, Dwarves, Fakirs, Mermaids],
        [18, 17, 16, 15],
        &[0, 1, 2, 3, 4, 5, 6],
    )
    .unwrap();
    while let Some(owner) = setup.owner() {
        setup.apply(owner, setup.legal_actions()[0]).unwrap();
    }
    let context = [IncomeContext::default(); 4];
    let cults = Cults::new([[0, 0, 4, 0]; 4]).unwrap();
    for (policy, order) in [
        (TurnOrder::PassOrder, [1, 3, 0, 2]),
        (TurnOrder::CyclicFromFirstPasser, [1, 2, 3, 0]),
    ] {
        let mut rounds = Rounds::with_policy(&setup, schedule, policy).unwrap();
        rounds.end_turn(0).unwrap();
        let before = rounds.clone();
        assert!(rounds.pass(2, Some(6), cults, context).is_err());
        assert_eq!(rounds, before);
        for seat in [1, 3, 0, 2] {
            if rounds.owner() != Some(seat) {
                rounds.end_turn(rounds.owner().unwrap()).unwrap();
            }
            let old = rounds.card(seat).id();
            let before = rounds.clone();
            assert!(rounds.pass(seat, Some(old), cults, context).is_err());
            assert_eq!(rounds, before);
            let card = *rounds.available().keys().next().unwrap();
            rounds.pass(seat, Some(card), cults, context).unwrap();
            // The last pass adds a coin to every untaken card.
            assert_eq!(rounds.available()[&old], u8::from(seat == 2));
        }
        for seat in [1, 3, 0, 2] {
            assert_eq!(rounds.owner(), Some(seat));
            rounds.consume_reward_spades(seat, 1, context).unwrap();
        }
        assert_eq!(rounds.order(), &order);
        for round in 2..=6 {
            assert_eq!(rounds.round(), round);
            for seat in order {
                assert_eq!(rounds.owner(), Some(seat));
                assert_eq!(
                    rounds
                        .next_income(seat, cults.positions(seat), context[seat])
                        .is_some(),
                    round < 6
                );
                let card = (round != 6).then(|| *rounds.available().keys().next().unwrap());
                rounds.pass(seat, card, cults, context).unwrap();
            }
        }
        assert_eq!(rounds.phase(), Phase::Finished);
        assert!(rounds.pass_choices().is_empty());
    }
}

#[test]
fn only_one_seat_can_claim_each_cult_top() {
    use crate::{
        cult::{Cults, Track},
        power::Power,
    };
    let mut cults = Cults::new([[9, 0, 0, 0]; 5]).unwrap();
    let mut power = Power {
        one: 5,
        two: 7,
        three: 0,
    };
    let mut keys = 2;
    for (seat, expected) in [(4usize, 1), (1, 0), (0, 0)] {
        let result = cults
            .advance(seat, Track::Fire, 1, &mut keys, 0, &mut power)
            .unwrap();
        assert_eq!(result.spaces, expected);
    }
    assert_eq!(keys, 1);
    assert!(Cults::new([[10, 0, 0, 0]; 3]).is_err());
}

#[test]
fn full_games_on_all_maps() {
    use crate::{game::Game, maps::Map, random::Random, rounds::SetupDraw, setup::Faction};
    fn play<const N: usize>(factions: [Faction; N], map: Map, seed: u64) {
        let mut rng = Random(seed);
        let mut setup = Setup::on_map(
            factions,
            [20; N],
            &[0, 1, 2, 3, 4, 5, 6, 7][..N + 3],
            map.layout(),
        )
        .unwrap();
        while let Some(seat) = setup.owner() {
            let choices = setup.legal_actions();
            setup
                .apply(seat, choices[rng.index(choices.len())])
                .unwrap();
        }
        let mut g = Game::from_setup(&setup, SetupDraw::sample(seed).scoring).unwrap();
        for step in 0..1024 {
            let Some(owner) = g.decision_owner() else {
                assert_eq!(g.rounds().round(), 6);
                assert!(g.scores().is_some());
                return;
            };
            let choices = g.choices();
            assert!(!choices.is_empty(), "blocked {map:?} {seed} step {step}");
            let action = choices[rng.index(choices.len())];
            let before = g.clone();
            assert!(g.apply((owner + 1) % N, action).is_err());
            assert_eq!(g, before);
            if let Err(e) = g.apply(owner, action) {
                panic!("{map:?} {seed} step {step} seat {owner} {action:?}: {e}")
            }
        }
        panic!("game did not terminate: {map:?} {seed}");
    }
    for map in [
        Map::Base,
        Map::RevisedBase,
        Map::Lakes,
        Map::FireAndIce,
        Map::Archipelago,
        Map::Fjords,
    ] {
        for seed in 0..4 {
            play([Nomads, Engineers, Mermaids], map, seed);
            play([Cultists, Witches, ChaosMagicians, Darklings], map, seed);
            play([Auren, Fakirs, Alchemists, Swarmlings, Dwarves], map, seed);
            play([Giants, Halflings, Witches], map, seed);
        }
    }
}
