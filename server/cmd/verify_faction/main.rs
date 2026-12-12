//! Exercise both seats against a running local server.
use serde_json::{json, Value};
use std::{collections::VecDeque, error::Error, net::TcpStream, time::Duration};
use tungstenite::{client, Message, WebSocket};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Client {
    socket: WebSocket<TcpStream>,
    pending: VecDeque<Value>,
}
impl Client {
    fn connect(port: u16) -> Result<Self> {
        let stream = TcpStream::connect(("127.0.0.1", port))?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        stream.set_write_timeout(Some(Duration::from_secs(10)))?;
        let (socket, _) = client(format!("ws://127.0.0.1:{port}/api/ws"), stream)?;
        Ok(Self {
            socket,
            pending: VecDeque::new(),
        })
    }
    fn send(&mut self, kind: &str, payload: Value) -> Result<()> {
        let v = json!({"type":kind,"payload":payload});
        self.socket.send(Message::Text(v.to_string().into()))?;
        Ok(())
    }
    fn wait(&mut self, kind: &str) -> Result<Value> {
        for _ in 0..100 {
            if let Some(m) = self.pending.pop_front() {
                if m["type"] == kind {
                    return Ok(m["payload"].clone());
                }
                if m["type"] == "error" || m["type"] == "action_rejected" {
                    return Err(m.to_string().into());
                }
            } else if let Message::Text(text) = self.socket.read()? {
                for line in text.lines() {
                    self.pending.push_back(serde_json::from_str(line)?)
                }
            }
        }
        Err(format!("missing {kind}").into())
    }
}

fn main() -> Result<()> {
    let port = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "8080".into())
        .parse()?;
    verify(port)
}

fn verify(port: u16) -> Result<()> {
    let mut alice = Client::connect(port)?;
    let mut bob = Client::connect(port)?;
    alice.send(
        "create_game",
        json!({"name":"VerifyGame","creator":"Alice","maxPlayers":2}),
    )?;
    let created = alice.wait("game_created")?;
    let id = created["gameId"].as_str().ok_or("missing game ID")?;
    bob.send("join_game", json!({"id":id,"name":"Bob"}))?;
    bob.wait("game_joined")?;
    alice.send(
        "start_game",
        json!({"gameID":id,"randomizeTurnOrder":false}),
    )?;
    let mut state = alice.wait("game_state_update")?;
    for (player, faction) in [("Alice", "Nomads"), ("Bob", "Witches")] {
        let turn = state["currentTurn"]
            .as_u64()
            .ok_or("missing current turn")? as usize;
        if state["phase"] != 1 || state["turnOrder"][turn] != player {
            return Err(format!("expected {player} to select a faction").into());
        }
        let socket = if player == "Alice" {
            &mut alice
        } else {
            &mut bob
        };
        socket.send("perform_action",json!({"gameID":id,"type":"select_faction","params":{"faction":faction},"expectedRevision":state["revision"],"actionId":player}))?;
        state = alice.wait("game_state_update")?;
    }
    if state["phase"] != 0
        || state["players"]["Alice"]["faction"] != 1
        || state["players"]["Bob"]["faction"] != 7
    {
        return Err(format!(
            "unexpected phase {} or factions {}, {}",
            state["phase"],
            state["players"]["Alice"]["faction"],
            state["players"]["Bob"]["faction"]
        )
        .into());
    }
    for step in 0..7 {
        let (kind, params, player) = match state["setupSubphase"].as_str() {
            Some("dwellings") => {
                let idx = state["setupDwellingIndex"]
                    .as_u64()
                    .ok_or("missing dwelling index")? as usize;
                let player = state["setupDwellingOrder"][idx]
                    .as_str()
                    .ok_or("missing dwelling owner")?;
                let home = if player == "Alice" { 6 } else { 3 };
                let tile = state["map"]["hexes"]
                    .as_object()
                    .ok_or("missing hexes")?
                    .values()
                    .find(|h| h["terrain"] == home && h["building"].is_null())
                    .ok_or("no home terrain")?;
                ("setup_dwelling", json!({"hex":tile["coord"]}), player)
            }
            Some("bonus_cards") => {
                let idx = state["setupBonusIndex"]
                    .as_u64()
                    .ok_or("missing bonus index")? as usize;
                let player = state["setupBonusOrder"][idx]
                    .as_str()
                    .ok_or("missing bonus owner")?;
                let card = state["bonusCards"]["available"]
                    .as_object()
                    .ok_or("missing cards")?
                    .keys()
                    .next()
                    .ok_or("no bonus card")?
                    .parse::<u8>()?;
                ("setup_bonus_card", json!({"bonusCard":card}), player)
            }
            _ => return Err(format!("unexpected setup phase at step {step}").into()),
        };
        let socket = if player == "Alice" {
            &mut alice
        } else {
            &mut bob
        };
        socket.send("perform_action",json!({"gameID":id,"type":kind,"params":params,"actionId":format!("setup-{step}"),"expectedRevision":state["revision"]}))?;
        socket.wait("action_accepted")?;
        state = alice.wait("game_state_update")?;
    }
    if state["phase"] != 3 || state["round"]["round"] != 1 {
        return Err(format!(
            "unexpected phase {} round {}",
            state["phase"], state["round"]
        )
        .into());
    }
    println!("Verified Nomads and Witches reached round one in game {id}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        net::TcpListener,
        process::{Child, Command},
        thread,
    };

    struct Server(Child);
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn against(binary: &str) -> Result<()> {
        let port = TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port();
        let mut server = Server(Command::new(binary).env("PORT", port.to_string()).spawn()?);
        for _ in 0..200 {
            if let Some(status) = server.0.try_wait()? {
                return Err(format!("server exited {status}").into());
            }
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return verify(port);
            }
            thread::sleep(Duration::from_millis(25));
        }
        Err("server unavailable".into())
    }
    #[test]
    fn rust_setup() -> Result<()> {
        against(env!("RUST_SERVER"))
    }
}
