use super::*;
use crate::rounds::{ScoringTile, SetupDraw};
use crate::setup::Action as Start;

type Table = Game<usize, 2>;

fn game(faction: Faction) -> Table {
    let other = if faction.color() == 3 {
        Faction::Giants
    } else {
        Faction::Witches
    };
    let mut setup = Setup::multiplayer([faction, other], [20; 2], &[0, 1, 3, 4, 9]).unwrap();
    while let Some(p) = setup.owner() {
        let action = match setup.legal_actions().first().copied().unwrap() {
            Start::BonusCard(_) => Start::BonusCard(if p == 0 { 9 } else { 1 }),
            a => a,
        };
        setup.apply(p, action).unwrap();
    }
    let mut game = Table::from_setup(&setup, SetupDraw::sample(7).scoring).unwrap();
    game.enable_promo_towns(true);
    game
}

fn choose(g: &mut Table, kind: &str) {
    let a = g
        .variant_choices()
        .into_iter()
        .find(|a| a.kind == kind)
        .unwrap();
    g.apply(g.decision_owner().unwrap(), Action::Variant(a))
        .unwrap();
}

fn pass(g: &mut Table) {
    let p = g.decision_owner().unwrap();
    g.apply(
        p,
        Action::Economic(EconomicAction::Pass(g.rounds.pass_choices()[0])),
    )
    .unwrap()
}

#[test]
fn each_faction_can_play_from_setup_to_scoring() {
    for (id, faction) in Faction::PLAYABLE.into_iter().enumerate() {
        assert_eq!(faction as usize, id + 1);
        assert_eq!(faction.allowed(false, false), id < 14);
        if id >= 14 {
            assert!(Setup::new([faction, Faction::Witches], [0, 1, 2, 3, 4]).is_err());
        }
        let mut g = game(faction);
        for _ in 0..64 {
            let Some(p) = g.decision_owner() else { break };
            let action = if g.pending_variant() {
                Action::Variant(g.variant_choices()[0])
            } else if let Some(tile) = g
                .reward_choices()
                .into_iter()
                .find(|a| matches!(a, RewardAction::Town { .. }))
            {
                Action::Reward(tile)
            } else {
                let choice = g
                    .economic_choices()
                    .into_iter()
                    .find(|a| {
                        matches!(
                            a,
                            EconomicAction::Pass(_) | EconomicAction::DiscardCultSpades(_)
                        )
                    })
                    .unwrap_or_else(|| panic!("{faction:?} stalled at {:?}", g.rounds.phase()));
                Action::Economic(choice)
            };
            g.apply(p, action)
                .unwrap_or_else(|err| panic!("{faction:?} failed {action:?}: {err}"));
        }
        assert!(g.scores().is_some(), "{faction:?} did not finish");
    }
}

#[test]
fn all_opening_actions_apply_atomically() {
    for faction in Faction::PLAYABLE.into_iter().skip(14) {
        let mut g = game(faction);
        while g.pending_variant() || !g.pending_towns().is_empty() {
            let p = g.decision_owner().unwrap();
            let choices = g.choices();
            assert!(!choices.is_empty());
            g.apply(p, choices[0]).unwrap();
        }
        assert_eq!(g.decision_owner(), Some(0));
        for a in g.choices() {
            g.clone()
                .apply(0, a)
                .unwrap_or_else(|e| panic!("{faction:?} generated {a:?}: {e}"));
        }
        let before = g.clone();
        assert!(g
            .apply(1, Action::Economic(EconomicAction::Burn(1)))
            .is_err());
        assert_eq!(g, before);
    }
}

#[test]
fn volcanoes_have_distinct_costs_and_ice_is_permanent() {
    for f in [
        Faction::Acolytes,
        Faction::Dragonlords,
        Faction::Firewalkers,
        Faction::Yetis,
    ] {
        let mut g = game(f);
        let target = *g
            .terrain
            .iter()
            .find(|(at, &t)| {
                t < 7 && t != 3 && !g.structures.contains_key(at) && g.reachable(0, **at, true)
            })
            .unwrap()
            .0;
        let home = g.home(0);
        let terrain = if home == 8 {
            g.starting_terrain(0).unwrap()
        } else {
            0
        };
        std::sync::Arc::make_mut(&mut g.terrain).insert(target, terrain);
        let before = g.wallet(0);
        g.apply(
            0,
            Action::Construction(ConstructionAction::Transform {
                at: target,
                terrain: home,
                steps: 0,
                build: false,
                skip: false,
            }),
        )
        .unwrap();
        assert_eq!(g.terrain[&target], home);
        assert_eq!(g.transform_distance(1, home, 3, 0), None);
        let after = g.wallet(0);
        match f {
            Faction::Acolytes => assert_eq!(g.cult_positions(0).into_iter().sum::<u8>(), 9),
            Faction::Dragonlords => assert_eq!(
                after.resources.power.total() + 1,
                before.resources.power.total()
            ),
            Faction::Firewalkers => assert_eq!(after.points + 4, before.points),
            Faction::Yetis => assert_eq!(after.resources.workers + 3, before.resources.workers),
            _ => unreachable!(),
        }
    }
}

#[test]
fn archivists_take_two_cards_and_treasurers_double_deposits() {
    let mut g = game(Faction::Archivists);
    g.structures
        .values_mut()
        .find(|s| s.owner == 0)
        .unwrap()
        .kind = Building::Stronghold;
    assert_eq!(g.rounds.available().len(), 4);
    pass(&mut g);
    assert_eq!(g.decision_owner(), Some(0));
    choose(&mut g, "archivistBonus");
    assert_ne!(Some(g.rounds.card(0)), g.rounds.extra_card(0));
    assert_eq!(g.rounds.available().len(), 3);

    let mut g = game(Faction::Treasurers);
    let deposit = g
        .variant_choices()
        .into_iter()
        .find(|a| a.other == 1)
        .unwrap();
    g.apply(0, Action::Variant(deposit)).unwrap();
    assert_eq!(g.treasury(0), [0, 1, 0]);
    let before = g.wallet(0).resources.workers;
    pass(&mut g);
    pass(&mut g);
    assert_eq!(g.treasury(0), [0; 3]);
    assert!(g.wallet(0).resources.workers >= before + 2);
    assert!(g.pending_deposit(0)[1] >= 2);
}

#[test]
fn promo_cards_towns_and_scoring_use_wire_ids() {
    assert_eq!(ScoringTile::PLAYABLE[4], ScoringTile::TemplePriest);
    assert_eq!(
        ScoringTile::TemplePriest.action_points(crate::rounds::ScoringAction::Temple),
        4
    );
    for (id, tile) in TownTile::PLAYABLE.into_iter().enumerate() {
        let mut g = game(Faction::Atlanteans);
        let at = g.pending_towns()[0];
        g.apply(0, Action::Reward(RewardAction::Town { at, tile }))
            .unwrap();
        assert_eq!(g.town_tiles()[&at].1 as usize, id);
        assert_eq!(
            g.key_balance(0),
            if tile == TownTile::DoubleCult { 2 } else { 1 }
        );
        assert_eq!(
            g.level(0, DevelopmentTrack::Shipping),
            u8::from(tile == TownTile::Shipping)
        );
    }
    let mut g = game(Faction::Mermaids);
    let before = g.wallet(0).points;
    pass(&mut g);
    assert_eq!(g.wallet(0).points - before, 3);
}

#[test]
fn stronghold_choices_can_be_applied() {
    for faction in Faction::PLAYABLE.into_iter().skip(14) {
        let mut g = game(faction);
        while g.pending_variant() || !g.pending_towns().is_empty() {
            let p = g.decision_owner().unwrap();
            let a = g.choices()[0];
            g.apply(p, a).unwrap();
        }
        g.structures
            .values_mut()
            .find(|s| s.owner == 0)
            .unwrap()
            .kind = Building::Stronghold;
        if faction == Faction::Conspirators {
            g.favors[0][5] = true;
        }
        let r = &mut g.rounds.wallet_mut(0).resources;
        r.power.one = 3;
        r.power.two = 2;
        r.power.three = 7;
        r.coins = 15;
        r.workers = 10;
        r.priests = 2;
        for a in g.variant_choices() {
            g.clone()
                .apply(0, Action::Variant(a))
                .unwrap_or_else(|e| panic!("{faction:?} generated {a:?}: {e}"));
        }
    }
}

#[test]
fn riverwalkers_unlock_instead_of_keeping_priest() {
    let mut g = game(Faction::Riverwalkers);
    g.rounds.wallet_mut(0).resources.power.three = 3;
    g.apply(0, Action::Power(PowerMove::Gain(PowerKind::Priest)))
        .unwrap();
    let a = g
        .variant_choices()
        .into_iter()
        .find(|v| v.kind == "unlockTerrain" && v.value == 3)
        .unwrap();
    let before = g.wallet(0).resources;
    assert_eq!(a.other, 2);
    assert!(g
        .apply(0, Action::Economic(EconomicAction::FinishTurn))
        .is_err());
    g.apply(0, Action::Variant(a)).unwrap();
    assert!(g.unlocked(0, 3));
    assert_eq!(before.coins - 2, g.wallet(0).resources.coins);
    assert_eq!(g.wallet(0).resources.priests, 0);
}

#[test]
fn priest_tile_remembers_earlier_rounds_but_excludes_sacrifices() {
    let mut g = game(Faction::Witches);
    g.rounds.wallet_mut(0).resources.priests = 2;
    for steps in [1, 3] {
        g.apply(
            0,
            Action::Priest {
                track: crate::cult::Track::Water,
                spaces: steps,
            },
        )
        .unwrap();
        g.apply(0, Action::Economic(EconomicAction::FinishTurn))
            .unwrap();
        if steps == 1 {
            pass(&mut g);
        }
    }
    assert_eq!(g.rounds.priests_sent(0), 1);
}

#[test]
fn children_final_burn_uses_two_thirds_of_bowl_two() {
    let mut g = game(Faction::ChildrenOfTheWyrm);
    while let Some(p) = g.decision_owner() {
        let a = g
            .economic_choices()
            .into_iter()
            .find(|a| {
                matches!(
                    a,
                    EconomicAction::Pass(_) | EconomicAction::DiscardCultSpades(_)
                )
            })
            .unwrap();
        g.apply(p, Action::Economic(a)).unwrap();
    }
    let r = &mut g.rounds.wallet_mut(0).resources;
    r.power.three = 0;
    r.power.two = 5;
    let expected = i64::from(r.coins + r.workers + r.priests + 3);
    assert_eq!(g.scores().unwrap()[0].resource_coins, expected);
}

#[test]
fn faction_decision_blocks_direct_economic_entry_until_resolved() {
    let mut g = game(Faction::Djinni);
    {
        assert_eq!(g.decision(), Decision::Faction(0));
        assert_eq!(g.pending_cult_steps(0), 2);
        let before = g.clone();
        assert!(g
            .apply_economic(0, EconomicAction::Pass(g.rounds.pass_choices()[0]))
            .is_err());
        assert_eq!(g, before);
        choose(&mut g, "chooseCult");
    }
    assert_eq!(g.pending_cult_steps(0), 0);
    assert_eq!(g.decision(), Decision::Main(0));
}
