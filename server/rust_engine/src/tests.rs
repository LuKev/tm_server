use crate::exact::{solve, Limits};
use crate::search::{search_batch, Config, Evaluation, Evaluator, Request};
use crate::{Outcome, Player, Position};

#[test]
fn native_search_completes_and_replays_a_game_from_seeded_setup() {
    use crate::{
        position::{Move, NativePosition},
        self_play,
        setup::Faction,
    };
    struct Uniform;
    impl Evaluator<NativePosition> for Uniform {
        fn evaluate(
            &mut self,
            requests: &[Request<'_, NativePosition>],
        ) -> Result<Vec<Evaluation>, String> {
            Ok(requests
                .iter()
                .map(|r| Evaluation {
                    logits: vec![0.0; r.actions.len()],
                    value: 0.0,
                })
                .collect())
        }
    }
    let start = NativePosition::sample([Faction::Witches, Faction::Engineers], 44).unwrap();
    let config = Config {
        simulations: 2,
        c_puct: 1.5,
        seed: 31,
        root_noise: None,
    };
    let result = self_play::play(
        &[self_play::Game {
            start: start.clone(),
            seed: 29,
        }],
        config,
        1.0,
        1200,
        &mut Uniform,
        &|| false,
    )
    .unwrap();
    let game = &result[0];
    assert!(game.steps.len() > 18);
    assert!(game.steps.iter().any(|step| matches!(
        step.actions[step.chosen],
        Move::Play(crate::game::Action::Construction(_))
    )));
    assert!(game.terminal.legal_actions().is_empty());
    game.verify(&start, 2).unwrap();
    for step in &game.steps {
        for &action in &step.actions {
            assert_eq!(Move::from_bytes(action.bytes()), Some(action));
            let mut malformed = action.bytes();
            malformed[15] = 1;
            assert!(Move::from_bytes(malformed).is_none());
        }
    }
}

#[test]
fn native_setup_draw_is_deterministic_and_obeys_the_competition_pool() {
    use crate::rounds::{Schedule, ScoringTile, SetupDraw};
    use std::collections::HashSet;
    let mut scoring = HashSet::new();
    let mut bonuses = HashSet::new();
    for seed in 0..1024 {
        let draw = SetupDraw::sample(seed);
        assert_eq!(draw, SetupDraw::sample(seed));
        let tiles = draw.scoring.tiles();
        assert_eq!(Schedule::new(tiles), Ok(draw.scoring));
        assert!(!tiles[4..].contains(&ScoringTile::Spades));
        scoring.extend(tiles.map(|t| t as u8));
        assert!(draw.cards.iter().all(|&c| c < 9));
        assert_eq!(draw.cards.into_iter().collect::<HashSet<_>>().len(), 5);
        bonuses.extend(draw.cards);
    }
    assert_eq!((scoring.len(), bonuses.len()), (8, 9));
}

#[test]
fn leech_uses_actual_capacity_affordability_and_consumes_the_offer_once() {
    use crate::{
        board::Hex,
        leech::{resolve, Offer, Reaction, Response},
        power::Power,
        resources::{Resources, Wallet},
        setup::Faction,
    };
    let players = [Faction::Cultists, Faction::Alchemists];
    for one in 0..=12 {
        for two in 0..=12 - one {
            for points in -2..=6 {
                for adjacent in 0..=8 {
                    for answer in [Response::AcceptMaximum, Response::Decline] {
                        let mut wallets = [
                            Wallet {
                                resources: players[0].starting_player().resources,
                                points: 20,
                            },
                            Wallet {
                                resources: Resources {
                                    power: Power {
                                        one,
                                        two,
                                        three: 12 - one - two,
                                    },
                                    ..Resources::default()
                                },
                                points,
                            },
                        ];
                        let mut offer = Offer::new(Player::First, Hex(0, 0), adjacent, wallets[1]);
                        let saved = (offer, wallets);
                        let gain = adjacent.min(2 * one + two).min(points.max(0) as u32 + 1);
                        assert!(
                            resolve(&mut offer, Player::First, answer, players, &mut wallets)
                                .is_err()
                        );
                        assert_eq!((offer, wallets), saved);
                        if gain == 0 {
                            assert!(offer.is_none());
                            continue;
                        }
                        assert_eq!(offer.unwrap().maximum(wallets[1]), gain);
                        let reaction =
                            resolve(&mut offer, Player::Second, answer, players, &mut wallets)
                                .unwrap();
                        assert!(offer.is_none());
                        match answer {
                            Response::AcceptMaximum => {
                                assert_eq!(wallets[1].points, points - (gain - 1) as i32);
                                assert_eq!(wallets[1].resources.power.total(), 12);
                                assert_eq!(reaction, Reaction::ChooseCultTrack(Player::First));
                            }
                            Response::Decline => {
                                assert_eq!(wallets[1], saved.1[1]);
                                assert_eq!(
                                    wallets[0].resources.power.one + 1,
                                    saved.1[0].resources.power.one
                                );
                                assert_eq!(reaction, Reaction::None);
                            }
                        }
                        let resolved = wallets;
                        assert!(
                            resolve(&mut offer, Player::Second, answer, players, &mut wallets)
                                .is_err()
                        );
                        assert_eq!(wallets, resolved);
                    }
                }
            }
        }
    }
}

#[derive(Clone)]
struct Graph<'a> {
    node: usize,
    owners: &'a [Player],
    edges: &'a [&'a [usize]],
    first_outcomes: &'a [Option<Outcome>],
}

impl Position for Graph<'_> {
    type Action = usize;
    fn decision_owner(&self) -> Player {
        self.owners[self.node]
    }
    fn key(&self) -> [u8; 16] {
        (self.node as u128).to_le_bytes()
    }
    fn legal_actions(&self) -> Vec<usize> {
        self.edges[self.node].to_vec()
    }
    fn action_key(action: &usize) -> Vec<u8> {
        action.to_le_bytes().to_vec()
    }
    fn apply(&mut self, action: &usize) -> Result<(), String> {
        if !self.edges[self.node].contains(action) {
            return Err("illegal edge".into());
        }
        self.node = *action;
        Ok(())
    }
    fn outcome(&self, owner: Player) -> Option<Outcome> {
        self.first_outcomes[self.node].map(|v| match (owner, v) {
            (Player::Second, Outcome::Win) => Outcome::Loss,
            (Player::Second, Outcome::Loss) => Outcome::Win,
            (_, v) => v,
        })
    }
}

#[test]
fn native_setup_starts_every_compatible_ordered_faction_pair() {
    use crate::setup::{Action, Faction, Setup};
    let mut accepted = 0;
    for a in Faction::ALL {
        for b in Faction::ALL {
            let Ok(mut setup) = Setup::new([a, b], [0, 1, 2, 3, 4]) else {
                continue;
            };
            accepted += 1;
            assert!(setup.round_one().is_err());
            let mut decisions = 0;
            while let Some(owner) = setup.owner() {
                let legal = setup.legal_actions();
                let chosen = legal[0];
                let other = match owner {
                    Player::First => Player::Second,
                    Player::Second => Player::First,
                };
                let wrong_phase = match chosen {
                    Action::Dwelling(_) => Action::BonusCard(0),
                    Action::BonusCard(_) => Action::Dwelling(crate::board::Hex(0, 0)),
                };
                assert!(setup.apply(other, chosen).is_err());
                assert!(setup.apply(owner, wrong_phase).is_err());
                assert_eq!(setup.owner(), Some(owner));
                assert_eq!(setup.legal_actions(), legal);
                setup.apply(owner, chosen).unwrap();
                assert!(!setup.legal_actions().contains(&chosen));
                decisions += 1;
                assert!(decisions <= 7);
            }
            assert!(setup.legal_actions().is_empty());
            let round = setup.round_one().unwrap();
            assert_eq!(round.opener, Player::First);
            assert_eq!(round.leftover_coins.len(), 3);
            for player in round.players {
                assert_eq!(player.resources.power.total(), 12);
                assert_eq!(player.points, 20);
            }
        }
    }
    assert_eq!(accepted, 168);
    assert!(Setup::new([Faction::Witches, Faction::Giants], [0, 1, 2, 3, 3]).is_err());
    assert!(Setup::new([Faction::Witches, Faction::Giants], [0, 1, 2, 3, 9]).is_err());
}

#[test]
fn exact_matches_unpruned_enumeration_across_owners_and_outcomes() {
    use Outcome::{Draw, Loss, Win};
    use Player::{First, Second};
    let edges: &[&[usize]] = &[&[1, 2], &[3, 4], &[4, 5], &[], &[], &[]];
    for owner1 in [First, Second] {
        for owner2 in [First, Second] {
            for a in [Loss, Draw, Win] {
                for b in [Loss, Draw, Win] {
                    for c in [Loss, Draw, Win] {
                        let p = Graph {
                            node: 0,
                            owners: &[First, owner1, owner2, First, Second, First],
                            edges,
                            first_outcomes: &[None, None, None, Some(a), Some(b), Some(c)],
                        };
                        let expected = [
                            if owner1 == First { a.max(b) } else { a.min(b) },
                            if owner2 == First { b.max(c) } else { b.min(c) },
                        ];
                        let full = solve(
                            &p,
                            Limits {
                                nodes: 20,
                                depth: 3,
                            },
                            &|| false,
                        )
                        .unwrap();
                        assert_eq!(
                            full.actions,
                            vec![(1, Some(expected[0])), (2, Some(expected[1]))]
                        );
                        for budget in 1..=7 {
                            let limited = solve(
                                &p,
                                Limits {
                                    nodes: budget,
                                    depth: 3,
                                },
                                &|| false,
                            )
                            .unwrap();
                            assert!(limited.nodes <= budget);
                            for ((_, result), truth) in limited.actions.iter().zip(expected) {
                                assert!(result.is_none() || *result == Some(truth));
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn exact_prunes_only_when_an_extremum_proves_the_outcome() {
    let p = Graph {
        node: 0,
        owners: &[Player::First; 4],
        edges: &[&[1], &[2, 3], &[], &[3]],
        first_outcomes: &[None, None, Some(Outcome::Win), None],
    };
    let r = solve(
        &p,
        Limits {
            nodes: 2,
            depth: 10,
        },
        &|| false,
    )
    .unwrap();
    assert_eq!(r.actions, vec![(1, Some(Outcome::Win))]);
    assert_eq!(r.cutoffs, 0);
    let r = solve(
        &p,
        Limits {
            nodes: 20,
            depth: 1,
        },
        &|| false,
    )
    .unwrap();
    assert_eq!(r.actions, vec![(1, None)]);
    let p = Graph {
        first_outcomes: &[None, None, Some(Outcome::Draw), None],
        ..p
    };
    let r = solve(
        &p,
        Limits {
            nodes: 20,
            depth: 10,
        },
        &|| false,
    )
    .unwrap();
    assert_eq!(r.actions, vec![(1, None)]);
    assert!(r.cutoffs > 0);
    assert!(solve(
        &p,
        Limits {
            nodes: 2,
            depth: 10
        },
        &|| true
    )
    .is_err());
}

#[derive(Default)]
struct Fixed {
    rows: usize,
}

impl Evaluator<Graph<'_>> for Fixed {
    fn evaluate(&mut self, batch: &[Request<'_, Graph<'_>>]) -> Result<Vec<Evaluation>, String> {
        self.rows += batch.len();
        Ok(batch
            .iter()
            .map(|req| Evaluation {
                logits: vec![0.0; req.actions.len()],
                value: 0.5,
            })
            .collect())
    }
}

#[test]
fn batched_cache_compares_sorted_actions_even_on_equal_position_keys() {
    let root = |edges| Graph {
        node: 0,
        owners: &[Player::First],
        edges,
        first_outcomes: &[None],
    };
    let config = Config {
        simulations: 0,
        c_puct: 1.5,
        seed: 0,
        root_noise: None,
    };
    let mut evaluator = Fixed::default();
    let results = search_batch(
        &[root(&[&[2, 1]]), root(&[&[1, 2]]), root(&[&[1]])],
        config,
        &[],
        &mut evaluator,
        &|| false,
    )
    .unwrap();
    assert_eq!(evaluator.rows, 2);
    for (result, expected) in results.iter().zip([&[1, 2][..], &[1, 2], &[1]]) {
        assert!(result
            .choices
            .iter()
            .map(|c| c.action)
            .eq(expected.iter().copied()));
    }
    assert!(
        search_batch(&[root(&[&[1, 2, 1]])], config, &[], &mut evaluator, &|| {
            false
        },)
        .is_err()
    );
    assert_eq!(evaluator.rows, 2);
}

#[test]
fn search_backups_use_owners_and_batched_roots_deduplicate_evaluations() {
    use Player::{First, Second};
    for owner in [First, Second] {
        let graph = Graph {
            node: 0,
            owners: &[First, owner, Second],
            edges: &[&[1], &[2], &[]],
            first_outcomes: &[None, None, Some(Outcome::Win)],
        };
        let mut evaluator = Fixed::default();
        let r = search_batch(
            &[graph.clone(), graph],
            Config {
                simulations: 2,
                c_puct: 1.5,
                seed: 0,
                root_noise: None,
            },
            &[],
            &mut evaluator,
            &|| false,
        )
        .unwrap();
        for root in r {
            assert_eq!(root.choices[0].visits, 2);
            assert_eq!(root.choices[0].reply, Some(2));
            assert_eq!(root.choices[0].q, if owner == First { 0.75 } else { 0.25 });
            assert_eq!(root.visit_policy(f64::MIN_POSITIVE).unwrap(), vec![1.0]);
        }
        assert_eq!(evaluator.rows, 2);
    }
}

#[test]
fn equal_budget_searches_keep_the_root_agent_through_owner_changes() {
    use crate::self_play::{play_by_owner, Evaluators, Game};
    use Player::{First, Second};
    struct Trace<'a>(&'a mut Vec<usize>);
    impl Evaluator<Graph<'_>> for Trace<'_> {
        fn evaluate(
            &mut self,
            batch: &[Request<'_, Graph<'_>>],
        ) -> Result<Vec<Evaluation>, String> {
            self.0.extend(batch.iter().map(|r| r.position.node));
            Fixed::default().evaluate(batch)
        }
    }
    let config = Config {
        simulations: 2,
        c_puct: 1.5,
        seed: 31,
        root_noise: None,
    };
    let graph = Graph {
        node: 0,
        owners: &[First, First, Second, First],
        edges: &[&[1], &[2], &[3], &[]],
        first_outcomes: &[None, None, None, Some(Outcome::Win)],
    };
    let (mut first, mut second) = (Vec::new(), Vec::new());
    play_by_owner(
        &[Game {
            start: graph,
            seed: 1,
        }],
        [config; 2],
        0.0,
        3,
        Evaluators::ByOwner([Trace(&mut first), Trace(&mut second)]),
        &|| false,
    )
    .unwrap();
    // Seat one evaluates both continuations into seat two's decision.
    assert_eq!(first, [0, 1, 2, 1, 2]);
    assert_eq!(second, [2]);
}

#[test]
fn self_play_labels_the_decision_owner_and_rejects_truncation() {
    use crate::self_play::{play, Game};
    let graph = Graph {
        node: 0,
        owners: &[Player::First, Player::Second, Player::First],
        edges: &[&[1], &[2], &[]],
        first_outcomes: &[None, None, Some(Outcome::Win)],
    };
    let games = [Game {
        start: graph,
        seed: 1,
    }];
    let config = Config {
        simulations: 2,
        c_puct: 1.5,
        seed: 10,
        root_noise: None,
    };
    let mut trajectories = play(&games, config, 1.0, 2, &mut Fixed::default(), &|| false).unwrap();
    let replay = &trajectories[0];
    assert_eq!(replay.target(0), Some(Outcome::Win));
    assert_eq!(replay.target(1), Some(Outcome::Loss));
    assert_eq!(replay.steps[0].next_key, replay.steps[1].position.key());
    assert_eq!(replay.steps[1].next_key, replay.terminal.key());
    replay.verify(&games[0].start, 2).unwrap();
    trajectories[0].steps[1].owner = Player::First;
    assert!(trajectories[0].verify(&games[0].start, 2).is_err());
    assert!(play(&games, config, 1.0, 1, &mut Fixed::default(), &|| false).is_err());
}

#[test]
fn terminal_roots_skip_evaluation_and_are_not_games() {
    let terminal = Graph {
        node: 0,
        owners: &[Player::Second],
        edges: &[&[]],
        first_outcomes: &[Some(Outcome::Win)],
    };
    let mut evaluator = Fixed::default();
    let result = search_batch(
        std::slice::from_ref(&terminal),
        Config {
            simulations: 2,
            c_puct: 1.5,
            seed: 0,
            root_noise: None,
        },
        &[],
        &mut evaluator,
        &|| false,
    )
    .unwrap();
    assert_eq!(evaluator.rows, 0);
    assert_eq!(result[0].root_value, -1.0);
    assert!(result[0].choices.is_empty());
    let trajectory = crate::self_play::Trajectory {
        seed: 0,
        steps: vec![],
        terminal: terminal.clone(),
        first_outcome: Outcome::Win,
    };
    assert!(trajectory.verify(&terminal, 2).is_err());
}

#[test]
fn joint_loss_gradients_match_central_finite_differences() {
    use crate::objective::joint_loss;
    let (logits, visits, value) = ([1.0, -0.5, 0.0], [3, 0, 1], -0.5);
    let loss = joint_loss(&logits, &visits, value, Outcome::Win).unwrap();
    assert_eq!(loss.value, 2.25);
    assert_eq!(loss.value_gradient, -3.0);
    assert!(loss.logit_gradient.iter().sum::<f64>().abs() < 1e-12);
    let epsilon = 1e-3f32;
    for (i, gradient) in loss.logit_gradient.iter().enumerate() {
        let (mut high, mut low) = (logits, logits);
        high[i] += epsilon;
        low[i] -= epsilon;
        let high_loss = joint_loss(&high, &visits, value, Outcome::Win).unwrap();
        let low_loss = joint_loss(&low, &visits, value, Outcome::Win).unwrap();
        let numeric = (high_loss.policy - low_loss.policy) / f64::from(high[i] - low[i]);
        assert!((numeric - gradient).abs() < 1e-6);
    }
    assert!(joint_loss(&logits, &[0, 0, 0], value, Outcome::Win).is_err());
}

#[test]
fn power_batch_transitions_match_single_token_operations() {
    use crate::power::Power;
    for one in 0..=12 {
        for two in 0..=12 - one {
            for three in 0..=12 - one - two {
                let start = Power { one, two, three };
                for amount in 0..=24 {
                    let mut expected = start;
                    let mut charged = 0;
                    for _ in 0..amount {
                        if expected.one > 0 {
                            expected.one -= 1;
                            expected.two += 1;
                        } else if expected.two > 0 {
                            expected.two -= 1;
                            expected.three += 1;
                        } else {
                            break;
                        }
                        charged += 1;
                    }
                    let mut actual = start;
                    assert_eq!(actual.gain(amount), Ok(charged));
                    assert_eq!(actual, expected);
                    assert_eq!(actual.total(), start.total());
                    actual = start;
                    if actual.spend(amount).is_ok() {
                        assert_eq!(actual.total(), start.total());
                    } else {
                        assert_eq!(actual, start);
                    }
                    actual = start;
                    if actual.burn(amount).is_ok() {
                        assert_eq!(actual.total() + u64::from(amount), start.total());
                    } else {
                        assert_eq!(actual, start);
                    }
                }
            }
        }
    }
}

#[test]
fn rejected_conversion_never_leaves_partial_changes() {
    use crate::power::Power;
    use crate::resources::{Conversion, Cost, Resources};
    let before = Resources {
        coins: 5,
        workers: 3,
        priests: 2,
        power: Power {
            one: 2,
            two: 4,
            three: 6,
        },
    };
    let mut resources = before;
    let mut vp = 20;
    assert!(resources
        .convert(&mut vp, Conversion::PowerToPriests, 1, 0, false)
        .is_err());
    assert!(resources
        .convert(&mut vp, Conversion::AlchemistCoinsToPoints, 3, 0, true)
        .is_err());
    assert!(resources
        .convert(&mut vp, Conversion::AlchemistPointsToCoins, 1, 0, false)
        .is_err());
    assert!(resources
        .pay(Cost {
            coins: 5,
            workers: 3,
            priests: 2,
            power: 7
        })
        .is_err());
    assert_eq!((resources, vp), (before, 20));
    resources
        .convert(&mut vp, Conversion::PowerToPriests, 1, 1, false)
        .unwrap();
    assert_eq!(resources.priests, 3);
    assert_eq!(
        resources.power,
        Power {
            one: 7,
            two: 4,
            three: 1
        }
    );
}
