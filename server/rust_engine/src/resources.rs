//! Atomic base-profile resource operations. Turn and reaction legality is
//! checked by the caller before these operations are applied.

use crate::power::Power;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Resources {
    pub coins: u32,
    pub workers: u32,
    pub priests: u32,
    pub power: Power,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Wallet {
    pub resources: Resources,
    pub points: i32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Cost {
    pub coins: u32,
    pub workers: u32,
    pub priests: u32,
    pub power: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Conversion {
    PowerToCoins,
    PowerToWorkers,
    PowerToPriests,
    PriestsToWorkers,
    WorkersToCoins,
    AlchemistPointsToCoins,
    AlchemistCoinsToPoints,
}

impl Resources {
    pub fn pay(&mut self, cost: Cost) -> Result<(), &'static str> {
        let coins = self
            .coins
            .checked_sub(cost.coins)
            .ok_or("insufficient coins")?;
        let workers = self
            .workers
            .checked_sub(cost.workers)
            .ok_or("insufficient workers")?;
        let priests = self
            .priests
            .checked_sub(cost.priests)
            .ok_or("insufficient priests")?;
        let mut power = self.power;
        power.spend(cost.power)?;
        *self = Self {
            coins,
            workers,
            priests,
            power,
        };
        Ok(())
    }

    pub fn convert(
        &mut self,
        points: &mut i32,
        conversion: Conversion,
        amount: u32,
        priest_capacity: u32,
        alchemist: bool,
    ) -> Result<(), &'static str> {
        if amount == 0 {
            return Err("conversion amount must be positive");
        }
        let mut next = *self;
        let mut next_points = *points;
        match conversion {
            Conversion::PowerToCoins => {
                next.power.spend(amount)?;
                next.coins = add(next.coins, amount)?;
            }
            Conversion::PowerToWorkers => {
                next.power.spend(times(amount, 3)?)?;
                next.workers = add(next.workers, amount)?;
            }
            Conversion::PowerToPriests => {
                if amount > priest_capacity {
                    return Err("insufficient priest capacity");
                }
                next.power.spend(times(amount, 5)?)?;
                next.priests = add(next.priests, amount)?;
            }
            Conversion::PriestsToWorkers => {
                next.pay(Cost {
                    priests: amount,
                    ..Cost::default()
                })?;
                next.workers = add(next.workers, amount)?;
            }
            Conversion::WorkersToCoins => {
                next.pay(Cost {
                    workers: amount,
                    ..Cost::default()
                })?;
                next.coins = add(next.coins, amount)?;
            }
            Conversion::AlchemistPointsToCoins if alchemist => {
                let cost = i32::try_from(amount).map_err(|_| "point cost overflow")?;
                if next_points < cost {
                    return Err("insufficient points");
                }
                next_points -= cost;
                next.coins = add(next.coins, amount)?;
            }
            Conversion::AlchemistCoinsToPoints if alchemist => {
                if !amount.is_multiple_of(2) {
                    return Err("points cost two coins each");
                }
                next.pay(Cost {
                    coins: amount,
                    ..Cost::default()
                })?;
                next_points = next_points
                    .checked_add((amount / 2) as i32)
                    .ok_or("points overflow")?;
            }
            _ => return Err("conversion requires Alchemists"),
        }
        *self = next;
        *points = next_points;
        Ok(())
    }
}

fn add(total: u32, amount: u32) -> Result<u32, &'static str> {
    total.checked_add(amount).ok_or("resource overflow")
}

fn times(amount: u32, rate: u32) -> Result<u32, &'static str> {
    amount.checked_mul(rate).ok_or("cost overflow")
}
