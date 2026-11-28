//! Terminal scoring for the existing two-player base rules profile.

use crate::board::{Board, Hex};
use crate::Outcome;
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub enum Connection {
    Shipping(u8),
    Dwarves,
    Fakirs { flight_range: u8 },
}

impl Board<'_> {
    fn connected(&self, a: Hex, b: Hex, connection: Connection) -> bool {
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
    pub cult_vp: i64,
    pub resource_coins: i64,
    pub resource_vp: i64,
    pub total_vp: i64,
}

fn ranked<T: Ord>(a: T, b: T, first: i64, second: i64) -> [i64; 2] {
    use std::cmp::Ordering::*;
    match a.cmp(&b) {
        Less => [second, first],
        Equal => [(first + second) / 2; 2],
        Greater => [first, second],
    }
}

pub fn score(board: &Board<'_>, players: [PlayerScoreInput<'_>; 2]) -> [Score; 2] {
    let areas = std::array::from_fn::<_, 2, _>(|i| {
        board.largest_area(players[i].buildings, players[i].connection)
    });
    let area_vp = ranked(areas[0], areas[1], 18, 12);
    let mut cult = [0, 0];
    for track in 0..4 {
        let a = players[0].cult[track];
        let b = players[1].cult[track];
        let award = match (a, b) {
            (0, 0) => [0, 0],
            (0, _) => [0, 8],
            (_, 0) => [8, 0],
            _ => ranked(a, b, 8, 4),
        };
        for i in 0..2 {
            cult[i] += award[i];
        }
    }
    std::array::from_fn(|i| {
        let p = &players[i];
        let coins = [p.coins, p.workers, p.priests, p.bowl_two / 2, p.bowl_three]
            .into_iter()
            .map(i64::from)
            .sum::<i64>();
        let resource_vp = coins / if p.alchemist { 2 } else { 3 };
        Score {
            largest_area: areas[i],
            area_vp: area_vp[i],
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
