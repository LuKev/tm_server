//! Built-in offset rows and custom maps. Terrain numbers follow the JSON protocol.
use crate::board::Hex;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Map {
    Base,
    RevisedBase,
    Lakes,
    FireAndIce,
    Archipelago,
    Fjords,
}

impl Map {
    pub fn id(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Lakes => "lakes",
            Self::Fjords => "fjords",
            Self::FireAndIce => "fire-and-ice",
            Self::RevisedBase => "revised-base",
            Self::Archipelago => "archipelago",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Some(match id.trim().to_ascii_lowercase().as_str() {
            "" | "base" | "base game" | "base_game" => Self::Base,
            "revised base" | "revised-base" | "revised_base" | "revised base game"
            | "revised-base-game" | "revised_base_game" => Self::RevisedBase,
            "lake" | "lakes" => Self::Lakes,
            "fire-and-ice" | "fire_and_ice" | "fire and ice" | "fire&ice" | "fire & ice" => {
                Self::FireAndIce
            }
            "archipelago" => Self::Archipelago,
            "fjords" => Self::Fjords,
            _ => return None,
        })
    }
    pub fn layout(self) -> Layout {
        let rows: [&[u8]; 9] = match self {
            Self::Base => [
                &[0, 4, 3, 2, 6, 5, 0, 1, 5, 3, 2, 5, 1],
                &[6, 7, 7, 0, 1, 7, 7, 6, 1, 7, 7, 6],
                &[7, 7, 1, 7, 4, 7, 3, 7, 3, 7, 4, 7, 7],
                &[3, 2, 6, 7, 7, 5, 2, 7, 5, 7, 5, 0],
                &[1, 0, 5, 2, 1, 0, 4, 6, 7, 7, 3, 1, 2],
                &[4, 3, 7, 7, 6, 3, 7, 7, 7, 0, 4, 0],
                &[7, 7, 7, 4, 7, 5, 7, 3, 7, 6, 1, 2, 6],
                &[6, 2, 0, 7, 7, 7, 2, 1, 7, 4, 0, 4],
                &[5, 1, 4, 2, 5, 3, 6, 0, 4, 7, 2, 3, 5],
            ],
            Self::RevisedBase => [
                &[0, 4, 3, 2, 0, 5, 0, 1, 5, 2, 3, 5, 1],
                &[6, 7, 7, 6, 1, 7, 7, 6, 3, 7, 7, 6],
                &[7, 7, 1, 7, 4, 7, 3, 7, 1, 7, 5, 7, 7],
                &[3, 2, 6, 7, 7, 5, 2, 7, 5, 7, 4, 0],
                &[1, 0, 5, 2, 6, 0, 3, 6, 7, 7, 3, 1, 5],
                &[4, 3, 7, 7, 1, 4, 7, 7, 7, 0, 4, 6],
                &[7, 7, 7, 4, 7, 5, 7, 3, 7, 6, 1, 2, 0],
                &[6, 2, 0, 7, 7, 7, 2, 1, 7, 4, 0, 5],
                &[2, 1, 4, 2, 5, 3, 6, 0, 4, 7, 2, 3, 4],
            ],
            Self::Lakes => [
                &[4, 2, 5, 0, 6, 2, 6, 5, 7, 7, 3, 2],
                &[6, 1, 3, 7, 7, 1, 0, 7, 3, 4, 7, 0, 1],
                &[0, 7, 7, 3, 5, 4, 7, 1, 2, 5, 7, 6],
                &[2, 5, 4, 7, 6, 0, 3, 7, 7, 6, 7, 1, 5],
                &[3, 6, 7, 1, 2, 7, 7, 5, 7, 4, 3, 0],
                &[4, 7, 0, 4, 7, 6, 7, 4, 7, 0, 1, 2, 5],
                &[5, 7, 7, 7, 5, 3, 0, 1, 6, 7, 7, 4],
                &[6, 2, 1, 7, 2, 4, 2, 7, 7, 4, 3, 7, 2],
                &[1, 0, 7, 3, 7, 7, 7, 3, 5, 0, 6, 1],
            ],
            Self::FireAndIce => [
                &[0, 7, 0, 1, 6, 7, 4, 3, 5, 2, 6, 2],
                &[5, 6, 7, 2, 4, 5, 7, 7, 7, 6, 0, 1, 4],
                &[3, 1, 7, 7, 7, 0, 3, 6, 7, 7, 7, 7],
                &[6, 4, 3, 6, 1, 7, 2, 5, 0, 7, 3, 2, 3],
                &[7, 7, 0, 7, 7, 5, 1, 3, 4, 7, 0, 1],
                &[3, 5, 7, 7, 3, 7, 7, 7, 0, 2, 7, 4, 5],
                &[4, 7, 6, 4, 2, 5, 3, 7, 5, 4, 7, 1],
                &[1, 2, 7, 1, 0, 4, 2, 7, 6, 1, 7, 5, 2],
                &[4, 3, 7, 5, 6, 1, 6, 7, 2, 0, 7, 0],
            ],
            Self::Archipelago => [
                &[1, 2, 5, 3, 2, 0, 7, 5, 0, 1, 7, 2, 3],
                &[3, 4, 1, 5, 4, 6, 7, 7, 3, 7, 1, 4],
                &[6, 1, 6, 0, 2, 3, 7, 2, 7, 7, 7, 7, 2],
                &[7, 4, 5, 7, 7, 7, 0, 6, 7, 5, 6, 7],
                &[2, 7, 3, 7, 5, 7, 7, 5, 3, 7, 0, 1, 0],
                &[5, 7, 7, 4, 1, 7, 7, 7, 7, 4, 3, 7],
                &[4, 0, 3, 2, 6, 2, 7, 4, 1, 7, 7, 7, 2],
                &[1, 4, 6, 5, 4, 3, 7, 0, 7, 6, 1, 5],
                &[2, 6, 3, 0, 1, 0, 7, 6, 4, 7, 5, 0, 6],
            ],
            Self::Fjords => [
                &[3, 1, 7, 0, 6, 4, 1, 4, 6, 5, 1, 2, 6],
                &[2, 0, 7, 2, 3, 5, 7, 7, 7, 7, 7, 0],
                &[4, 3, 5, 7, 7, 0, 7, 1, 4, 0, 6, 7, 4],
                &[7, 7, 7, 4, 7, 7, 3, 5, 2, 3, 5, 7],
                &[5, 4, 6, 7, 2, 5, 7, 0, 6, 4, 0, 7, 1],
                &[1, 0, 7, 3, 6, 3, 7, 4, 2, 3, 7, 4],
                &[6, 2, 7, 1, 4, 1, 2, 7, 0, 1, 7, 3, 5],
                &[3, 7, 0, 5, 0, 6, 5, 7, 7, 7, 5, 2],
                &[1, 7, 7, 3, 2, 4, 2, 7, 3, 6, 1, 0, 6],
            ],
        };
        Layout::from_rows(&rows, rows[0].len() > rows[1].len())
    }
}
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Layout {
    pub(crate) terrain: BTreeMap<Hex, u8>,
}

impl Layout {
    pub fn custom(rows: &[&[u8]], first_row_longer: bool) -> Result<Self, &'static str> {
        let width = rows.first().ok_or("empty map")?.len();
        if rows.len() > 32768 || width == 0 || width > 32768 {
            return Err("invalid dimensions");
        }
        for (i, row) in rows.iter().enumerate() {
            let expected = if i % 2 == 0 {
                width
            } else if first_row_longer {
                width - 1
            } else {
                width + 1
            };
            if row.is_empty() || row.len() != expected || row.iter().any(|&t| t > 9) {
                return Err("invalid custom map row");
            }
        }
        Ok(Self::from_rows(rows, first_row_longer))
    }

    fn from_rows(rows: &[&[u8]], first_row_longer: bool) -> Self {
        let terrain = rows
            .iter()
            .enumerate()
            .flat_map(|(r, row)| {
                let offset = (r + usize::from(!first_row_longer)) / 2;
                row.iter()
                    .enumerate()
                    .map(move |(col, &t)| (Hex((col as i32 - offset as i32) as i16, r as i16), t))
            })
            .collect();
        Self { terrain }
    }

    pub fn terrain(&self) -> &BTreeMap<Hex, u8> {
        &self.terrain
    }

    fn land(&self, r: i16) -> impl Iterator<Item = Hex> + '_ {
        self.terrain
            .iter()
            .filter_map(move |(&h, &t)| (h.1 == r && t != 7).then_some(h))
    }
    pub fn display(&self, h: Hex) -> Option<String> {
        let col = self.land(h.1).position(|x| x == h)? + 1;
        let mut row = usize::try_from(h.1).ok()? + 1;
        let mut label = String::new();
        while row > 0 {
            row -= 1;
            label.insert(0, char::from(b'A' + (row % 26) as u8));
            row /= 26;
        }
        Some(format!("{label}{col}"))
    }

    pub fn hex(&self, label: &str) -> Option<Hex> {
        let label = label.trim();
        let (letters, digits) = label.split_at(label.find(|c: char| c.is_ascii_digit())?);
        if digits.starts_with('0') || !letters.bytes().all(|c| c.is_ascii_alphabetic()) {
            return None;
        }
        let r = letters.bytes().try_fold(0u32, |n, c| {
            n.checked_mul(26)?
                .checked_add(u32::from(c.to_ascii_uppercase() - b'A' + 1))
        })?;
        self.land(i16::try_from(r.checked_sub(1)?).ok()?)
            .nth(digits.parse::<usize>().ok()?.checked_sub(1)?)
    }
}

#[test]
fn coordinates_round_trip_for_every_land_hex() {
    use Map::*;
    for map in [Base, RevisedBase, Lakes, FireAndIce, Archipelago, Fjords] {
        let layout = map.layout();
        for (&h, &t) in layout.terrain() {
            if t == 7 {
                assert!(layout.display(h).is_none())
            } else {
                assert_eq!(layout.hex(&layout.display(h).unwrap()), Some(h))
            }
        }
    }
    assert_eq!(Lakes.layout().hex(" b1 "), Some(Hex(-1, 1)));
    assert_eq!(Base.layout().hex("B2"), Some(Hex(3, 1)));
    assert!(Layout::custom(&[&[0, 1], &[3, 4]], true).is_err());
    assert!(Layout::custom(&[&[10]], true).is_err());
    let rows: Vec<&[u8]> = (0..27)
        .map(|r| if r % 2 == 0 { &[0, 1][..] } else { &[1][..] })
        .collect();
    assert_eq!(
        Layout::custom(&rows, true).unwrap().hex("AA2"),
        Some(Hex(-12, 26))
    );
}
