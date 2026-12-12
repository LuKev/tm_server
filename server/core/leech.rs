//! Power offers from a construction event.

use crate::{board::Hex, resources::Wallet, setup::Faction, Player};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Offer<P = Player> {
    pub to: P,
    pub from: P,
    pub source: Hex,
    amount: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Response {
    AcceptMaximum,
    Decline,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reaction<P = Player> {
    None,
    ChooseCultTrack(P),
}

fn capacity(target: Wallet) -> u64 {
    2 * u64::from(target.resources.power.one) + u64::from(target.resources.power.two)
}

impl Offer {
    pub fn new(from: Player, source: Hex, adjacent_power: u32, target: Wallet) -> Option<Self> {
        Self::for_target(from, from.other(), source, adjacent_power, target)
    }
}
impl<P: Copy> Offer<P> {
    pub fn for_target(
        from: P,
        to: P,
        source: Hex,
        adjacent_power: u32,
        target: Wallet,
    ) -> Option<Self> {
        (adjacent_power > 0 && capacity(target) > 0).then_some(Self {
            from,
            to,
            source,
            amount: adjacent_power,
        })
    }

    pub fn amount(self) -> u32 {
        self.amount
    }

    pub fn maximum(self, target: Wallet) -> u32 {
        u64::from(self.amount)
            .min(capacity(target))
            .min(target.points.max(0) as u64 + 1) as u32
    }
}

/// A failed response leaves both wallets and the active offer unchanged.
pub fn resolve(
    active: &mut Option<Offer>,
    responder: Player,
    response: Response,
    factions: [Faction; 2],
    wallets: &mut [Wallet; 2],
) -> Result<Reaction, &'static str> {
    respond(active, responder, response, factions, wallets, true)
}

/// Grant the Cultists' decline bonus only for the last response of an
/// event in which no opponent accepted.
pub(crate) fn respond<P: crate::Seat, const N: usize>(
    active: &mut Option<Offer<P>>,
    responder: P,
    response: Response,
    factions: [Faction; N],
    wallets: &mut [Wallet; N],
    last_without_acceptance: bool,
) -> Result<Reaction<P>, &'static str> {
    let offer = active.ok_or("no pending power offer")?;
    if responder != offer.to
        || responder == offer.from
        || responder.index() >= N
        || offer.from.index() >= N
    {
        return Err("wrong power leech responder");
    }
    let mut next = *wallets;
    let target = &mut next[responder.index()];
    let amount = offer.maximum(*target);
    let cultist = factions[offer.from.index()] == Faction::Cultists;
    let reaction = match response {
        Response::AcceptMaximum if amount > 0 => {
            let gained = target.resources.power.gain(amount)?;
            target.points -= gained.saturating_sub(1) as i32;
            if cultist {
                Reaction::ChooseCultTrack(offer.from)
            } else {
                Reaction::None
            }
        }
        Response::Decline
            if amount > 0
                && (cultist || factions[offer.from.index()] == Faction::Shapeshifters)
                && last_without_acceptance =>
        {
            next[offer.from.index()].resources.power.gain(1)?;
            Reaction::None
        }
        _ => Reaction::None,
    };
    *wallets = next;
    *active = None;
    Ok(reaction)
}
