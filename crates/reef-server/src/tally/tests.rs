use std::time::Duration;

use lunarlight_store::StoreError;
use lunarlight_testkit::{FakeClock, FakeKv, answered};
use reef_engines::DynTally;

use super::*;

const LATE: &str = "2027-01-31T23:00:00Z";

/// A store, and what the time is.
struct Ground {
    kv: Arc<FakeKv>,
    clock: FakeClock,
}

impl Ground {
    fn new() -> Self {
        Self {
            kv: Arc::default(),
            clock: FakeClock::at(LATE.parse().unwrap()),
        }
    }

    fn at(&self) -> (Store, Space) {
        (Arc::clone(&self.kv) as Store, Space::new("app"))
    }

    /// The count of one process, over `per`.
    fn counting(&self, per: Per) -> Stored {
        let (store, space) = self.at();
        Stored {
            records: Records::new(store),
            at: space.all(Kind::Spent),
            clock: Arc::new(self.clock.clone()),
            dated: dated(per).unwrap(),
        }
    }

    fn kept(&self) -> Vec<String> {
        let all: lunarlight_store::Listed<Counted> =
            now(Records::new(self.at().0).all(&self.at().1.all(Kind::Spent))).unwrap();
        let mut kept: Vec<String> = all
            .records
            .into_iter()
            .map(|(key, counted)| format!("{} {}", key.last().unwrap(), counted.tokens))
            .collect();
        kept.sort();
        kept
    }
}

fn now<F: Future>(future: F) -> F::Output {
    answered(future).unwrap()
}

#[test]
fn what_several_processes_spend_in_a_month_is_one_count() {
    let ground = Ground::new();
    let (one, other) = (ground.counting(Per::Month), ground.counting(Per::Month));
    assert_eq!(now(one.total()), Ok(0));
    assert_eq!(
        now(one.reserve(&[60, 50, 40], 100)).unwrap().may,
        [true, false, true]
    );
    assert_eq!(now(other.total()), Ok(100));
    assert_eq!(now(other.reserve(&[1], 100)).unwrap().may, [false]);
    // It came to less than it was estimated at, which leaves some again.
    assert_eq!(now(one.settle("2027-01", 100, 30)), Ok(()));
    assert_eq!(now(other.reserve(&[70], 100)).unwrap().may, [true]);
    assert_eq!(now(other.settle("2027-01", 70, 90)), Ok(()));
    assert_eq!(now(one.total()), Ok(120));
    assert_eq!(ground.kept(), ["2027-01 120"]);
    // The next month begins with nothing spent.
    ground.clock.advance(Duration::from_hours(1));
    assert_eq!(now(one.total()), Ok(0));
    assert_eq!(now(one.reserve(&[5], 100)).unwrap().may, [true]);
    assert_eq!(ground.kept(), ["2027-01 120", "2027-02 5"]);
}

#[test]
fn what_was_reserved_is_settled_in_the_month_it_was_reserved_in() {
    let ground = Ground::new();
    let (one, other) = (ground.counting(Per::Month), ground.counting(Per::Month));
    let reserved = now(one.reserve(&[60], 100)).unwrap();
    assert_eq!(reserved.over, "2027-01");
    // The month is over as the engine answers, and another has begun the next.
    ground.clock.advance(Duration::from_hours(1));
    assert_eq!(now(other.reserve(&[90], 100)).unwrap().may, [true]);
    assert_eq!(now(one.settle(&reserved.over, 60, 10)), Ok(()));
    assert_eq!(ground.kept(), ["2027-01 10", "2027-02 90"]);
    assert_eq!(now(one.reserve(&[20], 100)).unwrap().may, [false]);
}

#[test]
fn a_day_is_counted_by_itself() {
    let ground = Ground::new();
    let day = ground.counting(Per::Day);
    assert_eq!(now(day.reserve(&[5], 10)).unwrap().may, [true]);
    ground.clock.advance(Duration::from_hours(1));
    assert_eq!(now(day.reserve(&[6], 10)).unwrap().may, [true]);
    assert_eq!(ground.kept(), ["2027-01-31 5", "2027-02-01 6"]);
}

#[test]
fn nothing_is_written_where_nothing_changes() {
    let ground = Ground::new();
    let month = ground.counting(Per::Month);
    assert_eq!(now(month.reserve(&[11], 10)).unwrap().may, [false]);
    assert_eq!(now(month.settle("2027-01", 7, 7)), Ok(()));
    assert_eq!(ground.kept(), [""; 0]);
}

#[test]
fn a_count_that_is_not_known_lets_nothing_through() {
    let ground = Ground::new();
    let month = ground.counting(Per::Month);
    let fail = || ground.kv.fail_next(StoreError::unavailable("no answer"));
    fail();
    assert_eq!(now(month.total()), Err(Uncounted));
    fail();
    assert_eq!(now(month.reserve(&[1], 10)), Err(Uncounted));
    fail();
    assert_eq!(now(month.settle("2027-01", 1, 2)), Err(Uncounted));
    assert!(Counted::from_bytes(b"{").is_err());
}

#[test]
fn a_budget_is_counted_in_the_store_where_it_outlives_a_run_and_there_is_one() {
    let ground = Ground::new();
    let config = |budget: &str| {
        let text = format!("[project]\nsource = \"en\"\n{budget}");
        reef_config::read("reef.toml", &text).unwrap()
    };
    now(ground.counting(Per::Month).reserve_boxed(&[10], 10)).unwrap();
    now(ground.counting(Per::Day).reserve_boxed(&[10], 10)).unwrap();
    let clock: Arc<dyn Clock + Send> = Arc::new(ground.clock.clone());
    let at = ground.at();
    let reached = |budget: &str, store| now(spent(&config(budget), store, &clock).reached(10));
    let per = |per: &str| format!("[context.budget]\ntokens = 10\nper = \"{per}\"\n");
    assert_eq!(reached(&per("month"), Some(&at)), Ok(true));
    assert_eq!(reached(&per("day"), Some(&at)), Ok(true));
    assert_eq!(reached(&per("run"), Some(&at)), Ok(false));
    assert_eq!(reached("", Some(&at)), Ok(false));
    assert_eq!(reached(&per("month"), None), Ok(false));
}
