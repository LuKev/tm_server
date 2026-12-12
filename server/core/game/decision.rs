//! Interrupts suspend a turn without changing the underlying round owner.
//! Keep the projection derived so it also works on replayed and cloned positions.
use super::{Game, Phase};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decision<P> {
    Leech(P),
    Faction(P),
    Reward(P),
    CultSpades(P),
    Main(P),
    FreeActions(P),
    Finished,
}

impl<P: crate::Seat, const N: usize> Game<P, N> {
    pub fn decision(&self) -> Decision<P> {
        use Decision::*;
        if let Some(offer) = self.obligations.leech {
            return Leech(offer.to);
        }
        if let Some(p) = self.variant_owner() {
            // The initial Atlantean town uses the shared town-tile action.
            return if self.variants[p.index()].town {
                Reward(p)
            } else {
                Faction(p)
            };
        }
        match self.rounds.owner() {
            None => Finished,
            Some(p) if self.obligations.blocking() => Reward(p),
            Some(p) if matches!(self.rounds.phase(), Phase::CultSpades { .. }) => CultSpades(p),
            Some(p) if self.after_main_action => FreeActions(p),
            Some(p) => Main(p),
        }
    }

    pub fn decision_owner(&self) -> Option<P> {
        use Decision::*;
        match self.decision() {
            Leech(p) | Faction(p) | Reward(p) | CultSpades(p) | Main(p) | FreeActions(p) => Some(p),
            Finished => None,
        }
    }

    pub fn pending_variant(&self) -> bool {
        matches!(self.decision(), Decision::Faction(_))
    }
}

#[cfg(any(test, debug_assertions))]
impl<P: crate::Seat, const N: usize> Game<P, N> {
    pub(super) fn assert_invariants(&self) {
        self.rounds.assert_invariants();
        assert!(self.extra_actions <= 2 && (!self.after_main_action || self.extra_actions == 0));
        assert!(self.obligations.queued.is_empty() || self.obligations.leech.is_some());
        assert!(self
            .town_buildings
            .iter()
            .all(|h| self.structures.contains_key(h)));
        assert!(self.town_members().all(
            |group| !group.is_empty() && group.iter().all(|h| self.structures.contains_key(h))
        ));
        for (i, seat) in self.seats.into_iter().enumerate() {
            assert_eq!(i, seat.index());
            assert!(self.bridges.iter().filter(|&&(_, p)| p == seat).count() <= 3);
        }
        for track in 0..4 {
            for (slot, cap) in [3, 1].into_iter().enumerate() {
                assert!(
                    self.cult_priests
                        .iter()
                        .map(|counts| counts[track][slot])
                        .sum::<u8>()
                        <= cap
                );
            }
        }
        if matches!(self.decision(), Decision::Finished) {
            assert!(!self.obligations.blocking());
        }
    }
}
