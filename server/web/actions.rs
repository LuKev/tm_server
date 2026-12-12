use super::Result;
use serde_json::Value;
use sessions::play::Command;
use tm_core::{
    board::Hex,
    economy::{Building, DevelopmentTrack},
    game::{
        Action, ConstructionAction, CultSource, EconomicAction, PowerKind, PowerMove, RewardAction,
        SpadeTarget, SpecialMove, TownTile,
    },
    leech::Response,
};
fn bridge(p: &Value, workers: bool) -> Result<PowerMove> {
    let a = hex(p.get("bridgeHex1").unwrap_or(&p["fromHex"]))?;
    let b = hex(p.get("bridgeHex2").unwrap_or(&p["toHex"]))?;
    let (a, b) = if (a.1, a.0) < (b.1, b.0) {
        (a, b)
    } else {
        (b, a)
    };
    Ok(PowerMove::Bridge { a, b, workers })
}
pub fn hex(v: &Value) -> Result<Hex> {
    let number = |key: &str| {
        v[key]
            .as_i64()
            .and_then(|i| i16::try_from(i).ok())
            .ok_or("invalid coordinate")
    };
    Ok(Hex(number("q")?, number("r")?))
}

pub fn byte(v: &Value) -> Result<u8> {
    v.as_u64()
        .and_then(|i| u8::try_from(i).ok())
        .ok_or("expected byte")
}
pub fn command(kind: &str, p: &Value, home: u8) -> Result<Command> {
    use Action::*;
    use EconomicAction::*;
    let coord = || hex(p.get("hex").unwrap_or(&p["targetHex"]));
    let terrain = || p.get("targetTerrain").map(byte).unwrap_or(Ok(home));
    let track = || {
        tm_core::cult::TRACKS
            .get(byte(p.get("track").unwrap_or(&p["cultTrack"]))? as usize)
            .copied()
            .ok_or("invalid cult track")
    };
    let build = p["buildDwelling"] == true;
    let target = || {
        Ok::<_, &'static str>(SpadeTarget {
            at: coord()?,
            terrain: terrain()?,
            skip: p["useSkip"] == true,
        })
    };
    let card = || byte(&p["bonusCard"]);
    let action = match kind {
        "confirm_turn" => return Ok(Command::Confirm),
        "undo_turn" => return Ok(Command::Undo),
        "finish_turn" => Economic(FinishTurn),
        "burn_power" => Economic(Burn(u32::from(byte(&p["amount"])?))),
        "pass" => Economic(Pass(if p["bonusCard"].is_null() {
            None
        } else {
            Some(card()?)
        })),
        "advance_shipping" => Economic(Advance(DevelopmentTrack::Shipping)),
        "advance_digging" => Economic(Advance(DevelopmentTrack::Digging)),
        "accept_leech" => Reward(RewardAction::Leech(Response::AcceptMaximum)),
        "decline_leech" => Reward(RewardAction::Leech(Response::Decline)),
        "select_favor_tile" => Reward(RewardAction::Favor(byte(
            p.get("tileType").unwrap_or(&p["favorTile"]),
        )?)),
        "select_town_tile" => {
            let id = byte(&p["tileType"])?;
            let tile = TownTile::PLAYABLE
                .into_iter()
                .find(|&t| t as u8 == id)
                .ok_or("unknown town tile")?;
            Reward(RewardAction::Town {
                at: hex(&p["anchorHex"])?,
                tile,
            })
        }
        "select_town_cult_top" => {
            let mut mask = 0;
            for value in p["tracks"].as_array().ok_or("missing tracks")? {
                let t = byte(value)?;
                if t > 3 || mask & (1 << t) != 0 {
                    return Err("invalid track");
                }
                mask |= 1 << t;
            }
            Reward(RewardAction::TownCultTop(mask))
        }
        "select_cultists_track" => Reward(RewardAction::Cultists(track()?)),
        "darklings_ordination" => Reward(RewardAction::Ordination(byte(&p["workersToConvert"])?)),
        "halflings_apply_spade" => Reward(RewardAction::HalflingSpade {
            at: coord()?,
            terrain: terrain()?,
        }),
        "halflings_build_dwelling" => Reward(RewardAction::HalflingDwelling(coord()?)),
        "halflings_skip_dwelling" => Reward(RewardAction::HalflingSkip),
        "use_cult_spade" => Reward(RewardAction::CultSpade {
            at: coord()?,
            terrain: terrain()?,
        }),
        "discard_pending_spade" => Economic(DiscardCultSpades(byte(&p["count"])?)),
        "conversion" => {
            use tm_core::resources::Conversion::*;
            let conversion = match p["conversionType"].as_str().unwrap_or_default() {
                "power_to_coin" => PowerToCoins,
                "power_to_worker" => PowerToWorkers,
                "power_to_priest" => PowerToPriests,
                "priest_to_worker" => PriestsToWorkers,
                "worker_to_coin" => WorkersToCoins,
                "alchemists_vp_to_coin" => AlchemistPointsToCoins,
                "alchemists_coin_to_vp" => AlchemistCoinsToPoints,
                _ => return Err("unsupported conversion"),
            };
            Economic(Convert(conversion, u32::from(byte(&p["amount"])?)))
        }
        "send_priest" => Priest {
            track: track()?,
            spaces: byte(p.get("spaces").unwrap_or(&p["spacesToClimb"]))?,
        },
        "special_action_use" => Special(
            match byte(p.get("specialActionType").unwrap_or(&p["actionType"]))? {
                id @ (0 | 7 | 9) => SpecialMove::Cult {
                    source: match id {
                        0 => CultSource::Auren,
                        7 => CultSource::Favor,
                        _ => CultSource::BonusCard,
                    },
                    track: track()?,
                },
                1 => SpecialMove::WitchesRide(coord()?),
                3 => SpecialMove::SwarmlingsUpgrade(hex(&p["upgradeHex"])?),
                4 => SpecialMove::ChaosDoubleTurn,
                5 => SpecialMove::GiantsTransform {
                    at: coord()?,
                    build,
                },
                6 => SpecialMove::Sandstorm {
                    at: coord()?,
                    build,
                },
                8 => SpecialMove::BonusSpade {
                    first: target()?,
                    build,
                },
                _ => return Err("unsupported special action"),
            },
        ),
        "power_bridge_place" => Power(bridge(p, false)?),
        "engineers_bridge" => Power(bridge(p, true)?),
        "power_action_claim" => {
            use PowerKind::*;
            let k = *[Bridge, Priest, Workers, Coins, OneSpade, TwoSpades]
                .get(byte(p.get("actionType").unwrap_or(&p["powerActionType"]))? as usize)
                .ok_or("unknown power action")?;
            if matches!(k, OneSpade | TwoSpades) && p["spadeActionVersion"] != 2 {
                return Err("atomic spade version 2 required");
            }
            if p["declineReward"] == true {
                if [
                    "hex",
                    "targetHex",
                    "targetTerrain",
                    "secondHex",
                    "secondTerrain",
                    "bridgeHex1",
                    "bridgeHex2",
                ]
                .iter()
                .any(|k| p.get(k).is_some())
                {
                    return Err("declined placement");
                }
                Power(PowerMove::Block(k))
            } else {
                Power(match k {
                    Bridge => bridge(p, false)?,
                    Priest | Workers | Coins => PowerMove::Gain(k),
                    OneSpade | TwoSpades => {
                        let first = if p.get("hex").or_else(|| p.get("targetHex")).is_some() {
                            Some(target()?)
                        } else {
                            None
                        };
                        let second = if let Some(h) = p.get("secondHex") {
                            Some(SpadeTarget {
                                at: hex(h)?,
                                terrain: byte(&p["secondTerrain"])?,
                                skip: p["secondUseSkip"] == true,
                            })
                        } else {
                            None
                        };
                        if first.is_none() && (second.is_some() || p.get("targetTerrain").is_some())
                        {
                            return Err("first target required");
                        }
                        PowerMove::Spades {
                            double: k == TwoSpades,
                            first,
                            second,
                            build,
                        }
                    }
                })
            }
        }
        "upgrade_building" => Construction(ConstructionAction::Upgrade {
            at: coord()?,
            building: *Building::ALL
                .get(byte(&p["newBuildingType"])? as usize)
                .ok_or("invalid building")?,
        }),
        "transform_build" => Construction(ConstructionAction::Transform {
            at: coord()?,
            terrain: terrain()?,
            steps: p.get("terrainSteps").map(byte).transpose()?.unwrap_or(0),
            build: p["buildDwelling"] == true,
            skip: p["useSkip"] == true,
        }),
        _ => return Err("unsupported action"),
    };
    Ok(Command::Play(action))
}
