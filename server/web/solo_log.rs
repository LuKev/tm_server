use serde_json::{json, Value};
use std::io::Write;

pub struct Journal {
    pub code: String,
    seq: u64,
    pub finished: bool,
}

impl Journal {
    pub fn new(code: String) -> Self {
        Self {
            code,
            seq: 0,
            finished: false,
        }
    }

    pub fn record(&mut self, mut entry: Value) {
        entry["seq"] = json!(self.seq);
        entry["ms"] = json!(protocol::now());
        self.seq += 1;
        // A closed logging pipe must not poison the live game's mutex.
        let _ = writeln!(std::io::stdout().lock(), "tm_solo_{} {}", self.code, entry);
    }
}

// Never serialize raw requests: they can include the private URL, player
// identity, arbitrary client data, or fields added in a later protocol.
pub fn request(p: &Value) -> Value {
    let kind = p["type"]
        .as_str()
        .filter(|&k| {
            matches!(
                k,
                "setup_dwelling"
                    | "setup_bonus_card"
                    | "set_player_options"
                    | "confirm_turn"
                    | "undo_turn"
                    | "solo_undo"
                    | "fast_auction_submit_bids"
                    | "finish_turn"
                    | "burn_power"
                    | "pass"
                    | "advance_shipping"
                    | "advance_digging"
                    | "accept_leech"
                    | "decline_leech"
                    | "select_favor_tile"
                    | "select_town_tile"
                    | "select_town_cult_top"
                    | "select_cultists_track"
                    | "darklings_ordination"
                    | "halflings_apply_spade"
                    | "halflings_build_dwelling"
                    | "halflings_skip_dwelling"
                    | "use_cult_spade"
                    | "discard_pending_spade"
                    | "conversion"
                    | "send_priest"
                    | "special_action_use"
                    | "power_bridge_place"
                    | "engineers_bridge"
                    | "power_action_claim"
                    | "upgrade_building"
                    | "transform_build"
            )
        })
        .unwrap_or("unknown");
    let mut params = json!({});
    if let Some(fields) = p["params"].as_object() {
        for (k, v) in fields {
            match k.as_str() {
                "bids" if kind == "fast_auction_submit_bids" => {
                    for faction in tm_core::setup::Faction::ALL {
                        let name = format!("{faction:?}");
                        if let Some(bid) = v[&name].as_u64().filter(|&b| b <= 40) {
                            params["bids"][name] = json!(bid);
                        }
                    }
                }
                "hex" | "targetHex" | "secondHex" | "upgradeHex" | "bridgeHex1" | "bridgeHex2"
                | "fromHex" | "toHex" | "anchorHex" => {
                    if let (Some(q), Some(r)) = (v["q"].as_i64(), v["r"].as_i64()) {
                        params[k] = json!({"q":q,"r":r});
                    }
                }
                "tracks" => {
                    if let Some(a) = v.as_array() {
                        params[k] = json!(a
                            .iter()
                            .take(4)
                            .filter_map(Value::as_u64)
                            .collect::<Vec<_>>());
                    }
                }
                "conversionType"
                    if matches!(
                        v.as_str(),
                        Some(
                            "power_to_coin"
                                | "power_to_worker"
                                | "power_to_priest"
                                | "priest_to_worker"
                                | "worker_to_coin"
                                | "alchemists_vp_to_coin"
                                | "alchemists_coin_to_vp"
                        )
                    ) =>
                {
                    params[k] = v.clone()
                }
                "autoLeechMode"
                    if matches!(
                        v.as_str(),
                        Some(
                            "off"
                                | "accept_1"
                                | "accept_2"
                                | "accept_3"
                                | "accept_4"
                                | "decline_vp"
                        )
                    ) =>
                {
                    params[k] = v.clone()
                }
                "snowShamansUpgrade" | "passUpgrade"
                    if matches!(v.as_str(), Some("shipping" | "digging")) =>
                {
                    params[k] = v.clone()
                }
                "buildDwelling" | "useSkip" | "secondUseSkip" | "declineReward" | "useCoins"
                | "autoConvertOnPass" | "confirmActions" | "showIncomePreview"
                | "targetTerrain" | "secondTerrain" | "track" | "cultTrack" | "amount"
                | "bonusCard" | "tileType" | "favorTile" | "workersToConvert" | "spades"
                | "count" | "spaces" | "spacesToClimb" | "specialActionType" | "actionType"
                | "powerActionType" | "spadeActionVersion" | "newBuildingType" | "terrainSteps"
                    if v.is_boolean() || v.is_number() =>
                {
                    params[k] = v.clone()
                }
                _ => (),
            }
        }
    }
    json!({"type":kind,"params":params,"expectedRevision":p["expectedRevision"].as_u64()})
}

#[test]
fn action_log_omits_private_and_unrecognized_fields() {
    let action = json!({"type":"use_cult_spade","gameID":"secret","playerID":"secret","actionId":"secret",
        "params":{"hex":{"q":3,"r":5,"note":"secret"},"spades":2,"targetTerrain":1,
        "tracks":["secret"],"conversionType":"secret","comment":"secret","amount":"secret"}});
    let logged = request(&action);
    assert!(!logged.to_string().contains("secret"));
    assert_eq!(logged["params"]["hex"], json!({"q":3,"r":5}));
    assert_eq!(logged["params"]["spades"], 2);
    assert_eq!(request(&json!({"type":"secret"}))["type"], "unknown");
    let bid = request(&json!({"type":"fast_auction_submit_bids",
        "params":{"bids":{"Giants":2,"Darklings":40,"secret":13}}}));
    assert_eq!(bid["params"]["bids"], json!({"Giants":2,"Darklings":40}));
}
