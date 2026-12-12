//! Terminal scoring for the base rules profile.

use crate::board::{Board, Hex};
use crate::Outcome;
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub enum Connection {
    Shipping(u8),
    Dwarves,
    Fakirs { flight_range: u8 },
}

pub(crate) fn components(buildings: &[Hex], connected: impl Fn(Hex, Hex) -> bool) -> Vec<Vec<Hex>> {
    let mut seen = HashSet::new();
    let mut groups = Vec::new();
    for &start in buildings {
        if !seen.insert(start) {
            continue;
        }
        let mut group = vec![start];
        let mut index = 0;
        while index < group.len() {
            let h = group[index];
            index += 1;
            for &other in buildings {
                if !seen.contains(&other) && connected(h, other) {
                    seen.insert(other);
                    group.push(other);
                }
            }
        }
        groups.push(group);
    }
    groups
}

impl Board<'_> {
    pub(crate) fn connected(&self, a: Hex, b: Hex, connection: Connection) -> bool {
        if self.direct(a, b) {
            return true;
        }
        match connection {
            Connection::Dwarves => a.distance(b) <= 2,
            Connection::Fakirs { flight_range } => a.distance(b) <= u32::from(flight_range) + 1,
            Connection::Shipping(limit) => self.indirect(a, b, limit),
        }
    }

    pub fn largest_area(&self, buildings: &[Hex], connection: Connection) -> usize {
        let mut seen = HashSet::new();
        let mut largest = 0;
        for &building in buildings {
            if !seen.insert(building) {
                continue;
            }
            let mut area = 0;
            let mut frontier = vec![building];
            while let Some(position) = frontier.pop() {
                area += 1;
                for &other in buildings {
                    if !seen.contains(&other) && self.connected(position, other, connection) {
                        seen.insert(other);
                        frontier.push(other);
                    }
                }
            }
            largest = largest.max(area);
        }
        largest
    }
}

#[derive(Clone, Copy)]
pub struct PlayerScoreInput<'a> {
    pub buildings: &'a [Hex],
    pub connection: Connection,
    pub cult: [u8; 4],
    pub vp: i32,
    pub coins: u32,
    pub workers: u32,
    pub priests: u32,
    pub bowl_two: u32,
    pub bowl_three: u32,
    pub alchemist: bool,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Score {
    pub largest_area: usize,
    pub area_vp: i64,
    pub fire_ice_vp: i64,
    pub fire_ice_metric: usize,
    pub cult_vp: i64,
    pub resource_coins: i64,
    pub resource_vp: i64,
    pub total_vp: i64,
}

pub(crate) fn ranked<T: Ord, const N: usize>(values: [T; N], awards: [i64; 3]) -> [i64; N] {
    std::array::from_fn(|i| {
        let higher = values.iter().filter(|&x| x > &values[i]).count();
        let tied = values.iter().filter(|&x| x == &values[i]).count();
        awards.into_iter().skip(higher).take(tied).sum::<i64>() / tied as i64
    })
}

pub fn score<const N: usize>(board: &Board<'_>, players: [PlayerScoreInput<'_>; N]) -> [Score; N] {
    score_with_rules(board, players, [false; N], |_, _, _| false)
}

pub(crate) fn score_with_rules<const N: usize>(
    board: &Board<'_>,
    players: [PlayerScoreInput<'_>; N],
    wyrm: [bool; N],
    token_link: impl Fn(usize, Hex, Hex) -> bool,
) -> [Score; N] {
    let areas: [_; N] = std::array::from_fn(|i| {
        let p = &players[i];
        if wyrm[i] {
            components(p.buildings, |a, b| {
                board.connected(a, b, p.connection) || token_link(i, a, b)
            })
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or_default()
        } else {
            board.largest_area(p.buildings, p.connection)
        }
    });
    let area_vp = ranked(areas, [18, 12, 6]);
    let mut cult = [0; N];
    for track in 0..4 {
        let positions: [_; N] = std::array::from_fn(|i| players[i].cult[track]);
        let award = ranked(positions, [8, 4, 2]);
        for i in 0..N {
            if positions[i] > 0 {
                cult[i] += award[i];
            }
        }
    }
    std::array::from_fn(|i| {
        let p = &players[i];
        let burned = if wyrm[i] {
            (u64::from(p.bowl_two) * 2 / 3) as u32
        } else {
            p.bowl_two / 2
        };
        let coins = [p.coins, p.workers, p.priests, burned, p.bowl_three]
            .into_iter()
            .map(i64::from)
            .sum::<i64>();
        let resource_vp = coins / if p.alchemist { 2 } else { 3 };
        Score {
            largest_area: areas[i],
            area_vp: area_vp[i],
            fire_ice_metric: 0,
            fire_ice_vp: 0,
            cult_vp: cult[i],
            resource_coins: coins,
            resource_vp,
            total_vp: i64::from(p.vp) + area_vp[i] + cult[i] + resource_vp,
        }
    })
}

pub fn outcome(scores: &[Score; 2]) -> Outcome {
    use std::cmp::Ordering::*;
    match scores[0].total_vp.cmp(&scores[1].total_vp) {
        Less => Outcome::Loss,
        Equal => Outcome::Draw,
        Greater => Outcome::Win,
    }
}

#[test]
fn ties_share_only_the_prizes_in_reach() {
    assert_eq!(ranked([9, 8, 8, 8, 5], [18, 12, 6]), [18, 6, 6, 6, 0]);
    assert_eq!(ranked([1; 5], [8, 4, 2]), [2; 5]);
    assert_eq!(ranked([4, 4, 3, 3], [8, 4, 2]), [6, 6, 1, 1]);
}
