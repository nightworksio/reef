//! The ledger in a store: a sheet's record is its sidecar's text.

use std::sync::Mutex;

use lunarlight_store::{Kv, Pair, RecordError, Stamped, StoreError, Versionstamp};
use lunarlight_testkit::{FakeKv, answered};
use reef_model::Key;
use reef_store::{Kind, Space, StoreLedger};
use reef_workflow::sidecar::encode;
use reef_workflow::{Change, Kept, Ledger, LedgerError, Sheet, Sidecar, SidecarError};

use crate::{change, sheet, standing};

fn at() -> Sheet {
    sheet("lang/nl/auth.php")
}

fn key() -> Vec<String> {
    Space::new("app").sheet(Kind::Ledger, &at())
}

fn ledger(kv: &FakeKv) -> StoreLedger<&FakeKv> {
    StoreLedger::new(kv, Space::new("app"))
}

/// What the store holds for the sheet.
fn held(kv: &FakeKv) -> Option<Vec<u8>> {
    let held = answered(kv.get(&key())).unwrap().unwrap();
    held.map(|held| held.value)
}

/// A store that holds `bytes` as the sheet's record.
fn holding(bytes: &[u8]) -> FakeKv {
    let kv = FakeKv::default();
    answered(kv.set_if(&key(), bytes.to_vec(), None))
        .unwrap()
        .unwrap();
    kv
}

fn read(kv: &FakeKv) -> Result<Kept, LedgerError<RecordError>> {
    answered(ledger(kv).read(&at())).unwrap()
}

fn write(kv: &FakeKv, changes: &[Change]) -> Result<(), LedgerError<RecordError>> {
    answered(ledger(kv).write(&at(), changes)).unwrap()
}

#[test]
fn a_sheets_record_is_its_sidecars_text() {
    let kv = FakeKv::default();
    let (a, b) = (standing("machine", 1), standing("reviewed", 2));
    let made = [change("b", &[], Some(&b)), change("a", &[], Some(&a))];
    assert_eq!(write(&kv, &made), Ok(()));
    let sidecar = Sidecar::parse("").unwrap().write(&made);
    assert_eq!(held(&kv), Some(sidecar.into_bytes()));
    // Nothing changes, and nothing is written.
    let stamp = |kv: &FakeKv| {
        answered(kv.get(&key()))
            .unwrap()
            .unwrap()
            .map(|held| held.versionstamp)
    };
    let before = stamp(ledger(&kv).kv());
    assert_eq!(write(&kv, &[change("a", &[&a], Some(&a))]), Ok(()));
    assert_eq!(stamp(&kv), before);
    // The last record goes, and the sheet's record with it.
    let gone = [change("a", &[&a], None), change("b", &[&b], None)];
    assert_eq!(write(&kv, &gone), Ok(()));
    assert_eq!(held(&kv), None);
}

#[test]
fn a_key_two_branches_moved_is_settled_by_whoever_saw_both() {
    let (a, b) = (standing("machine", 1), standing("reviewed", 2));
    let twice = format!(
        "{}\n\n{}\n",
        encode(&Key::new("t"), &a),
        encode(&Key::new("t"), &b)
    );
    let kv = holding(twice.as_bytes());
    assert_eq!(
        read(&kv).unwrap().of(&Key::new("t")),
        [a.clone(), b.clone()]
    );
    let approved = standing("approved", 3);
    assert_eq!(
        write(&kv, &[change("t", &[&a], Some(&approved))]),
        Err(LedgerError::Stale(vec![Key::new("t")]))
    );
    assert_eq!(
        write(&kv, &[change("t", &[&a, &b], Some(&approved))]),
        Ok(())
    );
    assert_eq!(read(&kv).unwrap().of(&Key::new("t")), [approved]);
}

#[test]
fn a_record_reef_cannot_read_is_named_and_left_as_it_is() {
    let kv = holding(b"{\n");
    let unreadable = LedgerError::Unreadable {
        path: "the store's record of lang/nl/auth.php, in nl".to_owned(),
        error: SidecarError {
            line: 1,
            what: "this is not a record: EOF while parsing an object".to_owned(),
            fix: "write the record as Reef does, or remove the line and run Reef again".to_owned(),
        },
    };
    assert_eq!(read(&kv), Err(unreadable.clone()));
    let a = standing("machine", 1);
    assert_eq!(write(&kv, &[change("a", &[], Some(&a))]), Err(unreadable));
    assert_eq!(held(&kv), Some(b"{\n".to_vec()));

    // Bytes that are no text are not a record of the store's.
    let kv = holding(&[0xff]);
    assert!(matches!(
        read(&kv),
        Err(LedgerError::Port(RecordError::Unreadable(_)))
    ));
    let failed = write(&kv, &[change("a", &[], Some(&a))]);
    assert!(matches!(
        failed,
        Err(LedgerError::Port(RecordError::Unreadable(_)))
    ));
}

#[test]
fn a_store_out_of_reach_is_said_so() {
    let away = StoreError::unavailable("no answer");
    let kv = FakeKv::default();
    kv.fail_next(away.clone());
    assert_eq!(
        read(&kv),
        Err(LedgerError::Port(RecordError::Store(away.clone())))
    );
    kv.fail_next(away.clone());
    let a = standing("machine", 1);
    assert_eq!(
        write(&kv, &[change("a", &[], Some(&a))]),
        Err(LedgerError::Port(RecordError::Store(away)))
    );
}

/// A store in which another writer makes `before` between a write's read
/// and its own write.
struct Racing<'k> {
    kv: &'k FakeKv,
    before: Mutex<Option<Vec<Change>>>,
}

impl Kv for Racing<'_> {
    async fn get(&self, key: &[String]) -> Result<Option<Stamped>, StoreError> {
        self.kv.get(key).await
    }

    async fn set_if(
        &self,
        key: &[String],
        value: Vec<u8>,
        expected: Option<Versionstamp>,
    ) -> Result<Option<Versionstamp>, StoreError> {
        let before = self.before.lock().unwrap().take();
        if let Some(before) = before {
            ledger(self.kv).write(&at(), &before).await.unwrap();
        }
        self.kv.set_if(key, value, expected).await
    }

    async fn delete_if(&self, key: &[String], expected: Versionstamp) -> Result<bool, StoreError> {
        self.kv.delete_if(key, expected).await
    }

    async fn list(&self, prefix: &[String]) -> Result<Vec<Pair>, StoreError> {
        self.kv.list(prefix).await
    }
}

fn racing<'k>(kv: &'k FakeKv, before: &[Change]) -> StoreLedger<Racing<'k>> {
    let racing = Racing {
        kv,
        before: Mutex::new(Some(before.to_vec())),
    };
    StoreLedger::new(racing, Space::new("app"))
}

#[test]
fn a_write_that_another_writer_came_before_is_made_again_on_what_it_wrote() {
    let kv = FakeKv::default();
    let (a, b) = (standing("machine", 1), standing("reviewed", 2));
    let ledger = racing(&kv, &[change("b", &[], Some(&b))]);
    let wrote = answered(ledger.write(&at(), &[change("a", &[], Some(&a))])).unwrap();
    assert_eq!(wrote, Ok(()));
    let kept = read(&kv).unwrap();
    assert_eq!(
        (kept.of(&Key::new("a")), kept.of(&Key::new("b"))),
        (&[a][..], &[b][..])
    );
}

#[test]
fn a_write_whose_key_another_writer_moved_in_between_is_refused() {
    let kv = FakeKv::default();
    let (a, b) = (standing("machine", 1), standing("reviewed", 2));
    let ledger = racing(&kv, &[change("a", &[], Some(&b))]);
    let wrote = answered(ledger.write(&at(), &[change("a", &[], Some(&a))])).unwrap();
    assert_eq!(wrote, Err(LedgerError::Stale(vec![Key::new("a")])));
    assert_eq!(read(&kv).unwrap().of(&Key::new("a")), [b]);
}
