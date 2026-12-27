//! Base map geometry, shared by move rules and endgame area scoring.

use std::collections::{BTreeMap, HashSet, VecDeque};

pub fn base_terrain() -> BTreeMap<Hex, u8> {
    crate::maps::Map::Base.layout().terrain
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

    /// The six distance-two hexes with two shared edge neighbors, in
    /// the same axial order as the terrain map. Water is checked separately.
    pub(crate) fn bridge_ends(self) -> impl Iterator<Item = Self> {
        [(-2, 1), (-1, -1), (-1, 2), (1, -2), (1, 1), (2, -1)]
            .into_iter()
            .filter_map(move |(q, r)| Some(Self(self.0.checked_add(q)?, self.1.checked_add(r)?)))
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
        self.can_bridge_on(a, b, |h| land.contains(&h))
    }

    pub(crate) fn can_bridge_on(&self, a: Hex, b: Hex, land: impl Fn(Hex) -> bool) -> bool {
        // The legal diagonal offsets have two common edge neighbors.
        // Straight distance-two offsets have one. Both midpoints must be river.
        a.distance(b) == 2
            && land(a)
            && land(b)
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
    // Home stops a route only when it is strictly inside that arc.
    let forward = (to + 7 - from) % 7;
    let back = 7 - forward;
    let stop = (home + 7 - from) % 7;
    let clockwise = stop == 0 || stop >= forward;
    let counter = stop <= forward;
    match requested {
        0 if clockwise && counter => Some(forward.min(back)),
        0 => Some(if clockwise { forward } else { back }),
        n if clockwise && n == forward => Some(forward),
        n if counter && n == back => Some(back),
        _ => None,
    }
}

#[cfg(test)]
#[test]
fn bridge_ends_match_distance_and_shared_neighbors_in_order() {
    for q in [i16::MIN, -1, i16::MAX] {
        for r in [i16::MIN, 0, i16::MAX] {
            let start = Hex(q, r);
            let mut expected = Vec::new();
            for x in q.saturating_sub(2)..=q.saturating_add(2) {
                for y in r.saturating_sub(2)..=r.saturating_add(2) {
                    let end = Hex(x, y);
                    if start.distance(end) == 2
                        && start.neighbors().filter(|h| h.distance(end) == 1).count() == 2
                    {
                        expected.push(end);
                    }
                }
            }
            assert_eq!(start.bridge_ends().collect::<Vec<_>>(), expected);
        }
    }
}

#[cfg(test)]
#[test]
fn routes_match_both_walks_around_the_wheel() {
    for from in 0..7 {
        for to in 0..7 {
            for home in 0..7 {
                for requested in 0..=7 {
                    let expected = if from == to {
                        (requested == 0).then_some(0)
                    } else {
                        [1i16, -1]
                            .into_iter()
                            .filter_map(|direction| {
                                for steps in 1..=6 {
                                    let next = (i16::from(from) + direction * i16::from(steps))
                                        .rem_euclid(7)
                                        as u8;
                                    if next == to {
                                        return (requested == 0 || requested == steps)
                                            .then_some(steps);
                                    }
                                    if next == home {
                                        break;
                                    }
                                }
                                None
                            })
                            .min()
                    };
                    assert_eq!(
                        terraform_steps(from, to, home, requested),
                        expected,
                        "{from} -> {to}, home {home}, requested {requested}"
                    );
                }
            }
        }
    }
}
