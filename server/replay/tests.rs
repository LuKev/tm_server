use super::*;
use std::fs;

#[test]
fn archived_league_results() {
    let mut games = 0;
    for batch in [
        "snellman_batch",
        "snellman_batch_s60_63",
        "snellman_batch_s64_66",
    ] {
        let dir = format!("internal/replay/testdata/{batch}");
        let manifest: Value =
            serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap())
                .unwrap();
        for game in manifest["games"].as_array().unwrap() {
            let name = game["log_file"].as_str().unwrap();
            let text = fs::read_to_string(format!("{dir}/{name}")).unwrap();
            let log = Log::parse(&text, "auto").unwrap_or_else(|e| panic!("{name}: {e}"));
            log.validate().unwrap_or_else(|e| panic!("{name}: {e}"));
            let exported = if games % 2 == 0 {
                log.concise()
            } else {
                log.compact()
            };
            let copy = Log::parse(&exported, "concise").unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(copy.len(), log.len(), "{name}");
            let mut roundtrip = Replay::new(name, copy).unwrap();
            roundtrip.seek(roundtrip.log.len()).unwrap();
            let mut replay = Replay::new(name, log).unwrap_or_else(|e| panic!("{name}: {e}"));
            replay
                .seek(replay.log.len())
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(roundtrip.state["map"], replay.state["map"], "{name}");
            assert_eq!(
                roundtrip.state["players"], replay.state["players"],
                "{name}"
            );
            assert_eq!(replay.state["round"]["round"], 6, "{name}");
            assert!(replay.state["finished"].as_bool().unwrap());
            for (p, vp) in game["expected_total_vp"].as_object().unwrap() {
                let player = &replay.state["players"][canonical(p).unwrap()];
                assert_eq!(
                    &roundtrip.state["players"][canonical(p).unwrap()]["victoryPoints"],
                    vp,
                    "round trip {name} {p}"
                );
                assert_eq!(&player["victoryPoints"], vp, "{name} {p}");
                assert!(
                    !player["buildings"].as_object().unwrap().is_empty(),
                    "{name} {p}"
                );
            }
            games += 1
        }
    }
    assert_eq!(games, 70);
}
#[test]
fn concise_rewind() {
    let log = Log::parse(
        &fs::read_to_string("internal/notation/concise_log.txt").unwrap(),
        "auto",
    )
    .unwrap();
    let parsed = Log::parse(&log.concise(), "concise").unwrap();
    assert_eq!(log.len(), parsed.len());
    let mut replay = Replay::new("demo", log).unwrap();
    let start = replay.state.clone();
    replay.seek(10).unwrap();
    let halfway = replay.state.clone();
    replay.seek(replay.log.len()).unwrap();
    assert_eq!(replay.state["finished"], true);
    replay.seek(0).unwrap();
    assert_eq!(replay.state, start);
    replay.seek(10).unwrap();
    assert_eq!(replay.state, halfway);
}
#[test]
fn bga_replay_requires_missing_info_before_seeking() {
    let text = "A One is playing the Witches Faction (with 26 VP Starting VPs)
B is playing the Halflings Faction (with 37 VP Starting VPs)
A One places a Dwelling [F4]
B places a Dwelling [F5]
B chooses 1 Bonus card
A One chooses 1 Bonus card
~ Income phase ~
A One gets 3 workers 0 Priests 2 coins 3 power (Income)
A One upgrades a Dwelling to a Trading house for 2 workers 3 coins [F4]
A One gets 3 VP (Scoring tile bonus)
B gets 1 power via Structures [F4]";
    let log = Log::parse(text, "auto").unwrap();
    let mut r = Replay::new("42", log).unwrap();
    r.seek(2).unwrap();
    assert_eq!(r.seek(4).unwrap_err()["type"], "initial_bonus_card");
    assert_eq!(r.index, 2);
    r.provide(&json!({"bonusCardSelections":{"0":{"Witches":"BON-SPD","Halflings":"BON-P"}}}))
        .unwrap();
    r.seek(r.log.len()).unwrap();
    let p = &r.state["players"]["Witches"];
    assert_eq!(p["victoryPoints"], 29);
    assert_eq!(p["resources"]["coins"], 14);
    assert_eq!(p["resources"]["workers"], 4);
    assert_eq!(r.state["bonusCards"]["playerCards"]["Witches"], 4);
}
#[test]
fn extract_html() {
    let text=html_text(r#"<div class="gamelogreview">Player gets <div class="tmlogs_icon"><div class="workers_amount">2</div></div> (Income)</div>"#).unwrap();
    assert_eq!(text, "Player gets 2 workers (Income)");
    let text=html_text(r#"<table id="ledger"><tr><th colspan="3">Round 1 income</th></tr><tr><td>witches</td><td>20 VP</td><td>build F4</td></tr></table>"#).unwrap();
    assert_eq!(text, "Round 1 income\nwitches\t20 VP\tbuild F4");
}
#[test]
fn snapshot_preserves_replay_fields() {
    let mut r = Replay::new(
        "sample",
        Log::parse(
            "Witches | Halflings\nS-F4 | S-F5\nBON-SPD | BON-P\nRound 1\nUP-TH-F4 | ->F3",
            "concise",
        )
        .unwrap(),
    )
    .unwrap();
    r.seek(r.log.len()).unwrap();
    let document = snapshot::generate(&r.state).unwrap();
    let s = snapshot::parse(&document).unwrap();
    let mut invalid = s.clone();
    invalid["TurnOrder"] = json!(["Witches", "Witches"]);
    assert!(snapshot::parse(&invalid.to_string()).is_err());
    let restored = snapshot::restore(&document).unwrap();
    assert_eq!(restored["map"], r.state["map"]);
    assert_eq!(
        restored["players"]["Witches"]["resources"],
        r.state["players"]["Witches"]["resources"]
    );
    assert_eq!(s["Phase"], "Action");
    assert!(s["Players"]["Witches"]["Map"]
        .as_str()
        .unwrap()
        .ends_with(":TP"));
    assert_eq!(s["Players"]["Halflings"]["Bonus"], "Priest Income");
    assert_eq!(s["State"]["CultBoard"]["Fire"][0], "Halflings");
}
#[test]
fn concise_errors_include_location() {
    let e = Log::parse("Witches | Halflings\nBADTOKEN |", "concise").unwrap_err();
    assert!(e.contains("line 2, column 1"));
}
#[test]
fn snellman_header_variants() {
    let text="round 1 scoring: score9, TE >> 4\tshow history\nRound 2 scoring tile: SCORE3, D >> 2\tshow history\nRemoving bonus tile BON4\tshow history\nRemoving tile BON7\tshow history\ncultists\t20 VP\tsetup\nengineers\t20 VP\tsetup\nRound 1, turn 1\ncultists\t20 VP\tupgrade E6 to TP";
    let log = Log::parse(text, "auto").unwrap();
    assert_eq!(log.scoring, ["SCORE9", "SCORE3"]);
    assert_eq!(log.cards.len(), 8);
    assert_eq!(log.events[0].code, "UP-TH-E6");
}
#[test]
fn bga_expansion_and_cancel() {
    let log=Log::parse("A is playing the Riverwalkers Faction\nB is playing the Treasurers Faction\n~ Income phase ~\nA spends 1 coins to unlock 1 Priests from mountains Terrain cycle (Riverwalkers ability) (Income)\nB places 1 workers 1 Priests 3 coins into their Safe (Income)\n~ Action phase ~\nA upgrades a Dwelling to a Trading house for 2 workers 3 coins [D2]\nB declines getting Power via Structures [D2]\nA cancels their move\nA upgrades a Dwelling to a Trading house for 2 workers 3 coins [C2]","auto").unwrap();
    assert_eq!(log.events.len(), 3);
    let mut r = Replay::new("sample", log).unwrap();
    r.seek(3).unwrap();
    assert_eq!(
        r.state["players"]["Riverwalkers"]["unlockedTerrains"]["4"],
        true
    );
    assert_eq!(r.state["players"]["Treasurers"]["treasuryCoins"], 3);
}

#[tokio::test]
async fn replay_http_session() {
    let dir = std::env::var_os("TEST_TMPDIR").expect("Bazel test directory");
    std::env::set_var("SCRIPTS_DIR", dir);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api/replay", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, router()).await.unwrap() });
    let client = reqwest::Client::new();
    let post =
        |route: &str, value: Value| client.post(format!("{base}/{route}")).json(&value).send();
    let game = json!({"gameId":"test"});
    assert_eq!(
        post("start", json!({"gameId":"../outside"}))
            .await
            .unwrap()
            .status(),
        400
    );
    let source="A is playing the Witches Faction\nB is playing the Halflings Faction\nA places a Dwelling [F4]\nB places a Dwelling [F5]\nB chooses 1 Bonus card\nA chooses 1 Bonus card";
    let status = post(
        "import_text",
        json!({"gameId":"test","logText":source,"format":"bga"}),
    )
    .await
    .unwrap()
    .status();
    assert_eq!(status, 200);
    let meta = post("start", game.clone())
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(meta["missingInfo"]["GlobalScoringTiles"], true);
    assert_eq!(meta["totalActions"], 4);
    let state = post("next", game.clone())
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(state["revision"], 1);
    assert_eq!(
        post("jump", json!({"gameId":"test","index":4}))
            .await
            .unwrap()
            .status(),
        409
    );
    let current = client
        .get(format!("{base}/state?gameId=test"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(current, state);
    let info = json!({"bonusCards":["BON-P","BON-WP","BON-SPD","BON-TP","BON-BB"],"scoringTiles":["SCORE1","SCORE2","SCORE3","SCORE4","SCORE5","SCORE6"],"bonusCardSelections":{"0":{"Witches":"BON-P","Halflings":"BON-WP"}}});
    assert_eq!(
        post("provide_info", json!({"gameId":"test","info":info}))
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(
        post("jump", json!({"gameId":"test","index":4}))
            .await
            .unwrap()
            .status(),
        200
    );
    let snapshot = client
        .get(format!("{base}/snapshot?gameId=test"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(
        snapshot::parse(&snapshot).unwrap()["Players"]["Witches"]["Bonus"],
        "Priest Income"
    );
    let reset = post("start", json!({"gameId":"test","restart":true}))
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(reset["currentIndex"], 0);
    assert!(reset["missingInfo"].is_null());
    server.abort();
}

#[test]
fn expansion_overrides_follow_the_recorded_events_on_rewind() {
    let mut log=Log::parse("Game board: Fjords\nA is playing the Acolytes Faction\nB is playing the Selkies Faction\n~ Action phase ~\nB builds a Dwelling for 1 workers 2 coins + 1 workers (Selkies Ability) [R~C4]\nA transforms a Terrain space plains → volcano [A1]", "bga").unwrap();
    let config = fs::read_to_string("internal/replay/testdata/bga_654969016_config.yaml").unwrap();
    log.provide(&serde_yaml::from_str(&config).unwrap());
    let mut game = Replay::new("example", log).unwrap();
    assert_eq!(game.log.events[1].payment, Some(1));
    game.seek(2).unwrap();
    assert_eq!(
        game.state["map"]["hexes"]["5,2"]["building"]["ownerPlayerId"],
        "Selkies"
    );
    assert_eq!(game.state["map"]["hexes"]["5,2"]["terrain"], 7);
    assert_eq!(game.state["players"]["Acolytes"]["cults"]["1"], 0);
    let expected = game.state.clone();
    game.seek(0).unwrap();
    game.seek(2).unwrap();
    assert_eq!(game.state, expected);
}

#[test]
fn navigation_prefixes_and_rejected_corrections_are_atomic() {
    let mut count = 0;
    for card in ["BON-?", "BON-P", "BON-SPD"] {
        let text = format!("Witches | Halflings\nS-F4 |\n{card} | S-F5");
        let log = Log::parse(&text, "concise").unwrap();
        for start in 0..=3 {
            let mut current = Replay::new("cursor", log.clone()).unwrap();
            if current.seek(start).is_err() {
                assert!(card == "BON-?" && start >= 2);
                continue;
            }
            count += 1;
            let before = current.state().clone();
            assert!(current
                .provide(&json!({"river_build_hexes":{"Witches":["bad"]}}))
                .is_err());
            assert_eq!(current.state(), &before);
            for end in 0..=4 {
                current.seek(start).unwrap();
                let mut oracle = Replay::new("cursor", log.clone()).unwrap();
                if end > 3 || (card == "BON-?" && end >= 2) {
                    assert!(current.seek(end).is_err());
                    assert_eq!(current.index(), start);
                    assert_eq!(current.state(), &before);
                } else {
                    oracle.seek(end).unwrap();
                    current.seek(end).unwrap();
                    assert_eq!(current.state(), oracle.state());
                }
            }
        }
    }
    assert_eq!(count, 10);
}
