//! Where a sheet lands once it is planned: nowhere, in the files as it comes, or
//! with every other, for a caller that writes the files as one.

use std::future::Future;

use lunarlight_files::{Below, Files};
use lunarlight_store::Kv;
use reef_workflow::{Reads, Rewritten, Sheet, rerecorded};

use super::{Hybrid, Planned, Settling};
use crate::Synced;
use crate::synced::Failure;

/// What is done with each sheet, in the order they are taken.
pub(super) trait Landing<F, K>: Send + Sync {
    /// What a sheet before this one is to leave in the file at `path`, where
    /// that is not written yet.
    fn pending(&self, _path: &str) -> Option<&str> {
        None
    }

    /// Puts what is `planned` of `sheet` where it goes.
    fn land(
        &mut self,
        hybrid: &Hybrid<'_, F, K>,
        sheet: &Sheet,
        planned: &Planned,
    ) -> impl Future<Output = Result<(), Failure>> + Send;
}

/// Nothing is written.
pub(super) struct Dry;

impl<F: Sync, K: Sync> Landing<F, K> for Dry {
    fn land(
        &mut self,
        _: &Hybrid<'_, F, K>,
        _: &Sheet,
        _: &Planned,
    ) -> impl Future<Output = Result<(), Failure>> + Send {
        std::future::ready(Ok(()))
    }
}

/// Each is written as it comes.
pub(super) struct Each;

impl<F: Files, K: Kv> Landing<F, K> for Each {
    async fn land(
        &mut self,
        hybrid: &Hybrid<'_, F, K>,
        sheet: &Sheet,
        planned: &Planned,
    ) -> Result<(), Failure> {
        hybrid.write(sheet, planned).await
    }
}

/// A sync whose files are still to be written: what each of them is to hold.
///
/// The store has what the files brought already. Nothing is taken for agreed
/// until [`Hybrid::agree`] is told that the files are written.
#[derive(Debug, Default)]
#[must_use]
pub struct Gathered {
    files: Vec<Rewritten>,
    pub(super) settling: Vec<Settling>,
    pub(super) synced: Synced,
}

impl Gathered {
    /// Each file that changes, in the order they are to be written in where not
    /// all go at once: as it was read, and as it is to be.
    #[must_use]
    pub fn files(&self) -> &[Rewritten] {
        &self.files
    }
}

impl<F: Reads, K: Kv> Landing<F, K> for Gathered {
    fn pending(&self, path: &str) -> Option<&str> {
        let file = self.files.iter().find(|file| file.path.as_str() == path);
        file.map(|file| file.after.as_str())
    }

    async fn land(
        &mut self,
        hybrid: &Hybrid<'_, F, K>,
        sheet: &Sheet,
        planned: &Planned,
    ) -> Result<(), Failure> {
        let (path, dir) = (Below::new(&sheet.path)?, &hybrid.config.states.dir);
        // One that does not change is not read again, which may be far away.
        let sidecar = if planned.sidecar.is_empty() {
            None
        } else {
            rerecorded(dir, hybrid.files, sheet, &planned.sidecar).await?
        };
        hybrid.store(sheet, planned).await?;
        let new = planned.read.text.is_none();
        let (first, last) = if new {
            (sidecar, None)
        } else {
            (None, sidecar)
        };
        self.files.extend(first);
        if let Some(after) = planned.text.clone() {
            let there = self.files.iter_mut().find(|file| file.path == path);
            if let Some(there) = there {
                there.after = after;
            } else {
                self.files.push(Rewritten {
                    path,
                    before: planned.read.text.clone(),
                    after,
                });
            }
        }
        self.files.extend(last);
        self.settling.push(Settling::of(sheet, planned));
        Ok(())
    }
}
