//! What every ledger does, run on the sidecars and on the store over each
//! backend: the store keeps what the sidecars keep.

use std::fmt::Debug;

use lunarlight_store::{Pieced, SqlKv};
use lunarlight_store_sqlite::Sqlite;
use lunarlight_testkit::{FakeFiles, FakeKv, FakeRandom};
use reef_model::Key;
use reef_store::{Space, StoreLedger, Truthful};
use reef_workflow::{Kept, Ledger, LedgerError, Sheet, Sidecars};

use crate::{change, locale, sheet, standing};

/// Holds `ledger` to what every ledger does. Each case writes sheets of its
/// own, so one ledger takes them all.
pub(crate) async fn suite<L>(ledger: &L)
where
    L: Ledger,
    L::Error: Debug + PartialEq,
{
    a_sheet_never_written_keeps_nothing(ledger).await;
    what_is_written_is_read_back_and_the_last_record_takes_the_sheet(ledger).await;
    a_change_that_did_not_see_the_latest_move_is_refused_whole(ledger).await;
    a_change_knows_what_the_one_before_it_made(ledger).await;
    sheets_are_kept_apart(ledger).await;
}

async fn read<L: Ledger>(ledger: &L, sheet: &Sheet) -> Kept
where
    L::Error: Debug,
{
    ledger.read(sheet).await.expect("the sheet is read")
}

async fn a_sheet_never_written_keeps_nothing<L>(ledger: &L)
where
    L: Ledger,
    L::Error: Debug,
{
    assert_eq!(read(ledger, &sheet("never.json")).await, Kept::default());
}

async fn what_is_written_is_read_back_and_the_last_record_takes_the_sheet<L>(ledger: &L)
where
    L: Ledger,
    L::Error: Debug + PartialEq,
{
    let at = sheet("written.json");
    let (a, b) = (standing("machine", 1), standing("reviewed", 2));
    let made = [change("b", &[], Some(&b)), change("a", &[], Some(&a))];
    assert_eq!(ledger.write(&at, &made).await, Ok(()));
    let kept = read(ledger, &at).await;
    assert_eq!(kept.standings.len(), 2);
    assert_eq!(kept.of(&Key::new("a")), std::slice::from_ref(&a));
    assert_eq!(kept.of(&Key::new("b")), std::slice::from_ref(&b));

    // Unchanged, and nothing moves.
    assert_eq!(
        ledger.write(&at, &[change("a", &[&a], Some(&a))]).await,
        Ok(())
    );
    assert_eq!(ledger.write(&at, &[]).await, Ok(()));
    assert_eq!(read(ledger, &at).await, kept);

    let gone = [change("a", &[&a], None), change("b", &[&b], None)];
    assert_eq!(ledger.write(&at, &gone).await, Ok(()));
    assert_eq!(read(ledger, &at).await, Kept::default());
}

async fn a_change_that_did_not_see_the_latest_move_is_refused_whole<L>(ledger: &L)
where
    L: Ledger,
    L::Error: Debug + PartialEq,
{
    let at = sheet("stale.json");
    let (a, b) = (standing("machine", 1), standing("reviewed", 2));
    let made = [change("a", &[], Some(&a)), change("b", &[], Some(&b))];
    assert_eq!(ledger.write(&at, &made).await, Ok(()));
    let before = read(ledger, &at).await;
    let approved = standing("approved", 3);
    let changes = [
        change("a", &[&a], Some(&approved)),
        change("b", &[&a], Some(&approved)),
        change("c", &[&a], None),
    ];
    assert_eq!(
        ledger.write(&at, &changes).await,
        Err(LedgerError::Stale(vec![Key::new("b"), Key::new("c")]))
    );
    assert_eq!(read(ledger, &at).await, before);
}

async fn a_change_knows_what_the_one_before_it_made<L>(ledger: &L)
where
    L: Ledger,
    L::Error: Debug + PartialEq,
{
    let at = sheet("turns.json");
    let (a, b) = (standing("machine", 1), standing("reviewed", 2));
    let turns = [change("a", &[], Some(&a)), change("a", &[&a], Some(&b))];
    assert_eq!(ledger.write(&at, &turns).await, Ok(()));
    assert_eq!(read(ledger, &at).await.of(&Key::new("a")), [b]);
}

async fn sheets_are_kept_apart<L>(ledger: &L)
where
    L: Ledger,
    L::Error: Debug + PartialEq,
{
    let dutch = sheet("apart.json");
    let german = Sheet {
        locale: locale("de"),
        ..dutch.clone()
    };
    let a = standing("machine", 1);
    assert_eq!(
        ledger.write(&dutch, &[change("a", &[], Some(&a))]).await,
        Ok(())
    );
    assert_eq!(read(ledger, &german).await, Kept::default());
    assert_eq!(read(ledger, &sheet("apart.php")).await, Kept::default());
    assert_eq!(read(ledger, &dutch).await.standings.len(), 1);
}

fn space() -> Space {
    Space::new("app")
}

#[tokio::test]
async fn the_sidecars_pass_it() {
    suite(&Sidecars::new(".reef/state", FakeFiles::new())).await;
}

#[tokio::test]
async fn the_store_passes_it_in_memory() {
    suite(&StoreLedger::new(FakeKv::default(), space())).await;
}

#[tokio::test]
async fn the_store_passes_it_in_pieces() {
    // Small pieces, so that a sheet of two keys is kept in several.
    let pieced = Pieced::new(FakeKv::default(), FakeRandom::seeded(7), 64, 64);
    let pieced = pieced.expect("room for a head");
    suite(&StoreLedger::new(pieced, space())).await;
}

#[tokio::test]
async fn the_store_passes_it_over_sqlite() {
    let kv = SqlKv::new(Sqlite::in_memory().expect("a database"), "reef");
    kv.lay_out().await.expect("its table");
    suite(&StoreLedger::new(kv, space())).await;
}

#[tokio::test]
async fn either_truth_passes_it() {
    let files: Truthful<FakeFiles, FakeKv> =
        Truthful::Files(Sidecars::new(".reef/state", FakeFiles::new()));
    suite(&files).await;
    let store: Truthful<FakeFiles, FakeKv> =
        Truthful::Store(StoreLedger::new(FakeKv::default(), space()));
    suite(&store).await;
}
