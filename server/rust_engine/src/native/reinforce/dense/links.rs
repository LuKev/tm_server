//! Observer-relative connected components, shared across all factions.
//! Each river is a separate relation, never a chain of shipping links.
use super::{features, NativePosition, Position, Stage, EMBED, SPATIAL_SIZE};
use crate::{board::Hex, economy::Building};

// The base supply has fewer than 32 structures per player; power is at
// most three per building. Indices encode counts, not town thresholds.
const STRIDE: usize = 32 + 32 + 96 + 2;
pub(super) const ROWS: usize = 2 * STRIDE;

#[derive(Default, Debug, PartialEq)]
struct Group {
    buildings: usize,
    power: usize,
    sanctuary: bool,
    claimed: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use Building::*;

    #[test]
    fn touching_a_group_twice_counts_it_once_and_bridges_join_groups() {
        let pieces = vec![
            (Hex(1, 2), Dwelling, false),
            (Hex(2, 2), TradingHouse, true),
            (Hex(3, 3), Sanctuary, false),
        ];
        let at = features::index(Hex(2, 3)).unwrap();
        for bridges in [vec![], vec![(Hex(2, 2), Hex(3, 3))]] {
            let links = Links::from_pieces(pieces.clone(), &bridges);
            let twice = links.touching[features::index(Hex(1, 3)).unwrap()];
            assert_eq!(twice.count_ones(), 1);
            assert_eq!(
                links.summary(twice).buildings,
                if bridges.is_empty() { 2 } else { 3 }
            );
            let mask = links.touching[at];
            assert_eq!(mask.count_ones(), if bridges.is_empty() { 2 } else { 1 });
            assert_eq!(
                links.summary(mask),
                Group {
                    buildings: 3,
                    power: 6,
                    claimed: true,
                    sanctuary: true
                }
            );
        }
    }

    #[test]
    fn distinct_rivers_do_not_merge_their_banks() {
        let links = Links::from_pieces(
            vec![(Hex(0, 2), Dwelling, false), (Hex(4, 2), Stronghold, false)],
            &[],
        );
        let mut planes = [0u64; features::CELLS];
        for h in [Hex(1, 2), Hex(3, 2)] {
            planes[features::index(h).unwrap()] = 1 << 7;
        }
        let mut out = Vec::new();
        links.gather(Hex(2, 2), &planes, &mut out);
        let mut keys: Vec<_> = out
            .into_iter()
            .map(|i| (i - SPATIAL_SIZE) / EMBED - STRIDE)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, [1, 1, 33, 33, 65, 67]);
    }
}

pub(super) struct Links {
    touching: [u32; features::CELLS],
    groups: Vec<Group>,
}

impl Links {
    pub(super) fn encode(p: &NativePosition) -> Self {
        let me = p.decision_owner();
        let mut pieces = Vec::new();
        let mut bridges = Vec::new();
        match p.stage() {
            Stage::Setup(s) => {
                for (&h, &owner) in s.buildings() {
                    if owner == me {
                        pieces.push((h, Building::Dwelling, false));
                    }
                }
            }
            Stage::Play(g) => {
                for &h in g.terrain().keys() {
                    if let Some((owner, kind)) = g.structure(h) {
                        if owner == me {
                            pieces.push((h, kind, g.town_buildings().contains(&h)));
                        }
                    }
                }
                bridges.extend(g.bridges().iter().map(|&(edge, _)| edge));
            }
        }
        Self::from_pieces(pieces, &bridges)
    }

    fn from_pieces(mut pieces: Vec<(Hex, Building, bool)>, bridges: &[(Hex, Hex)]) -> Self {
        let mut out = Self {
            touching: [0; features::CELLS],
            groups: Vec::new(),
        };
        assert!(pieces.len() < 32);
        let mut stack = Vec::new();
        while let Some(piece) = pieces.pop() {
            let bit = 1 << out.groups.len();
            let mut group = Group::default();
            stack.push(piece);
            while let Some((h, kind, claimed)) = stack.pop() {
                group.buildings += 1;
                group.power += usize::from(kind.power());
                group.sanctuary |= kind == Building::Sanctuary;
                group.claimed |= claimed;
                let ends = bridges.iter().filter_map(|&(a, b)| {
                    if a == h {
                        Some(b)
                    } else if b == h {
                        Some(a)
                    } else {
                        None
                    }
                });
                for cell in [h]
                    .into_iter()
                    .chain(h.neighbors())
                    .chain(ends)
                    .filter_map(features::index)
                {
                    out.touching[cell] |= bit;
                }
                for i in (0..pieces.len()).rev() {
                    if out.touching[features::index(pieces[i].0).unwrap()] & bit != 0 {
                        stack.push(pieces.swap_remove(i));
                    }
                }
            }
            out.groups.push(group);
        }
        out
    }

    fn summary(&self, mut mask: u32) -> Group {
        let mut sum = Group::default();
        while mask != 0 {
            let g = &self.groups[mask.trailing_zeros() as usize];
            sum.buildings += g.buildings;
            sum.power += g.power;
            sum.sanctuary |= g.sanctuary;
            sum.claimed |= g.claimed;
            mask &= mask - 1;
        }
        sum
    }

    fn append(&self, mask: u32, start: usize, offsets: &mut Vec<usize>) {
        if mask == 0 {
            return;
        }
        let g = self.summary(mask);
        let mut add = |key| offsets.push(SPATIAL_SIZE + (start + key) * EMBED);
        add(mask.count_ones() as usize);
        add(32 + g.buildings);
        add(64 + g.power);
        if g.sanctuary {
            add(160);
        }
        if g.claimed {
            add(161);
        }
    }

    pub(super) fn gather(&self, h: Hex, planes: &[u64; features::CELLS], offsets: &mut Vec<usize>) {
        let direct = self.touching[features::index(h).unwrap()];
        self.append(direct, 0, offsets);
        // Terrain 7 is river. Plane zero (board mask) was dropped.
        for i in h.neighbors().filter_map(features::index) {
            if planes[i] & (1 << 7) != 0 && self.touching[i] & !direct != 0 {
                self.append(direct | self.touching[i], STRIDE, offsets);
            }
        }
    }
}
