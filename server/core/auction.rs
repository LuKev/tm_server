//! Seats are indexed in original lobby order. Lots are in nomination order,
//! which becomes the game turn order once every faction has a holder.
use crate::setup::{Faction, Setup};
use std::cmp::Reverse;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Regular,
    Fast,
}

/// Computed from the auction ledger so completion cannot diverge from ownership.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage {
    Nominate(usize),
    Raise(usize),
    Sealed,
    Awarded,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Winner {
    pub seat: usize,
    pub faction: Faction,
    pub starting_vp: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Auction<const N: usize> {
    mode: Mode,
    lots: Vec<Faction>,
    holders: [Option<Winner>; N],
    bidder: usize,
    sealed: [Option<[u8; N]>; N],
}

impl<const N: usize> Auction<N> {
    pub fn new(mode: Mode) -> Result<Self, &'static str> {
        if !(2..=5).contains(&N) {
            return Err("expected two to five seats");
        }
        Ok(Self {
            mode,
            lots: Vec::with_capacity(N),
            holders: [None; N],
            bidder: 0,
            sealed: [None; N],
        })
    }

    pub fn nominations(&self) -> &[Faction] {
        &self.lots
    }
    pub fn holders(&self) -> &[Option<Winner>; N] {
        &self.holders
    }

    pub fn stage(&self) -> Stage {
        if self.lots.len() < N {
            Stage::Nominate(self.lots.len())
        } else if self.complete() {
            Stage::Awarded
        } else {
            match self.mode {
                Mode::Regular => Stage::Raise(self.bidder),
                Mode::Fast => Stage::Sealed,
            }
        }
    }

    pub fn pending(&self) -> Vec<usize> {
        match self.stage() {
            Stage::Nominate(i) | Stage::Raise(i) => vec![i],
            Stage::Sealed => (0..N).filter(|&i| self.sealed[i].is_none()).collect(),
            Stage::Awarded => vec![],
        }
    }

    pub fn nominate(&mut self, seat: usize, faction: Faction) -> Result<(), &'static str> {
        if self.stage() != Stage::Nominate(seat) {
            return Err("not your turn to nominate");
        }
        if self.lots.iter().any(|f| f.color() == faction.color()) {
            return Err("color already nominated");
        }
        self.lots.push(faction);
        Ok(())
    }

    pub fn bid(&mut self, seat: usize, faction: Faction, bid: u8) -> Result<(), &'static str> {
        if self.stage() != Stage::Raise(seat) {
            return Err("not your turn to bid");
        }
        let lot = self
            .lots
            .iter()
            .position(|&f| f == faction)
            .ok_or("faction not nominated")?;
        if bid > 40 || self.holders[lot].is_some_and(|w| bid <= 40 - w.starting_vp) {
            return Err("invalid bid");
        }
        self.holders[lot] = Some(Winner {
            seat,
            faction,
            starting_vp: 40 - bid,
        });
        if let Some(next) = (1..N)
            .map(|offset| (seat + offset) % N)
            .find(|&s| !self.holders.iter().flatten().any(|w| w.seat == s))
        {
            self.bidder = next;
        }
        Ok(())
    }

    /// One bid per lot in nomination order. Pending seats may submit in any order.
    pub fn submit(&mut self, seat: usize, bids: [u8; N]) -> Result<(), &'static str> {
        if self.stage() != Stage::Sealed || seat >= N || self.sealed[seat].is_some() {
            return Err("not pending a sealed bid");
        }
        if bids.iter().any(|&v| v > 40) {
            return Err("invalid bid");
        }
        self.sealed[seat] = Some(bids);
        if self.sealed.iter().all(Option::is_some) {
            let bids = self.sealed.map(Option::unwrap);
            let assignment = best_assignment(&bids);
            for (seat, lot) in assignment.into_iter().enumerate() {
                self.holders[lot] = Some(Winner {
                    seat,
                    faction: self.lots[lot],
                    starting_vp: 40 - bids[seat][lot],
                });
            }
        }
        Ok(())
    }

    pub fn complete(&self) -> bool {
        self.holders.iter().all(Option::is_some)
    }

    pub fn finish(&self, cards: &[u8]) -> Result<([usize; N], Setup<usize, N>), &'static str> {
        self.finish_on(cards, crate::maps::Map::Base.layout())
    }
    pub fn finish_on(
        &self,
        cards: &[u8],
        layout: crate::maps::Layout,
    ) -> Result<([usize; N], Setup<usize, N>), &'static str> {
        if !self.complete() {
            return Err("auction incomplete");
        }
        let winners = self.holders.map(Option::unwrap);
        let setup = Setup::on_map(
            winners.map(|w| w.faction),
            winners.map(|w| w.starting_vp),
            cards,
            layout,
        )?;
        Ok((winners.map(|w| w.seat), setup))
    }
}

// At most 5! assignments. Maximize total, then bids in seat order,
// then prefer earlier nominations for earlier seats.
fn best_assignment<const N: usize>(bids: &[[u8; N]; N]) -> [usize; N] {
    fn visit<const N: usize>(
        bids: &[[u8; N]; N],
        seat: usize,
        lots: &mut [usize; N],
        best: &mut (u16, [u8; N], Reverse<[usize; N]>),
    ) {
        if seat == N {
            let values = std::array::from_fn(|s| bids[s][lots[s]]);
            let score = values.iter().copied().map(u16::from).sum();
            *best = (*best).max((score, values, Reverse(*lots)));
            return;
        }
        for i in seat..N {
            lots.swap(seat, i);
            visit(bids, seat + 1, lots, best);
            lots.swap(seat, i);
        }
    }
    let mut best = (0, [0; N], Reverse([usize::MAX; N]));
    visit(bids, 0, &mut std::array::from_fn(|i| i), &mut best);
    let Reverse(assignment) = best.2;
    assignment
}
