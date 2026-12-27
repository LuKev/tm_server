use super::Game;
use crate::{board::Hex, economy::DevelopmentTrack, Player};

pub(super) fn hex(out: &mut Vec<u8>, h: Hex) {
    out.extend(h.0.to_le_bytes());
    out.extend(h.1.to_le_bytes());
}

impl Game {
    pub(crate) fn encode_state(&self, out: &mut Vec<u8>) {
        out.extend(self.factions.map(|f| f as u8));
        self.rounds.encode_state(out);
        for p in Player::ALL {
            let i = p.index();
            out.extend(self.cult_positions(p));
            out.extend(self.keys[i].to_le_bytes());
            out.extend(self.cult_priests[i].iter().flatten());
            let favors = self.favors[i]
                .iter()
                .enumerate()
                .fold(0u16, |bits, (n, &set)| bits | (u16::from(set) << n));
            out.extend(favors.to_le_bytes());
            out.extend(self.used_special[i].to_le_bytes());
            out.push(self.level(p, DevelopmentTrack::Shipping));
            out.push(self.level(p, DevelopmentTrack::Digging));
        }
        out.extend([
            u8::from(self.after_main_action),
            self.used_power,
            self.extra_actions,
        ]);
        out.push(self.terrain.len() as u8);
        // Pre-fill the sparse fields once. The terrain map still decides the
        // order of the serialized records, including empty river cells.
        use crate::features::{index, CELLS};
        let mut slots = [[255, 0, 255]; CELLS];
        for (&h, s) in &self.structures {
            if let Some(i) = index(h) {
                slots[i][0] = (s.owner as u8) * 5 + s.kind as u8;
            }
        }
        for &h in &self.town_buildings {
            if let Some(i) = index(h) {
                slots[i][1] = 1;
            }
        }
        for (&h, &(seat, tile)) in &self.town_tiles {
            if let Some(i) = index(h) {
                slots[i][2] = (seat as u8) * 8 + tile as u8;
            }
        }
        for (&at, &terrain) in self.terrain.iter() {
            let lookup = || {
                [
                    self.structure(at)
                        .map_or(255, |(p, b)| (p as u8) * 5 + b as u8),
                    u8::from(self.town_buildings.contains(&at)),
                    self.town_tiles
                        .get(&at)
                        .map_or(255, |&(p, t)| (p as u8) * 8 + t as u8),
                ]
            };
            let fields = index(at).map_or_else(lookup, |i| slots[i]);
            #[cfg(test)]
            assert_eq!(fields, lookup());
            let [q, qh] = at.0.to_le_bytes();
            let [r, rh] = at.1.to_le_bytes();
            out.extend([q, qh, r, rh, terrain, fields[0], fields[1], fields[2]]);
        }
        out.push(self.bridges.len() as u8);
        for &((a, b), seat) in &self.bridges {
            hex(out, a);
            hex(out, b);
            out.push(seat as u8);
        }
        self.obligations.encode(out);
    }
}
