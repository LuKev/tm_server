//! Base map geometry, shared by move rules and endgame area scoring.

use std::collections::{BTreeMap, HashSet, VecDeque};

pub fn base_terrain() -> BTreeMap<Hex, u8> {
    // Terrain wheel IDs 0–6 and river 7, in offset rows of the base board.
    let rows: [&[u8]; 9] = [
        &[0, 4, 3, 2, 6, 5, 0, 1, 5, 3, 2, 5, 1],
        &[6, 7, 7, 0, 1, 7, 7, 6, 1, 7, 7, 6],
        &[7, 7, 1, 7, 4, 7, 3, 7, 3, 7, 4, 7, 7],
        &[3, 2, 6, 7, 7, 5, 2, 7, 5, 7, 5, 0],
        &[1, 0, 5, 2, 1, 0, 4, 6, 7, 7, 3, 1, 2],
        &[4, 3, 7, 7, 6, 3, 7, 7, 7, 0, 4, 0],
        &[7, 7, 7, 4, 7, 5, 7, 3, 7, 6, 1, 2, 6],
        &[6, 2, 0, 7, 7, 7, 2, 1, 7, 4, 0, 4],
        &[5, 1, 4, 2, 5, 3, 6, 0, 4, 7, 2, 3, 5],
    ];
    rows.into_iter()
        .enumerate()
        .flat_map(|(r, row)| {
            row.iter()
                .enumerate()
                .map(move |(col, &terrain)| (Hex(col as i16 - r as i16 / 2, r as i16), terrain))
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Hex(pub i16, pub i16);

impl Hex {
    pub fn distance(self, other: Self) -> u32 {
        let q = i32::from(self.0) - i32::from(other.0);
        let r = i32::from(self.1) - i32::from(other.1);
        q.unsigned_abs()
            .max(r.unsigned_abs())
            .max((q + r).unsigned_abs())
    }

    pub fn neighbors(self) -> impl Iterator<Item = Self> {
        [(1, 0), (1, -1), (0, -1), (-1, 0), (-1, 1), (0, 1)]
            .into_iter()
            .filter_map(move |(q, r)| Some(Self(self.0.checked_add(q)?, self.1.checked_add(r)?)))
    }
}

pub struct Board<'a> {
    pub river: &'a HashSet<Hex>,
    pub bridges: &'a [(Hex, Hex)],
}

impl Board<'_> {
    pub fn has_bridge(&self, a: Hex, b: Hex) -> bool {
        self.bridges
            .iter()
            .any(|&(x, y)| (x, y) == (a, b) || (x, y) == (b, a))
    }

    pub fn direct(&self, a: Hex, b: Hex) -> bool {
        a.distance(b) == 1 || self.has_bridge(a, b)
    }

    pub fn indirect(&self, a: Hex, b: Hex, limit: u8) -> bool {
        if limit == 0 || self.direct(a, b) || self.river.contains(&a) || self.river.contains(&b) {
            return false;
        }
        let mut seen = HashSet::new();
        let mut frontier: VecDeque<_> = a
            .neighbors()
            .filter(|h| self.river.contains(h) && seen.insert(*h))
            .map(|h| (h, 1))
            .collect();
        while let Some((position, depth)) = frontier.pop_front() {
            if position.distance(b) == 1 {
                return true;
            }
            if depth < limit {
                frontier.extend(
                    position
                        .neighbors()
                        .filter(|h| self.river.contains(h) && seen.insert(*h))
                        .map(|h| (h, depth + 1)),
                );
            }
        }
        false
    }

    pub fn can_bridge(&self, a: Hex, b: Hex, land: &HashSet<Hex>) -> bool {
        // The legal diagonal offsets have two common edge neighbors.
        // Straight distance-two offsets have one. Both midpoints must be river.
        a.distance(b) == 2
            && land.contains(&a)
            && land.contains(&b)
            && !self.river.contains(&a)
            && !self.river.contains(&b)
            && !self.has_bridge(a, b)
            && a.neighbors()
                .filter(|h| h.distance(b) == 1 && self.river.contains(h))
                .count()
                == 2
    }
}

/// Inputs are the seven land terrains in wheel order, encoded as 0..=6.
/// A route ends upon reaching home or its destination, whichever comes first.
pub fn terraform_steps(from: u8, to: u8, home: u8, requested: u8) -> Option<u8> {
    if from > 6 || to > 6 || home > 6 || requested > 6 {
        return None;
    }
    if from == to {
        return (requested == 0).then_some(0);
    }
    [1i16, -1]
        .into_iter()
        .filter_map(|direction| {
            for steps in 1..=6 {
                let next = (i16::from(from) + direction * i16::from(steps)).rem_euclid(7) as u8;
                if next == to {
                    return (requested == 0 || requested == steps).then_some(steps);
                }
                if next == home {
                    break;
                }
            }
            None
        })
        .min()
}
