use super::{Game, SpadeTarget};
use crate::{
    board::Hex,
    cult::{Track, TRACKS},
    economy::Building,
    setup::Faction,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum CultSource {
    Auren = 0,
    Favor = 7,
    BonusCard = 9,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpecialMove {
    Cult { source: CultSource, track: Track },
    WitchesRide(Hex),
    SwarmlingsUpgrade(Hex),
    ChaosDoubleTurn,
    GiantsTransform { at: Hex, build: bool },
    Sandstorm { at: Hex, build: bool },
    BonusSpade { first: SpadeTarget, build: bool },
}

impl SpecialMove {
    pub fn kind(self) -> u8 {
        match self {
            Self::Cult { source, .. } => source as u8,
            Self::WitchesRide(_) => 1,
            Self::SwarmlingsUpgrade(_) => 3,
            Self::ChaosDoubleTurn => 4,
            Self::GiantsTransform { .. } => 5,
            Self::Sandstorm { .. } => 6,
            Self::BonusSpade { .. } => 8,
        }
    }
}

impl<P: crate::Seat, const N: usize> Game<P, N> {
    fn special_open(&self, seat: P, action: SpecialMove) -> bool {
        self.special_open_in(seat, action, |at| self.reachable(seat, at, true))
    }

    fn special_open_in(
        &self,
        seat: P,
        action: SpecialMove,
        reachable: impl Fn(Hex) -> bool,
    ) -> bool {
        use SpecialMove::*;
        if self.used_special[seat.index()] & (1 << action.kind()) != 0 {
            return false;
        }
        let faction = self.factions[seat.index()];
        let home = faction.home();
        let stronghold = self.owns_stronghold(seat);
        match action {
            Cult { source, .. } => match source {
                CultSource::Auren => faction == Faction::Auren && stronghold,
                CultSource::Favor => self.favors(seat)[5],
                CultSource::BonusCard => self.rounds.has_card(seat, 7),
            },
            BonusSpade { first, build } => {
                self.rounds.has_card(seat, 4)
                    && self.spade_plan(seat, 1, first, None, build).is_some()
            }
            ChaosDoubleTurn => {
                faction == Faction::ChaosMagicians && stronghold && self.extra_actions == 0
            }
            WitchesRide(h) => {
                faction == Faction::Witches
                    && stronghold
                    && self.has_dwelling_supply(seat)
                    && self.terrain.get(&h) == Some(&home)
                    && !self.structures.contains_key(&h)
            }
            SwarmlingsUpgrade(h) => {
                faction == Faction::Swarmlings
                    && stronghold
                    && self.structure(h) == Some((seat, Building::Dwelling))
                    && self.income_context()[seat.index()]
                        .buildings
                        .count(Building::TradingHouse)
                        < Building::TradingHouse.supply()
            }
            GiantsTransform { at, build } | Sandstorm { at, build } => {
                let leads_to = if matches!(action, GiantsTransform { .. }) {
                    faction == Faction::Giants && reachable(at)
                } else {
                    faction == Faction::Nomads
                        && at
                            .neighbors()
                            .any(|h| self.structures.get(&h).is_some_and(|s| s.owner == seat))
                };
                stronghold
                    && self.terrain.get(&at).is_some_and(|&t| t < 7 && t != home)
                    && !self.structures.contains_key(&at)
                    && leads_to
                    && (!build
                        || self.has_dwelling_supply(seat)
                            && self
                                .wallet(seat)
                                .resources
                                .pay(Building::Dwelling.cost(faction, false))
                                .is_ok())
            }
        }
    }

    pub(super) fn special_choices(
        &self,
        seat: P,
        mut emit: impl FnMut(SpecialMove, crate::resources::Cost),
    ) {
        use SpecialMove::*;
        let free = crate::resources::Cost::default();
        for source in [CultSource::Auren, CultSource::Favor, CultSource::BonusCard] {
            if self.special_open(
                seat,
                Cult {
                    source,
                    track: Track::Fire,
                },
            ) {
                for track in TRACKS {
                    emit(Cult { source, track }, free);
                }
            }
        }
        if self.rounds.has_card(seat, 4) && self.used_special[seat.index()] & (1 << 8) == 0 {
            for (first, _, build, cost) in self.spade_placements(seat, 1) {
                emit(BonusSpade { first, build }, cost);
            }
        }
        if !self.owns_stronghold(seat) {
            return;
        }
        let faction = self.factions[seat.index()];
        if self.special_open(seat, ChaosDoubleTurn) {
            emit(ChaosDoubleTurn, free);
        }
        let giants = (faction == Faction::Giants).then(|| self.construction_reach(seat));
        let reachable = |at| giants.as_ref().is_some_and(|reach| reach(at));
        for &at in self.terrain.keys() {
            let candidates = match faction {
                Faction::Witches => [Some(WitchesRide(at)), None],
                Faction::Swarmlings => [Some(SwarmlingsUpgrade(at)), None],
                Faction::Giants => [false, true].map(|build| Some(GiantsTransform { at, build })),
                Faction::Nomads => [false, true].map(|build| Some(Sandstorm { at, build })),
                _ => break,
            };
            for action in candidates
                .into_iter()
                .flatten()
                .filter(|&a| self.special_open_in(seat, a, reachable))
            {
                let cost = match action {
                    GiantsTransform { build: true, .. } | Sandstorm { build: true, .. } => {
                        Building::Dwelling.cost(faction, false)
                    }
                    _ => free,
                };
                emit(action, cost);
            }
        }
    }

    pub(super) fn apply_special(
        &mut self,
        seat: P,
        action: SpecialMove,
    ) -> Result<(), &'static str> {
        use SpecialMove::*;
        if self.construction_owner() != Some(seat) || !self.special_open(seat, action) {
            return Err("special action is unavailable");
        }
        let mut next = self.clone();
        next.used_special[seat.index()] |= 1 << action.kind();
        match action {
            ChaosDoubleTurn => next.extra_actions = 2,
            Cult { source, track } => {
                next.bump_cult(seat, track, if source == CultSource::Auren { 2 } else { 1 })?
            }
            WitchesRide(at) => next.construct(seat, at, Building::Dwelling)?,
            SwarmlingsUpgrade(at) => next.construct(seat, at, Building::TradingHouse)?,
            GiantsTransform { at, build } | Sandstorm { at, build } => {
                let faction = self.factions[seat.index()];
                std::sync::Arc::make_mut(&mut next.terrain).insert(at, faction.home());
                if matches!(action, GiantsTransform { .. }) {
                    next.award_spades(seat, 2, true)?;
                }
                if build {
                    next.rounds
                        .wallet_mut(seat)
                        .resources
                        .pay(Building::Dwelling.cost(faction, false))?;
                    next.construct(seat, at, Building::Dwelling)?;
                }
            }
            BonusSpade { first, build } => {
                let plan = self
                    .spade_plan(seat, 1, first, None, build)
                    .ok_or("invalid bonus spade")?;
                next.execute_spades(seat, first, None, build, plan)?;
            }
        }
        if action != ChaosDoubleTurn {
            next.complete_main_action();
        }
        *self = next;
        Ok(())
    }
}
