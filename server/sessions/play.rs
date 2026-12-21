//! A session begins at the first action after setup. Only committed rules
//! actions enter the replay. Request IDs and elapsed time belong to the session.
use crate::clock::Timers;
use std::collections::HashSet;
use tm_core::game::{Action, EconomicAction, Game, RewardAction};
use tm_core::leech::Response;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Event {
    Action {
        seat: usize,
        action: Action,
    },
    Conversion {
        seat: usize,
        kind: tm_core::resources::Conversion,
        amount: u32,
    },
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Command {
    Play(Action),
    Pass {
        card: Option<u8>,
        shipping: bool,
        overflow: u32,
        spend: u32,
    },
    Confirm,
    Undo,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Error {
    Stale(u64),
    Invalid(&'static str),
    NoConfirmation,
    WrongSeat,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct Receipt {
    pub revision: u64,
    pub duplicate: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Confirmation {
    // Main actions still need FinishTurn. Passing already advanced the round.
    Main,
    Passed,
}

#[derive(Clone)]
struct Checkpoint<const N: usize> {
    owner: usize,
    kind: Confirmation,
    state: Game<usize, N>,
    index: usize,
}

#[derive(Clone)]
pub struct Session<const N: usize> {
    initial: Game<usize, N>,
    game: Game<usize, N>,
    history: Vec<Event>,
    pending: Option<Checkpoint<N>>,
    confirm: [bool; N],
    timers: Option<Timers<N>>,
    applied: HashSet<String>,
    revision: u64,
}

impl<const N: usize> Session<N> {
    pub fn new(
        game: Game<usize, N>,
        confirm: [bool; N],
        timers: Option<Timers<N>>,
        now: i64,
    ) -> Self {
        let mut s = Self {
            initial: game.clone(),
            game,
            history: Vec::new(),
            pending: None,
            confirm,
            timers,
            applied: HashSet::new(),
            revision: 0,
        };
        s.sync(now);
        s
    }
    pub fn state(&self) -> &Game<usize, N> {
        &self.game
    }
    /// Unlike the saved replay, this includes unconfirmed actions (e.g. a
    /// building that has just triggered an opponent's leech decision).
    pub fn live_events(&self) -> &[Event] {
        &self.history
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn timers(&self) -> Option<&Timers<N>> {
        self.timers.as_ref()
    }
    pub fn set_confirmation(&mut self, seat: usize, enabled: bool) {
        self.confirm[seat] = enabled;
    }
    pub fn convert(
        &mut self,
        seat: usize,
        kind: tm_core::resources::Conversion,
        amount: u32,
    ) -> Result<(), &'static str> {
        if seat >= N || amount == 0 {
            return Err("invalid conversion");
        }
        self.game.apply_replay_conversion(seat, kind, amount)?;
        self.history.push(Event::Conversion { seat, kind, amount });
        self.revision += 1;
        Ok(())
    }
    pub fn confirmation(&self) -> Option<usize> {
        self.pending.as_ref().map(|p| p.owner)
    }
    pub fn can_undo(&self) -> bool {
        self.committed_len() < self.history.len()
    }
    fn resolving_pass_rewards(&self) -> bool {
        self.game.pending_variant()
            || matches!(
                self.game.rounds().phase(),
                tm_core::rounds::Phase::CultSpades { .. }
            )
    }
    pub fn decision(&self) -> Option<usize> {
        match &self.pending {
            Some(p) if p.kind == Confirmation::Passed && !self.resolving_pass_rewards() => {
                Some(p.owner)
            }
            _ => self.game.decision_owner(),
        }
    }
    fn sync(&mut self, now: i64) {
        let owner = self.decision();
        if let Some(t) = &mut self.timers {
            t.sync(owner.as_slice(), now);
        }
    }

    pub fn execute(
        &mut self,
        seat: usize,
        command: Command,
        id: &str,
        expected: Option<u64>,
        now: i64,
    ) -> Result<Receipt, Error> {
        if !id.is_empty() && self.applied.contains(id) {
            return Ok(Receipt {
                revision: self.revision,
                duplicate: true,
            });
        }
        if expected.is_some_and(|v| v != self.revision) {
            return Err(Error::Stale(self.revision));
        }
        if self.decision() != Some(seat) {
            return Err(Error::WrongSeat);
        }
        let committed = self.committed_len();
        match command {
            Command::Play(_) | Command::Pass { .. } => {
                let mut prefix = Vec::new();
                let action = match command {
                    Command::Play(a) => a,
                    Command::Pass {
                        card,
                        shipping,
                        overflow,
                        spend,
                    } => {
                        use tm_core::resources::Conversion;
                        if shipping {
                            let upgrade = self
                                .game
                                .variant_choices()
                                .into_iter()
                                .find(|a| a.kind == "snowShipping")
                                .ok_or(Error::Invalid("shipping unavailable"))?;
                            prefix.push(Action::Variant(upgrade));
                        }
                        for (kind, n) in [
                            (Conversion::PriestsToWorkers, overflow),
                            (Conversion::PowerToCoins, spend),
                        ] {
                            if n > 0 {
                                prefix.push(Action::Economic(EconomicAction::Convert(kind, n)))
                            }
                        }
                        Action::Economic(EconomicAction::Pass(card))
                    }
                    _ => unreachable!(),
                };
                if self
                    .pending
                    .as_ref()
                    .is_some_and(|p| p.kind == Confirmation::Passed)
                    && !self.resolving_pass_rewards()
                    || self.pending.is_some()
                        && matches!(action, Action::Economic(EconomicAction::FinishTurn))
                {
                    return Err(Error::Invalid("confirm or undo the turn"));
                }
                let mut next = self.game.clone();
                for &step in &prefix {
                    next.apply(seat, step).map_err(Error::Invalid)?;
                }
                next.apply(seat, action).map_err(Error::Invalid)?;
                let pass = matches!(action, Action::Economic(EconomicAction::Pass(_)));
                if self.confirm[seat]
                    && self.pending.is_none()
                    && (pass || (!self.game.main_action_taken() && next.main_action_taken()))
                {
                    self.pending = Some(Checkpoint {
                        owner: seat,
                        kind: if pass {
                            Confirmation::Passed
                        } else {
                            Confirmation::Main
                        },
                        state: self.game.clone(),
                        index: self.history.len(),
                    });
                }
                self.history.extend(
                    prefix
                        .into_iter()
                        .map(|action| Event::Action { seat, action }),
                );
                self.game = next;
                self.history.push(Event::Action { seat, action });
                if matches!(
                    action,
                    Action::Reward(RewardAction::Leech(Response::AcceptMaximum))
                ) {
                    if let Some(p) = &mut self.pending {
                        p.state = self.game.clone();
                        p.index = self.history.len();
                    }
                }
            }
            Command::Undo | Command::Confirm => {
                let p = self.pending.as_ref().ok_or(Error::NoConfirmation)?;
                if p.owner != seat {
                    return Err(Error::WrongSeat);
                }
                if p.kind == Confirmation::Passed
                    && command == Command::Confirm
                    && self.resolving_pass_rewards()
                {
                    return Err(Error::Invalid("resolve pass rewards first"));
                }
                if command == Command::Undo {
                    self.game = p.state.clone();
                    self.history.truncate(p.index);
                } else if p.kind == Confirmation::Main {
                    let action = Action::Economic(EconomicAction::FinishTurn);
                    self.game.apply(seat, action).map_err(Error::Invalid)?;
                    self.history.push(Event::Action { seat, action });
                }
                self.pending = None;
            }
        }
        self.revision += 1;
        if !id.is_empty() {
            self.applied.insert(id.to_owned());
        }
        debug_assert!((committed..=self.history.len()).contains(&self.committed_len()));
        self.sync(now);
        Ok(Receipt {
            revision: self.revision,
            duplicate: false,
        })
    }

    // Only the suffix beyond this boundary may be undone. An accepted
    // leech advances the boundary even while a confirmation remains open.
    fn committed_len(&self) -> usize {
        self.pending
            .as_ref()
            .map_or(self.history.len(), |p| p.index)
    }

    pub fn replay(&self) -> Replay<N> {
        let end = self.committed_len();
        Replay::new(self.initial.clone(), self.history[..end].to_vec())
    }
}

pub struct Replay<const N: usize> {
    initial: Game<usize, N>,
    current: Game<usize, N>,
    events: Vec<Event>,
    index: usize,
}

impl<const N: usize> Replay<N> {
    pub fn new(initial: Game<usize, N>, events: Vec<Event>) -> Self {
        Self {
            current: initial.clone(),
            initial,
            events,
            index: 0,
        }
    }
    pub fn index(&self) -> usize {
        self.index
    }
    pub fn events(&self) -> &[Event] {
        &self.events
    }
    pub fn state(&self) -> &Game<usize, N> {
        &self.current
    }
    pub fn step(&mut self) -> Result<(), &'static str> {
        self.jump(self.index + 1)
    }
    pub fn jump(&mut self, target: usize) -> Result<(), &'static str> {
        if target > self.events.len() {
            return Err("action index out of range");
        }
        let (mut state, start) = if target < self.index {
            (self.initial.clone(), 0)
        } else {
            (self.current.clone(), self.index)
        };
        for event in &self.events[start..target] {
            match *event {
                Event::Action { seat, action } => state.apply(seat, action)?,
                Event::Conversion { seat, kind, amount } => {
                    state.apply_replay_conversion(seat, kind, amount)?
                }
            }
        }
        self.current = state;
        self.index = target;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tm_core::{
        rounds::SetupDraw,
        setup::{Faction::*, Setup},
    };
    fn game() -> Game<usize, 3> {
        let mut setup =
            Setup::multiplayer([Mermaids, Giants, Halflings], [20; 3], &[0, 1, 2, 3, 4, 5])
                .unwrap();
        while let Some(p) = setup.owner() {
            setup.apply(p, setup.legal_actions()[0]).unwrap();
        }
        Game::from_setup(&setup, SetupDraw::sample(14).scoring).unwrap()
    }
    #[test]
    fn income_decision_precedes_last_pass_confirmation() {
        let mut setup =
            Setup::multiplayer([Treasurers, Witches], [20; 2], &[0, 1, 2, 3, 4]).unwrap();
        while let Some(p) = setup.owner() {
            setup.apply(p, setup.legal_actions()[0]).unwrap();
        }
        let game = Game::<usize, 2>::from_setup(&setup, SetupDraw::sample(14).scoring).unwrap();
        let mut s = Session::new(game, [true; 2], None, 1);
        let deposit = |s: &mut Session<2>| {
            let choice = s
                .state()
                .variant_choices()
                .into_iter()
                .find(|a| a.kind == "depositTreasury")
                .unwrap();
            s.execute(0, Command::Play(Action::Variant(choice)), "", None, 2)
                .unwrap();
        };
        deposit(&mut s);
        for seat in 0..2 {
            let pass = s
                .state()
                .choices()
                .into_iter()
                .find(|a| matches!(a, Action::Economic(EconomicAction::Pass(_))))
                .unwrap();
            s.execute(seat, Command::Play(pass), "", None, 3).unwrap();
            if seat == 0 {
                s.execute(seat, Command::Confirm, "", None, 4).unwrap();
            }
        }
        assert_eq!(s.decision(), Some(0));
        deposit(&mut s);
        assert_eq!(s.decision(), Some(1));
        s.execute(1, Command::Confirm, "", None, 5).unwrap();
        assert_eq!(s.decision(), Some(0));
    }

    #[test]
    fn retry_undo_confirm_and_seek() {
        let g = game();
        let mut s = Session::new(g.clone(), [true; 3], Timers::new(1000, 100), 100);
        let pass = Command::Play(Action::Economic(EconomicAction::Pass(Some(5))));
        s.execute(0, pass, "a", Some(0), 110).unwrap();
        assert_eq!(s.decision(), Some(0));
        assert_eq!(s.replay().events().len(), 0);
        assert!(s.execute(0, pass, "a", Some(0), 120).unwrap().duplicate);
        assert_eq!(
            s.execute(1, Command::Confirm, "b", Some(1), 130),
            Err(Error::WrongSeat)
        );
        assert_eq!(
            s.execute(0, Command::Undo, "b", Some(0), 140),
            Err(Error::Stale(1))
        );
        s.execute(0, Command::Undo, "b", Some(1), 150).unwrap();
        assert_eq!(s.state(), &g);
        s.execute(0, pass, "c", Some(2), 160).unwrap();
        s.execute(0, Command::Confirm, "d", Some(3), 170).unwrap();
        assert_eq!(
            s.timers().unwrap().snapshot(190),
            [(1030, false), (980, true), (1000, false)]
        );
        let mut replay = s.replay();
        replay.step().unwrap();
        assert_eq!(replay.state(), s.state());
        assert!(replay.jump(2).is_err());
        assert_eq!(replay.index(), 1);
        replay.jump(0).unwrap();
        assert_eq!(replay.state(), &g);
    }
    #[test]
    fn replay_rebuilds_every_committed_decision() {
        let mut s = Session::new(game(), [true; 3], None, 1);
        let mut rng = tm_core::random::Random(143);
        for _ in 0..1024 {
            let Some(owner) = s.decision() else { break };
            let cmd = if s.pending.as_ref().is_some_and(|p| match p.kind {
                Confirmation::Passed => !s.resolving_pass_rewards(),
                Confirmation::Main => s.game.after_main_action(),
            }) {
                Command::Confirm
            } else {
                let actions = s.state().choices();
                Command::Play(actions[rng.index(actions.len())])
            };
            s.execute(owner, cmd, "", None, 2).unwrap();
        }
        assert!(s.state().scores().is_some());
        let mut replay = s.replay();
        let n = replay.events().len();
        replay.jump(n).unwrap();
        assert_eq!(replay.state(), s.state());
        replay.jump(n / 2).unwrap();
        while replay.index() < n {
            replay.step().unwrap();
        }
        assert_eq!(replay.state(), s.state());
    }
}
