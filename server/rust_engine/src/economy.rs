use crate::{
    resources::{Cost, Resources, Wallet},
    setup::Faction,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Building {
    Dwelling,
    TradingHouse,
    Temple,
    Sanctuary,
    Stronghold,
}

impl Building {
    pub const ALL: [Self; 5] = [
        Self::Dwelling,
        Self::TradingHouse,
        Self::Temple,
        Self::Sanctuary,
        Self::Stronghold,
    ];

    pub fn supply(self) -> u8 {
        [8, 4, 3, 1, 1][self as usize]
    }

    pub fn power(self) -> u8 {
        [1, 2, 2, 3, 3][self as usize]
    }

    pub fn upgrade_to(self, next: Self) -> bool {
        use Building::*;
        matches!(
            (self, next),
            (Dwelling, TradingHouse) | (TradingHouse, Temple | Stronghold) | (Temple, Sanctuary)
        )
    }

    pub fn cost(self, faction: Faction, adjacent_opponent: bool) -> Cost {
        use Building::*;
        use Faction::*;
        let (mut coins, workers) = match faction {
            Engineers => [(1, 1), (4, 1), (4, 1), (6, 3), (6, 3)][self as usize],
            Swarmlings => [(3, 2), (8, 3), (6, 3), (8, 5), (8, 5)][self as usize],
            _ => match self {
                Dwelling => (2, 1),
                TradingHouse => (6, 2),
                Temple => (5, 2),
                Sanctuary => (
                    match faction {
                        Auren | ChaosMagicians | Cultists | Mermaids => 8,
                        Darklings => 10,
                        _ => 6,
                    },
                    4,
                ),
                Stronghold => (
                    match faction {
                        ChaosMagicians => 4,
                        Nomads | Halflings | Cultists => 8,
                        Fakirs => 10,
                        _ => 6,
                    },
                    4,
                ),
            },
        };
        if self == TradingHouse && adjacent_opponent {
            coins /= 2;
        }
        Cost {
            coins,
            workers,
            ..Cost::default()
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Buildings([u8; 5]);

impl Buildings {
    pub fn new(counts: [u8; 5]) -> Result<Self, &'static str> {
        if counts
            .iter()
            .zip(Building::ALL)
            .any(|(&used, kind)| used > kind.supply())
        {
            return Err("building supply exceeded");
        }
        Ok(Self(counts))
    }

    pub fn count(self, kind: Building) -> u8 {
        self.0[kind as usize]
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Income {
    pub coins: u32,
    pub workers: u32,
    pub priests: u32,
    pub power: u32,
}

impl Income {
    pub fn apply(
        self,
        resources: &mut Resources,
        priests_on_board: u8,
    ) -> Result<(), &'static str> {
        let mut next = *resources;
        next.coins = next.coins.checked_add(self.coins).ok_or("coins overflow")?;
        next.workers = next
            .workers
            .checked_add(self.workers)
            .ok_or("workers overflow")?;
        let capacity =
            (7u32.saturating_sub(u32::from(priests_on_board))).saturating_sub(next.priests);
        next.priests += self.priests.min(capacity);
        next.power.gain(self.power)?;
        *resources = next;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BonusCard(u8);

impl BonusCard {
    pub fn from_id(id: u8) -> Result<Self, &'static str> {
        if id >= 9 {
            return Err("not a base bonus card");
        }
        Ok(Self(id))
    }

    pub fn id(self) -> u8 {
        self.0
    }

    pub fn pass_points(self, counts: Buildings) -> i32 {
        use Building::*;
        match self.0 {
            2 => i32::from(counts.count(Dwelling)),
            5 => 2 * i32::from(counts.count(TradingHouse)),
            8 => 4 * i32::from(counts.count(Stronghold) + counts.count(Sanctuary)),
            _ => 0,
        }
    }
}

pub fn round_income(
    faction: Faction,
    buildings: Buildings,
    card: BonusCard,
    favors: [bool; 12],
) -> Income {
    use Faction::*;
    let [dwellings, trading, temples, sanctuary, stronghold] = buildings.0.map(u32::from);
    let mut income = Income {
        workers: match faction {
            Engineers => [0, 1, 2, 2, 3, 4, 4, 5, 6][dwellings as usize],
            Swarmlings => 2 + dwellings.min(7),
            _ => 1 + dwellings.min(7),
        },
        priests: temples + sanctuary,
        ..Income::default()
    };
    let (coin_rows, power_rows) = match faction {
        Nomads | Alchemists => ([2, 2, 3, 4], [1; 4]),
        Dwarves => ([3, 2, 2, 3], [1, 1, 2, 2]),
        Swarmlings => ([2, 2, 2, 3], [2; 4]),
        _ => ([2; 4], [1, 1, 2, 2]),
    };
    income.coins += coin_rows[..trading as usize].iter().sum::<u32>();
    income.power += power_rows[..trading as usize].iter().sum::<u32>();
    if faction == Engineers && temples >= 2 {
        income.priests -= 1;
        income.power += 5;
    }
    if matches!(faction, Swarmlings | Darklings) {
        income.priests += sanctuary;
    }
    if stronghold != 0 {
        match faction {
            Swarmlings | Mermaids | Giants => income.power += 4,
            ChaosMagicians => income.workers += 2,
            Fakirs => income.priests += 1,
            Alchemists => income.coins += 6,
            _ => income.power += 2,
        }
    }
    let [coins, workers, priests, power] = [
        [0, 0, 1, 0],
        [0, 0, 0, 3],
        [2, 0, 0, 0],
        [0, 1, 0, 3],
        [2, 0, 0, 0],
        [0, 1, 0, 0],
        [6, 0, 0, 0],
        [4, 0, 0, 0],
        [0, 2, 0, 0],
    ][card.0 as usize];
    income.coins += coins + if favors[8] { 3 } else { 0 };
    income.workers += workers + u32::from(favors[6]);
    income.priests += priests;
    income.power += power + u32::from(favors[6]) + if favors[7] { 4 } else { 0 };
    income
}

pub fn air_favor_pass_points(counts: Buildings, has_air_one: bool) -> i32 {
    if has_air_one {
        [0, 2, 3, 3, 4][counts.count(Building::TradingHouse) as usize]
    } else {
        0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DevelopmentTrack {
    Shipping,
    Digging,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Development {
    faction: Faction,
    shipping: u8,
    digging: u8,
}

impl Development {
    pub fn new(faction: Faction) -> Self {
        Self {
            faction,
            shipping: u8::from(faction == Faction::Mermaids),
            digging: 0,
        }
    }

    pub fn level(self, track: DevelopmentTrack) -> u8 {
        match track {
            DevelopmentTrack::Shipping => self.shipping,
            DevelopmentTrack::Digging => self.digging,
        }
    }

    pub fn advance(self, track: DevelopmentTrack) -> Option<(Cost, i32)> {
        use Faction::*;
        match track {
            DevelopmentTrack::Shipping => {
                let (limit, points) = match self.faction {
                    Fakirs | Dwarves => (0, 0),
                    Mermaids => (5, i32::from(self.shipping) + 1),
                    _ => (3, i32::from(self.shipping) + 2),
                };
                (self.shipping < limit).then_some((
                    Cost {
                        coins: 4,
                        priests: 1,
                        ..Cost::default()
                    },
                    points,
                ))
            }
            DevelopmentTrack::Digging => {
                let limit = match self.faction {
                    Darklings => 0,
                    Fakirs => 1,
                    _ => 2,
                };
                let coins = if self.faction == Halflings { 1 } else { 5 };
                (self.digging < limit).then_some((
                    Cost {
                        coins,
                        workers: 2,
                        priests: 1,
                        power: 0,
                    },
                    6,
                ))
            }
        }
    }

    pub fn buy(
        &mut self,
        track: DevelopmentTrack,
        wallet: &mut Wallet,
    ) -> Result<(), &'static str> {
        let (cost, points) = self.advance(track).ok_or("track cannot advance")?;
        let mut next = *wallet;
        next.resources.pay(cost)?;
        self.grant(track, points, &mut next)?;
        *wallet = next;
        Ok(())
    }

    pub(crate) fn free_shipping(&mut self, wallet: &mut Wallet) -> Result<(), &'static str> {
        if let Some((_, points)) = self.advance(DevelopmentTrack::Shipping) {
            self.grant(DevelopmentTrack::Shipping, points, wallet)?;
        }
        Ok(())
    }

    fn grant(
        &mut self,
        track: DevelopmentTrack,
        points: i32,
        wallet: &mut Wallet,
    ) -> Result<(), &'static str> {
        wallet.points = wallet
            .points
            .checked_add(points)
            .ok_or("advancement points overflow")?;
        match track {
            DevelopmentTrack::Shipping => self.shipping += 1,
            DevelopmentTrack::Digging => self.digging += 1,
        }
        Ok(())
    }
}
