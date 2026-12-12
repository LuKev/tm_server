use std::collections::BTreeMap;
use tm_core::maps::{Layout, Map};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Board {
    BuiltIn(Map),
    Custom { name: String, layout: Layout },
}

impl Board {
    pub fn id(&self) -> &'static str {
        match self {
            Self::BuiltIn(map) => map.id(),
            Self::Custom { .. } => "custom",
        }
    }

    pub fn layout(&self) -> Layout {
        match self {
            Self::BuiltIn(id) => id.layout(),
            Self::Custom { layout, .. } => layout.clone(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Options {
    pub name: String,
    pub max_players: usize,
    pub board: Board,
    pub fan_factions: bool,
    pub fire_ice_factions: bool,
    pub fire_ice_scoring: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Table {
    pub id: u64,
    pub options: Options,
    pub created_ms: i64,
    pub host: String,
    pub players: Vec<String>,
    pub started: bool,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    Missing,
    Started,
    Full,
    AlreadySeated(u64),
    NotSeated,
    InvalidCapacity,
    NotFull,
    EmptyName,
}

#[derive(Default)]
pub struct Lobby {
    last_id: u64,
    tables: BTreeMap<u64, Table>,
    open: BTreeMap<String, u64>,
}

impl Lobby {
    // The reverse index is a bijection on seats of open tables only.
    // Started games retain their roster while names become available again.
    fn consistent(&self) -> bool {
        let mut seats = 0;
        for (&id, t) in &self.tables {
            if id != t.id
                || t.players.len() > t.options.max_players
                || (t.started && t.players.len() != t.options.max_players)
                || (!t.host.is_empty() && !t.players.contains(&t.host))
            {
                return false;
            }
            if !t.started {
                seats += t.players.len();
                if t.players
                    .iter()
                    .any(|name| self.open.get(name) != Some(&id))
                {
                    return false;
                }
            }
        }
        seats == self.open.len()
    }

    pub fn get(&self, id: u64) -> Option<&Table> {
        self.tables.get(&id)
    }
    pub fn list(&self) -> impl Iterator<Item = &Table> {
        self.tables.values()
    }

    pub fn create(
        &mut self,
        host: &str,
        mut options: Options,
        created_ms: i64,
    ) -> Result<u64, Error> {
        let host = host.trim();
        if let Some(&id) = self.open.get(host) {
            return Err(Error::AlreadySeated(id));
        }
        if !(2..=5).contains(&options.max_players) {
            return Err(Error::InvalidCapacity);
        }
        options.fire_ice_scoring = match options.fire_ice_scoring.trim() {
            "" => "off",
            v => v,
        }
        .to_owned();
        self.last_id += 1;
        let id = self.last_id;
        let mut players = Vec::with_capacity(options.max_players);
        if !host.is_empty() {
            players.push(host.to_owned());
            self.open.insert(host.to_owned(), id);
        }
        self.tables.insert(
            id,
            Table {
                id,
                options,
                created_ms,
                host: host.into(),
                players,
                started: false,
            },
        );
        debug_assert!(self.consistent());
        Ok(id)
    }

    pub fn join(&mut self, id: u64, name: &str) -> Result<(), Error> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::EmptyName);
        }
        let t = self.tables.get_mut(&id).ok_or(Error::Missing)?;
        if t.started {
            return Err(Error::Started);
        }
        if let Some(&other) = self.open.get(name) {
            return if other == id {
                Ok(())
            } else {
                Err(Error::AlreadySeated(other))
            };
        }
        if t.players.len() >= t.options.max_players {
            return Err(Error::Full);
        }
        t.players.push(name.to_owned());
        self.open.insert(name.to_owned(), id);
        debug_assert!(self.consistent());
        Ok(())
    }

    pub fn leave(&mut self, id: u64, name: &str) -> Result<(), Error> {
        let name = name.trim();
        let t = self.tables.get_mut(&id).ok_or(Error::Missing)?;
        if t.started {
            return Err(Error::Started);
        }
        let i = t
            .players
            .iter()
            .position(|p| p == name)
            .ok_or(Error::NotSeated)?;
        t.players.remove(i);
        self.open.remove(name);
        if t.players.is_empty() {
            self.tables.remove(&id);
        } else if t.host == name {
            t.host.clone_from(&t.players[0]);
        }
        debug_assert!(self.consistent());
        Ok(())
    }

    pub fn start(&mut self, id: u64) -> Result<(), Error> {
        let t = self.tables.get_mut(&id).ok_or(Error::Missing)?;
        if t.players.len() != t.options.max_players {
            return Err(Error::NotFull);
        }
        if !t.started {
            t.started = true;
            for p in &t.players {
                self.open.remove(p);
            }
        }
        debug_assert!(self.consistent());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn options() -> Options {
        Options {
            name: "Test".into(),
            max_players: 2,
            board: Board::BuiltIn(Map::Base),
            fan_factions: false,
            fire_ice_factions: false,
            fire_ice_scoring: String::new(),
        }
    }
    #[test]
    fn seating_and_host_handoff() {
        let mut l = Lobby::default();
        let a = l.create(" A ", options(), 1).unwrap();
        let b = l.create("B", options(), 2).unwrap();
        assert_eq!(l.start(a), Err(Error::NotFull));
        assert_eq!(l.join(a, "B"), Err(Error::AlreadySeated(b)));
        l.join(a, " C ").unwrap();
        l.join(a, "C").unwrap();
        assert_eq!(l.join(a, "D"), Err(Error::Full));
        l.leave(a, "A").unwrap();
        assert_eq!(l.get(a).unwrap().host, "C");
        l.join(b, "A").unwrap();
        l.leave(a, "C").unwrap();
        assert!(l.get(a).is_none());
        l.start(b).unwrap();
        let c = l.create("A", options(), 3).unwrap();
        l.start(b).unwrap();
        assert_eq!(l.create("A", options(), 4), Err(Error::AlreadySeated(c)));
        assert_eq!(l.leave(b, "A"), Err(Error::Started));
        assert_eq!(l.join(b, "C"), Err(Error::Started));
        assert_eq!(l.list().count(), 2);
    }
}
