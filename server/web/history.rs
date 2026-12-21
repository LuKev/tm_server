//! Public-to-the-players log, derived from accepted moves, never from debug requests.
use serde_json::{json, Value};
use sessions::play::{Event, Session};
use tm_core::{
    board::Hex,
    game::{Action, ConstructionAction, EconomicAction, PowerMove, RewardAction, SpecialMove},
    leech::Response,
    maps::Layout,
    setup,
};

fn location(layout: &Layout, h: Hex) -> String {
    layout
        .display(h)
        .unwrap_or_else(|| format!("river ({}, {})", h.0, h.1))
}
fn card(id: u8) -> &'static str {
    [
        "Priest",
        "Shipping",
        "Dwelling VP",
        "Worker & power",
        "Spade",
        "Trading house VP",
        "6 coins",
        "Cult advance",
        "Stronghold & Sanctuary VP",
        "Shipping VP",
    ][id as usize]
}
pub fn setup(action: setup::Action, layout: &Layout) -> String {
    match action {
        setup::Action::Dwelling(h) => format!("Placed dwelling at {}", location(layout, h)),
        setup::Action::BonusCard(c) => format!("Took {} bonus card", card(c)),
    }
}

pub fn append(rows: &mut Vec<Value>, s: &Session<2>, players: &[String], layout: &Layout) {
    let mut state = s.replay().state().clone();
    for &event in s.live_events() {
        let Event::Action { seat, action } = event else {
            break;
        };
        let round = state.rounds().round();
        let amount = state
            .leech_offer()
            .map(|o| o.maximum(state.wallet(o.to)))
            .unwrap_or(0);
        if state.apply(seat, action).is_err() {
            break;
        }
        if let Some(text) = describe(action, layout, amount) {
            rows.push(json!({"player":players[seat],"round":round,"text":text}));
        }
    }
}

fn describe(action: Action, layout: &Layout, amount: u32) -> Option<String> {
    use ConstructionAction::*;
    use EconomicAction::*;
    use RewardAction::*;
    use SpecialMove::*;
    let loc = |h| location(layout, h);
    let terrain = |i: u8| {
        [
            "plains",
            "swamp",
            "lake",
            "forest",
            "mountain",
            "wasteland",
            "desert",
        ][i as usize]
    };
    let built = |build| if build { " and built a dwelling" } else { "" };
    let target = |t: tm_core::game::SpadeTarget| format!("{} to {}", loc(t.at), terrain(t.terrain));
    Some(match action {
        Action::Construction(Upgrade { at, building }) => format!(
            "Upgraded {} to {}",
            loc(at),
            format!("{building:?}").replace("TradingHouse", "Trading house")
        ),
        Action::Construction(Transform {
            at,
            build: true,
            steps: 0,
            ..
        }) => format!("Built dwelling at {}", loc(at)),
        Action::Construction(Transform {
            at,
            terrain: t,
            build,
            ..
        }) => format!("Transformed {} to {}{}", loc(at), terrain(t), built(build)),
        Action::Economic(e) => match e {
            FinishTurn => return None,
            Burn(n) => format!("Burned {n} power"),
            Convert(c, n) => {
                use tm_core::resources::Conversion::*;
                let (from, to) = match c {
                    PowerToCoins => ("power", "coins"),
                    PowerToWorkers => ("power", "workers"),
                    PowerToPriests => ("power", "priests"),
                    PriestsToWorkers => ("priests", "workers"),
                    WorkersToCoins => ("workers", "coins"),
                    AlchemistPointsToCoins => ("VP", "coins"),
                    AlchemistCoinsToPoints => ("coins", "VP"),
                };
                format!("Converted {from} → {to} ×{n}")
            }
            Advance(t) => format!("Advanced {t:?}"),
            Pass(Some(c)) => format!("Passed · took {}", card(c)),
            Pass(None) => "Passed".into(),
            DiscardCultSpades(n) => format!("Discarded {n} cult spade(s)"),
        },
        Action::Priest { track, spaces } => format!("Sent priest to {track:?} (+{spaces})"),
        Action::Reward(r) => match r {
            Leech(Response::AcceptMaximum) => format!(
                "Accepted {amount} power ({} VP cost)",
                amount.saturating_sub(1)
            ),
            Leech(Response::Decline) => format!("Declined {amount} power"),
            Favor(i) => format!(
                "Took {} {} favor",
                ["Fire", "Water", "Earth", "Air"][i as usize % 4],
                3 - i / 4
            ),
            Ordination(n) => format!("Converted {n} workers to priests"),
            Cultists(track) => format!("Advanced {track:?} with Cultists"),
            Town { at, tile } => format!("Founded town at {} · {tile:?}", loc(at)),
            TownCultTop(t) => format!(
                "Reached top of {}",
                ["Fire", "Water", "Earth", "Air"][t as usize]
            ),
            HalflingSpade { at, terrain: t } | CultSpade { at, terrain: t } => {
                format!("Dug {} to {}", loc(at), terrain(t))
            }
            HalflingDwelling(at) => format!("Built dwelling at {}", loc(at)),
            HalflingSkip => "Skipped dwelling".into(),
        },
        Action::Power(p) | Action::PowerWithCoins(p) => match p {
            PowerMove::Bridge { a, b, .. } => format!("Built bridge {}–{}", loc(a), loc(b)),
            PowerMove::Block(k) | PowerMove::Gain(k) => format!("Power action · {k:?}"),
            PowerMove::Spades {
                first,
                second,
                build,
                ..
            } => format!(
                "Power spades · {}{}",
                [first, second]
                    .into_iter()
                    .flatten()
                    .map(target)
                    .collect::<Vec<_>>()
                    .join(", "),
                built(build)
            ),
        },
        Action::Special(a) => match a {
            Cult { track, source } => format!("Advanced {track:?} with {source:?}"),
            WitchesRide(h) => format!("Witches’ ride · dwelling at {}", loc(h)),
            SwarmlingsUpgrade(h) => format!("Free trading house at {}", loc(h)),
            ChaosDoubleTurn => "Started double turn".into(),
            GiantsTransform { at, build } | Sandstorm { at, build } => {
                format!("Transformed {}{}", loc(at), built(build))
            }
            BonusSpade { first, build } => {
                format!("Bonus spade · {}{}", target(first), built(build))
            }
        },
        Action::Variant(_) => "Faction action".into(),
    })
}
