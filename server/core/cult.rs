//! Base-profile cult advancement. The turn state supplies outstanding town
//! key credit and handles any pending choice before applying a town bonus.

use crate::power::Power;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Track {
    Fire,
    Water,
    Earth,
    Air,
}

pub const TRACKS: [Track; 4] = [Track::Fire, Track::Water, Track::Earth, Track::Air];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Cults<const N: usize = 2> {
    positions: [[u8; 4]; N],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Advance {
    pub spaces: u8,
    pub charged: u32,
    pub spent_key: bool,
}

impl<const N: usize> Default for Cults<N> {
    fn default() -> Self {
        Self {
            positions: [[0; 4]; N],
        }
    }
}

impl<const N: usize> Cults<N> {
    pub fn new(positions: [[u8; 4]; N]) -> Result<Self, &'static str> {
        if positions.iter().flatten().any(|&p| p > 10)
            || (0..4).any(|i| positions.iter().filter(|p| p[i] == 10).count() > 1)
        {
            return Err("invalid cult positions");
        }
        Ok(Self { positions })
    }

    pub fn positions(&self, player: impl Into<usize>) -> [u8; 4] {
        self.positions[player.into()]
    }

    pub(crate) fn spend(&mut self, seat: usize, track: usize, n: u8) -> Result<bool, &'static str> {
        let pos = &mut self.positions[seat][track];
        let top = *pos == 10;
        *pos = pos.checked_sub(n).ok_or("insufficient cult steps")?;
        Ok(top)
    }
    pub(crate) fn swap(&mut self, seat: usize, a: usize, b: usize) -> Result<(), &'static str> {
        let mut next = self.positions;
        next[seat].swap(a, b);
        *self = Self::new(next)?;
        Ok(())
    }
    pub fn top_candidates(&self, player: impl Into<usize>, spaces: u8) -> Vec<Track> {
        let i = player.into();
        TRACKS
            .into_iter()
            .filter(|&track| {
                let t = track as usize;
                let p = self.positions[i][t];
                p < 10 && p.saturating_add(spaces) >= 10 && self.positions.iter().all(|p| p[t] < 10)
            })
            .collect()
    }

    pub fn advance(
        &mut self,
        player: impl Into<usize>,
        track: Track,
        spaces: u8,
        keys: &mut i32,
        town_credit: u32,
        power: &mut Power,
    ) -> Result<Advance, &'static str> {
        let i = player.into();
        if i >= N {
            return Err("invalid seat");
        }
        let t = track as usize;
        let before = self.positions[i][t];
        let available = i64::from(*keys) + i64::from(town_credit);
        let cap = if before == 10 || (self.positions.iter().all(|p| p[t] < 10) && available > 0) {
            10
        } else {
            9
        };
        let after = before.saturating_add(spaces).min(cap);
        let spent_key = before < 10 && after == 10;
        let new_keys = keys
            .checked_sub(i32::from(spent_key))
            .ok_or("key accounting overflow")?;
        let charge = [(3, 1), (5, 2), (7, 2), (10, 3)]
            .into_iter()
            .filter(|&(milestone, _)| before < milestone && milestone <= after)
            .map(|(_, amount)| amount)
            .sum();
        let charged = power.gain(charge)?;
        *keys = new_keys;
        self.positions[i][t] = after;
        Ok(Advance {
            spaces: after - before,
            charged,
            spent_key,
        })
    }
}
