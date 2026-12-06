//! Ports for a test: files in memory, and a future run to its end.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::pin;
use std::sync::Mutex;
use std::task::{Context, Poll, Waker};

use reef_workflow::Texts;

/// What `future` comes to. Nothing here waits, so it is ready when polled.
pub(crate) fn ready<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
    }
}

/// Text files in memory, which count their writes, and fail where told to.
#[derive(Debug, Default)]
pub(crate) struct Files {
    pub(crate) texts: Mutex<BTreeMap<String, String>>,
    pub(crate) writes: Mutex<usize>,
    /// Reading fails.
    pub(crate) broken: bool,
    /// Writing fails.
    pub(crate) read_only: bool,
}

impl Files {
    pub(crate) fn with(path: &str, text: &str) -> Self {
        let files = Self::default();
        files
            .texts
            .lock()
            .unwrap()
            .insert(path.to_owned(), text.to_owned());
        files
    }

    pub(crate) fn text(&self, path: &str) -> Option<String> {
        self.texts.lock().unwrap().get(path).cloned()
    }

    pub(crate) fn writes(&self) -> usize {
        *self.writes.lock().unwrap()
    }
}

impl Texts for Files {
    type Error = String;

    fn read(&self, path: &str) -> impl Future<Output = Result<Option<String>, String>> + Send {
        std::future::ready(if self.broken {
            Err(format!("{path} is out of reach"))
        } else {
            Ok(self.text(path))
        })
    }

    fn write(
        &self,
        path: &str,
        text: Option<&str>,
    ) -> impl Future<Output = Result<(), String>> + Send {
        if self.read_only {
            return std::future::ready(Err(format!("{path} is read-only")));
        }
        *self.writes.lock().unwrap() += 1;
        let mut texts = self.texts.lock().unwrap();
        match text {
            Some(text) => texts.insert(path.to_owned(), text.to_owned()),
            None => texts.remove(path),
        };
        std::future::ready(Ok(()))
    }
}
