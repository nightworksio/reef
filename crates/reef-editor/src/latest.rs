//! Which of several that were started is the last: what a wait for a pause
//! and a request under way are both held to, so that an answer that comes
//! late is not shown over one that was asked for after it.

/// The count of what was started.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Latest(u64);

/// One that was started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Started(u64);

impl Latest {
    /// Another started, which makes every one before it not the last.
    pub const fn start(&mut self) -> Started {
        self.0 = self.0.wrapping_add(1);
        Started(self.0)
    }

    /// Whether nothing was started since `started`.
    #[must_use]
    pub const fn is(self, started: Started) -> bool {
        self.0 == started.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_started_is_the_latest() {
        let mut latest = Latest::default();
        let first = latest.start();
        assert!(latest.is(first));
        let second = latest.start();
        assert!(!latest.is(first));
        assert!(latest.is(second));
    }
}
