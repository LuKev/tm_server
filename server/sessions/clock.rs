//! Signed milliseconds preserve overtime. Read-only snapshots never apply increments.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Clock {
    remaining: i64,
    since: Option<i64>,
}

impl Clock {
    fn at(self, now: i64) -> i64 {
        self.remaining.saturating_sub(
            self.since
                .map_or(0, |start| now.saturating_sub(start).max(0)),
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Timers<const N: usize> {
    clocks: [Clock; N],
    increment: i64,
}

impl<const N: usize> Timers<N> {
    pub fn new(initial: i64, increment: i64) -> Option<Self> {
        (initial > 0).then_some(Self {
            clocks: [Clock {
                remaining: initial,
                since: None,
            }; N],
            increment: increment.max(0),
        })
    }
    pub fn sync(&mut self, active: &[usize], now: i64) {
        for (seat, c) in self.clocks.iter_mut().enumerate() {
            let next = active.contains(&seat);
            // A backwards wall-clock correction must not charge an interval twice.
            let now = c.since.map_or(now, |start| start.max(now));
            c.remaining = c.at(now);
            if c.since.is_some() && !next {
                c.remaining = c.remaining.saturating_add(self.increment)
            }
            c.since = next.then_some(now);
        }
    }
    pub fn snapshot(&self, now: i64) -> [(i64, bool); N] {
        self.clocks.map(|c| (c.at(now), c.since.is_some()))
    }
}

#[test]
fn simultaneous_sealed_bids_stop_independently() {
    use tm_core::{
        auction::{Auction, Mode},
        setup::Faction::*,
    };
    let mut auction = Auction::<3>::new(Mode::Fast).unwrap();
    let mut timers = Timers::new(1000, 50).unwrap();
    for (i, f) in [Witches, Dwarves, Nomads].into_iter().enumerate() {
        auction.nominate(i, f).unwrap();
    }
    timers.sync(&auction.pending(), 100);
    auction.submit(1, [1, 2, 3]).unwrap();
    timers.sync(&auction.pending(), 500);
    timers.sync(&auction.pending(), 600);
    assert_eq!(
        timers.snapshot(1200),
        [(-100, true), (650, false), (-100, true)]
    );
    timers.sync(&[], 1200);
    assert_eq!(
        timers.snapshot(1500),
        [(-50, false), (650, false), (-50, false)]
    );
    assert!(Timers::<2>::new(0, 0).is_none());
}

#[test]
fn backward_sample_does_not_reopen_a_billed_interval() {
    let mut clocks = Timers::<1>::new(100, 10).unwrap();
    for time in [10, 50, 30] {
        clocks.sync(&[0], time);
    }
    assert_eq!(clocks.snapshot(60), [(50, true)]);
    clocks.sync(&[], 60);
    clocks.sync(&[], 70);
    assert_eq!(clocks.snapshot(90), [(60, false)]);
}
