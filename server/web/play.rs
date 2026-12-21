use crate::{
    actions::{byte, command, hex},
    now, Result,
};
use serde_json::Value;
use sessions::play::{Command, Error, Session};
use tm_core::{
    game::{Action, EconomicAction, Game, RewardAction},
    leech::Response,
    setup::Faction,
};

pub fn update_options(current: &mut Value, p: &Value) -> Result<()> {
    let mut next = current.clone();
    for k in ["autoConvertOnPass", "confirmActions", "showIncomePreview"] {
        if let Some(v) = p.get(k) {
            if !v.is_boolean() {
                return Err("invalid player option");
            }
            next[k] = v.clone();
        }
    }
    if let Some(v) = p.get("autoLeechMode") {
        if !matches!(
            v.as_str(),
            Some("off" | "accept_1" | "accept_2" | "accept_3" | "accept_4" | "decline_vp")
        ) {
            return Err("invalid auto leech mode");
        }
        next["autoLeechMode"] = v.clone();
    }
    *current = next;
    Ok(())
}

fn variant<const N: usize>(
    game: &Game<usize, N>,
    kind: &str,
    p: &Value,
) -> Result<Option<Command>> {
    let track = || byte(p.get("track").unwrap_or(&p["cultTrack"]));
    let target = || hex(p.get("targetHex").unwrap_or(&p["hex"]));
    let terrain = || {
        p.get("targetTerrain")
            .map(byte)
            .unwrap_or_else(|| Ok(game.decision_owner().map_or(0, |i| game.home(i))))
    };
    let special = || byte(p.get("specialActionType").unwrap_or(&p["actionType"]));
    let amount = |k: &str| p.get(k).map(byte).unwrap_or(Ok(0));
    let (key, value) = match kind {
        "select_treasurers_deposit" => ("depositTreasury", amount("coinsToTreasury")?),
        "special_action_use" if special()? == 12 => ("swapFavor", byte(&p["returnTile"])?),
        "special_action_use" if special()? == 13 => {
            ("placePower", u8::from(p["confirmSpendBowl3"] == true))
        }
        "special_action_use" if special()? == 17 => {
            let a = hex(&p["bridgeHex1"])?;
            let b = hex(&p["bridgeHex2"])?;
            let index = game
                .bridges()
                .iter()
                .position(|&(edge, _)| edge == (a, b) || edge == (b, a))
                .ok_or("unknown bridge")?;
            ("moveBridge", index as u8)
        }
        "transform_build"
            if p.get("acolytesCultTrack")
                .or_else(|| p.get("acolytesPaymentCultTrack"))
                .is_some() =>
        {
            (
                "acolyteVolcano",
                byte(
                    p.get("acolytesCultTrack")
                        .unwrap_or(&p["acolytesPaymentCultTrack"]),
                )?,
            )
        }
        "wisps_stronghold_dwelling" => ("wispsDwelling", 0),
        "discard_pending_spade" if game.variant_choices().iter().any(|a| a.kind == "skipWisps") => {
            ("skipWisps", 0)
        }
        "transform_build"
            if game
                .variant_choices()
                .iter()
                .any(|a| a.kind == "wispsSpade") =>
        {
            ("wispsSpade", terrain()?)
        }
        "transform_build"
            if game
                .variant_choices()
                .iter()
                .any(|a| a.kind == "selkiesRiver" && a.at == target().ok()) =>
        {
            ("selkiesRiver", 0)
        }
        "select_archivists_bonus_card" => ("archivistBonus", byte(&p["bonusCard"])?),
        "advance_chash_track" => ("advanceChash", 0),
        "select_djinni_start_cult_track" | "select_goblins_cult_track" => ("chooseCult", track()?),
        "select_riverwalkers_priest_choice" if p["takePriest"] == true => ("takePriest", 0),
        "select_riverwalkers_priest_choice" => (
            "unlockTerrain",
            byte(p.get("terrain").unwrap_or(&p["targetTerrain"]))?,
        ),
        "goblins_treasure" => (
            "goblinTreasure",
            ["dwellings", "trading_posts", "temples", "big_structures"]
                .iter()
                .position(|&s| p["rewardType"] == s)
                .ok_or("invalid reward")? as u8,
        ),
        "special_action_use" => match byte(p.get("specialActionType").unwrap_or(&p["actionType"]))?
        {
            11 => ("gainPower", 0),
            14 => ("prospectorCoins", 0),
            15 => ("timeTravel", byte(&p["amount"])?),
            16 => ("djinniSwap", track()?),
            18 => ("shiftTerrain", byte(&p["targetTerrain"])?),
            19 => ("selkiesSpade", terrain()?),
            _ => return Ok(None),
        },
        "conversion" if p["conversionType"] == "coin_to_power" => {
            ("coinToPower", byte(&p["amount"])?)
        }
        _ => return Ok(None),
    };
    let mut to = None;
    let at = if key == "placePower" {
        let v = p["targetHexes"]
            .as_array()
            .filter(|a| (1..=2).contains(&a.len()))
            .ok_or("one or two hexes required")?;
        to = v.get(1).map(hex).transpose()?;
        Some(hex(&v[0])?)
    } else if key == "moveBridge" {
        let a = hex(p.get("targetHex").unwrap_or(&p["newBridgeHex1"]))?;
        let b = hex(p.get("upgradeHex").unwrap_or(&p["newBridgeHex2"]))?;
        let (a, b) = if (a.1, a.0) < (b.1, b.0) {
            (a, b)
        } else {
            (b, a)
        };
        to = Some(b);
        Some(a)
    } else if matches!(
        key,
        "acolyteVolcano" | "selkiesRiver" | "selkiesSpade" | "wispsDwelling" | "wispsSpade"
    ) {
        Some(target()?)
    } else {
        None
    };
    let workers = amount("workersToTreasury")?;
    let priests = amount("priestsToTreasury")?;
    let action = game
        .variant_choices()
        .into_iter()
        .find(|a| {
            a.kind == key
                && a.value == value
                && a.at == at
                && a.to == to
                && (key != "depositTreasury" || (workers == a.other && priests == a.third))
                && (key != "swapFavor" || p["newTile"] == a.other)
                && (!matches!(key, "selkiesSpade" | "acolyteVolcano")
                    || a.other == u8::from(p["buildDwelling"] == true))
                && (key != "djinniSwap" || p["secondTrack"] == a.other)
        })
        .ok_or("invalid faction action")?;
    Ok(Some(Command::Play(Action::Variant(action))))
}

pub(crate) fn run<const N: usize>(s: &mut Session<N>, seat: usize, c: Command) -> Result<()> {
    s.execute(seat, c, "", None, now())
        .map(|_| ())
        .map_err(|e| match e {
            Error::Invalid(msg) => msg,
            Error::WrongSeat => "wrong player",
            Error::NoConfirmation => "no pending turn",
            Error::Stale(_) => "revision mismatch",
        })
}

pub fn execute<const N: usize>(
    s: &mut Session<N>,
    opts: &[Value; N],
    factions: &[Faction],
    seat: usize,
    kind: &str,
    p: &Value,
) -> Result<()> {
    let mut c = match variant(s.state(), kind, p)? {
        Some(c) => c,
        None => command(kind, p, s.state().home(seat))?,
    };
    if let Command::Play(Action::Reward(RewardAction::Town { at, .. })) = &mut c {
        *at = s.state().town_anchor(seat, *at);
    }
    if matches!(factions[seat], Faction::Dwarves | Faction::Fakirs) {
        use tm_core::game::{ConstructionAction, PowerMove, SpadeTarget, SpecialMove};
        let auto =
            |target: &mut SpadeTarget| target.skip |= !s.state().reachable(seat, target.at, true);
        match &mut c {
            Command::Play(Action::Power(PowerMove::Spades { first, second, .. })) => {
                for t in first.iter_mut().chain(second) {
                    auto(t)
                }
            }
            Command::Play(Action::Special(SpecialMove::BonusSpade { first, .. })) => auto(first),
            Command::Play(Action::Construction(ConstructionAction::Transform {
                at, skip, ..
            })) => *skip |= !s.state().reachable(seat, *at, true),
            _ => (),
        }
    }
    if p["useCoins"] == true {
        if let Command::Play(Action::Power(power)) = c {
            c = Command::Play(Action::PowerWithCoins(power));
        }
    }
    s.set_confirmation(seat, opts[seat]["confirmActions"] == true);
    if let Command::Play(Action::Reward(RewardAction::CultSpade { at, terrain })) = c {
        // The table commits the cloned session only if both single steps succeed.
        // Giants already spend two spades in one native action.
        match p.get("spades").map(byte).transpose()?.unwrap_or(1) {
            1 => (),
            2 if factions[seat] != Faction::Giants => {
                let from = *s.state().terrain().get(&at).ok_or("unknown hex")?;
                let via = match (from, terrain) {
                    (0..=6, 0..=6) if (from + 2) % 7 == terrain => (from + 1) % 7,
                    (0..=6, 0..=6) if (from + 5) % 7 == terrain => (from + 6) % 7,
                    _ => return Err("Choose a terrain two steps away."),
                };
                run(
                    s,
                    seat,
                    Command::Play(Action::Reward(RewardAction::CultSpade { at, terrain: via })),
                )?;
            }
            _ => return Err("Invalid cult spade count."),
        }
    }
    if let Command::Play(Action::Economic(EconomicAction::Pass(choice))) = c {
        let shipping = match p
            .get("snowShamansUpgrade")
            .unwrap_or(&p["passUpgrade"])
            .as_str()
        {
            None | Some("digging") => false,
            Some("shipping") => true,
            _ => return Err("invalid pass upgrade"),
        };
        let (mut overflow, mut spend) = (0, 0);
        if let Some(card) = choice {
            if opts[seat]["autoConvertOnPass"] == true
                && s.state().rounds().round() < 6
                && s.state().rounds().available().contains_key(&card)
            {
                let mut check = s.state().clone();
                check.apply(seat, Action::Economic(EconomicAction::Pass(Some(card))))?;
                let r = s.state().wallet(seat).resources;
                let income = check.income_preview(seat);
                let priests: u32 = s
                    .state()
                    .cult_priest_counts(seat)
                    .into_iter()
                    .flatten()
                    .map(u32::from)
                    .sum();
                overflow = (priests + r.priests + income.priests)
                    .saturating_sub(7)
                    .min(r.priests);
                spend = (income.power.saturating_sub(2 * r.power.one + r.power.two) / 2)
                    .min(r.power.three);
            }
        }
        c = Command::Pass {
            card: choice,
            shipping,
            overflow,
            spend,
        };
    }
    // An accepted leech commits the build. Undoing a later free action can
    // leave a free-action window without an uncommitted turn to confirm.
    if c == Command::Confirm && s.confirmation().is_none() && s.state().after_main_action() {
        c = Command::Play(Action::Economic(EconomicAction::FinishTurn));
    }
    if c == Command::Undo && !s.can_undo() && opts[seat]["legacyLeech"] != true {
        return Err("nothing to undo");
    }
    run(s, seat, c)?;
    automatic(s, opts, factions)
}

pub(crate) fn cult_spades<const N: usize>(g: &Game<usize, N>) -> Option<(usize, u8)> {
    match (g.decision(), g.rounds().phase()) {
        (
            tm_core::game::Decision::CultSpades(i),
            tm_core::rounds::Phase::CultSpades { remaining, .. },
        ) => Some((i, remaining[i])),
        _ => None,
    }
}

pub fn automatic<const N: usize>(
    s: &mut Session<N>,
    opts: &[Value; N],
    factions: &[Faction],
) -> Result<()> {
    while let Some(o) = s.state().leech_offer() {
        let mode = opts[o.to]["autoLeechMode"].as_str().unwrap_or("off");
        if mode == "off" || matches!(factions[o.from], Faction::Cultists | Faction::Shapeshifters) {
            break;
        }
        let g = s.state();
        let power = g.wallet(o.to).resources.power;
        let saturated = g.rounds().passed().contains(&o.to)
            && g.income_preview(o.to).power >= power.one * 2 + power.two;
        let legacy = opts[o.to]["legacyLeech"] == true;
        let amount = if legacy {
            o.amount()
        } else {
            o.maximum(g.wallet(o.to))
        };
        let action = if mode == "accept_1" && !legacy {
            if amount != 1 {
                break;
            }
            Response::AcceptMaximum
        } else if saturated || (mode == "decline_vp" && amount > 1) {
            Response::Decline
        } else if mode == "decline_vp"
            || mode
                .strip_prefix("accept_")
                .and_then(|n| n.parse().ok())
                .is_some_and(|n: u32| n >= amount)
        {
            Response::AcceptMaximum
        } else {
            break;
        };
        run(
            s,
            o.to,
            Command::Play(Action::Reward(RewardAction::Leech(action))),
        )?;
    }
    // Play the forced discard through the session so history, undo and the bot agree.
    if let Some((i, 1)) = cult_spades(s.state()) {
        if factions[i] == Faction::Giants && opts[i]["legacyCultSpades"] != true {
            run(
                s,
                i,
                Command::Play(Action::Economic(EconomicAction::DiscardCultSpades(1))),
            )?;
        }
    }
    if let Some(i) = s.decision() {
        if s.state().after_main_action()
            && s.confirmation().is_none()
            && opts[i]["confirmActions"] == false
        {
            run(
                s,
                i,
                Command::Play(Action::Economic(EconomicAction::FinishTurn)),
            )?;
        }
    }
    Ok(())
}
