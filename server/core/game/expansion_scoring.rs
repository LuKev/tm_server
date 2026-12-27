use super::*;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum FinalTile {
    Distance,
    StrongholdSanctuary,
    Edge,
    Cluster,
}

impl<P: crate::Seat, const N: usize> Game<P, N> {
    pub fn set_fire_ice_scoring(&mut self, name: &str) -> Result<(), &'static str> {
        self.final_tile = match name {
            "" | "none" => None,
            "distance" => Some(FinalTile::Distance),
            "stronghold_sanctuary" => Some(FinalTile::StrongholdSanctuary),
            "edge" => Some(FinalTile::Edge),
            "cluster" => Some(FinalTile::Cluster),
            _ => return Err("invalid Fire and Ice scoring tile"),
        };
        Ok(())
    }

    fn map_distance(&self, start: Hex, end: Hex) -> usize {
        let mut visited = HashSet::from([start]);
        let mut queue = VecDeque::from([(start, 0)]);
        while let Some((h, n)) = queue.pop_front() {
            if h == end {
                return n;
            }
            queue.extend(
                h.neighbors()
                    .filter(|p| self.terrain.contains_key(p) && visited.insert(*p))
                    .map(|p| (p, n + 1)),
            );
        }
        0
    }

    fn component_value(&self, seat: P, tile: FinalTile, group: &[Hex]) -> usize {
        match tile {
            FinalTile::Distance => group
                .iter()
                .enumerate()
                .flat_map(|(idx, &a)| group[..idx].iter().map(move |&b| self.map_distance(a, b)))
                .max()
                .unwrap_or_default(),
            FinalTile::StrongholdSanctuary => {
                let find = |kind| group.iter().find(|h| self.structures[h].kind == kind);
                find(Building::Stronghold)
                    .zip(find(Building::Sanctuary))
                    .map_or(0, |(&a, &b)| self.map_distance(a, b))
            }
            FinalTile::Edge => group
                .iter()
                .filter(|h| h.neighbors().any(|n| !self.terrain.contains_key(&n)))
                .count(),
            FinalTile::Cluster => crate::scoring::components(group, |a, b| {
                self.direct_for(seat, a, b)
                    || self.factions[seat.index()] == Faction::Mermaids
                        && self.town_tiles.iter().any(|(&h, &(owner, _))| {
                            owner == seat
                                && self.river.contains(&h)
                                && h.distance(a) == 1
                                && h.distance(b) == 1
                        })
            })
            .len(),
        }
    }

    pub(super) fn score_expansion(
        &self,
        board: &Board<'_>,
        inputs: &[PlayerScoreInput<'_>; N],
        scores: &mut [Score; N],
    ) {
        let Some(tile) = self.final_tile else { return };
        let metrics = self.seats.map(|p| {
            let input = &inputs[p.index()];
            crate::scoring::components(input.buildings, |a, b| {
                board.connected(a, b, input.connection) || self.direct_for(p, a, b)
            })
            .iter()
            .map(|group| self.component_value(p, tile, group))
            .max()
            .unwrap_or_default()
        });
        let awards = crate::scoring::ranked(metrics, [18, 12, 6]);
        for (i, score) in scores.iter_mut().enumerate() {
            if metrics[i] == 0 {
                continue;
            }
            score.fire_ice_metric = metrics[i];
            score.fire_ice_vp = awards[i];
            score.total_vp += awards[i];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expansion_scores_rank_positive_components_only() {
        let draw = crate::rounds::SetupDraw::sample(5);
        let mut setup = Setup::multiplayer(
            [Faction::Witches, Faction::Giants],
            [20; 2],
            &[0, 1, 2, 3, 4],
        )
        .unwrap();
        while let Some(p) = setup.owner() {
            setup.apply(p, setup.legal_actions()[0]).unwrap();
        }
        let mut game = Game::from_setup(&setup, draw.scoring).unwrap();
        let a = Hex(0, 0);
        let b = Hex(2, 0);
        let c = Hex(0, 2);
        game.terrain =
            std::sync::Arc::new(BTreeMap::from([(a, 3), (Hex(1, 0), 7), (b, 3), (c, 5)]));
        game.structures = BTreeMap::from([
            (
                a,
                Structure {
                    owner: 0,
                    kind: Building::Stronghold,
                },
            ),
            (
                b,
                Structure {
                    owner: 0,
                    kind: Building::Sanctuary,
                },
            ),
            (
                c,
                Structure {
                    owner: 1,
                    kind: Building::Dwelling,
                },
            ),
        ]);
        game.river = std::sync::Arc::new(HashSet::from([Hex(1, 0)]));
        game.development[0]
            .free_shipping(game.rounds.wallet_mut(0))
            .unwrap();
        while let Some(p) = game.decision_owner() {
            let choice = game
                .economic_choices()
                .into_iter()
                .find(|c| {
                    matches!(
                        c,
                        EconomicAction::Pass(_) | EconomicAction::DiscardCultSpades(_)
                    )
                })
                .unwrap();
            game.apply(p, Action::Economic(choice)).unwrap();
        }
        let base = game.scores().unwrap();
        for (name, second) in [
            ("distance", 0),
            ("stronghold_sanctuary", 0),
            ("edge", 12),
            ("cluster", 12),
        ] {
            game.set_fire_ice_scoring(name).unwrap();
            let scores = game.scores().unwrap();
            assert_eq!(scores[0].fire_ice_metric, 2);
            assert_eq!(scores[0].total_vp - base[0].total_vp, 18);
            assert_eq!(scores[1].fire_ice_vp, second);
        }
        game.bridges.push(((a, b), 0));
        assert_eq!(game.scores().unwrap()[0].fire_ice_vp, 15);
        game.set_fire_ice_scoring("").unwrap();
        assert_eq!(game.scores().unwrap(), base);
    }
}
