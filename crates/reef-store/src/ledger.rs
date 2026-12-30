//! The ledger of `store` truth: where each translation stands, in the store.

use lunarlight_store::{Change as Made, Kv, RecordError, Records};
use reef_workflow::{Change, Kept, Ledger, LedgerError, Sheet, Sidecar, SidecarError};

use crate::space::{Kind, Space};

/// Where each translation stands, kept in a store: a record for each sheet.
///
/// A sheet's record is its sidecar's text, as `files` truth writes it to
/// `.reef/state/`, so moving from one truth to the other copies the bytes,
/// and a record is read, held to what each change saw and written by the
/// same code as a sidecar. One record for each sheet makes a write one
/// conditional write of the store's: it is made whole, or refused whole
/// where someone moved a key the changes did not see, and tried again where
/// someone wrote another key of the sheet in between.
///
/// A store that keeps only small values, as a Durable Object does, is
/// wrapped in `lunarlight_store::Pieced`, so a sheet of many keys is kept in
/// pieces and still written with one condition.
#[derive(Debug, Clone)]
pub struct StoreLedger<K> {
    records: Records<K>,
    space: Space,
}

impl<K: Kv> StoreLedger<K> {
    /// The ledger of the project `space`, in `kv`.
    pub const fn new(kv: K, space: Space) -> Self {
        Self {
            records: Records::new(kv),
            space,
        }
    }

    /// The store it is kept in.
    pub const fn kv(&self) -> &K {
        self.records.kv()
    }

    /// The record of `sheet` as its text: empty where there is none.
    pub(crate) async fn text(&self, sheet: &Sheet) -> Result<String, LedgerError<RecordError>> {
        let key = self.space.sheet(Kind::Ledger, sheet);
        let text = self.records.get::<String>(&key).await;
        Ok(text.map_err(LedgerError::Port)?.unwrap_or_default())
    }
}

/// What a sheet's record is called where it cannot be read.
fn named(sheet: &Sheet) -> String {
    format!("the store's record of {}, in {}", sheet.path, sheet.locale)
}

fn unreadable(sheet: &Sheet, error: SidecarError) -> LedgerError<RecordError> {
    LedgerError::Unreadable {
        path: named(sheet),
        error,
    }
}

/// What a write found, where it wrote nothing.
enum Refused {
    Stale(Vec<reef_model::Key>),
    Unreadable(SidecarError),
}

impl<K: Kv> Ledger for StoreLedger<K> {
    type Error = RecordError;

    async fn read(&self, sheet: &Sheet) -> Result<Kept, LedgerError<RecordError>> {
        let text = self.text(sheet).await?;
        let sidecar = Sidecar::parse(&text).map_err(|error| unreadable(sheet, error))?;
        Ok(sidecar.kept())
    }

    async fn write(
        &self,
        sheet: &Sheet,
        changes: &[Change],
    ) -> Result<(), LedgerError<RecordError>> {
        let key = self.space.sheet(Kind::Ledger, sheet);
        let mut refused = None;
        // Asked again with what is there now where another writer came
        // first, so what it refuses is said of the record it was last handed.
        let step = |held: Option<String>| {
            let text = held.unwrap_or_default();
            let sidecar = match Sidecar::parse(&text) {
                Ok(sidecar) => sidecar,
                Err(error) => {
                    refused = Some(Refused::Unreadable(error));
                    return Made::Leave;
                }
            };
            let stale = sidecar.kept().stale(changes);
            if !stale.is_empty() {
                refused = Some(Refused::Stale(stale));
                return Made::Leave;
            }
            refused = None;
            let written = sidecar.write(changes);
            if written == text {
                Made::Leave
            } else if written.is_empty() {
                Made::Remove
            } else {
                Made::Keep(written)
            }
        };
        self.records
            .update(&key, step)
            .await
            .map_err(LedgerError::Port)?;
        match refused {
            None => Ok(()),
            Some(Refused::Stale(stale)) => Err(LedgerError::Stale(stale)),
            Some(Refused::Unreadable(error)) => Err(unreadable(sheet, error)),
        }
    }
}
