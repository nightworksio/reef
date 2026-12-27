//! What was replaced, put back, and what was put back, replaced again.
//!
//! Nothing is ever dropped: what was typed after a step back is a step of its
//! own, and so is what was ahead when another step was taken.

/// What there was before each step, and what there is after those taken
/// back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Steps<T> {
    before: Vec<T>,
    after: Vec<T>,
}

impl<T> Default for Steps<T> {
    fn default() -> Self {
        Self {
            before: Vec::new(),
            after: Vec::new(),
        }
    }
}

impl<T: PartialEq> Steps<T> {
    /// `now` is about to be replaced.
    pub fn step(&mut self, now: T) {
        self.before.extend(self.after.drain(..).rev());
        if self.before.last() != Some(&now) {
            self.before.push(now);
        }
    }

    /// What there was before the last step, in the place of `now`.
    pub fn back(&mut self, now: T) -> Option<T> {
        let before = self.before.pop()?;
        self.after.push(now);
        Some(before)
    }

    /// What the last step back took away, in the place of `now`.
    pub fn forth(&mut self, now: T) -> Option<T> {
        let after = self.after.pop()?;
        self.before.push(now);
        Some(after)
    }

    /// Whether there is anything to put back.
    #[must_use]
    pub const fn has_back(&self) -> bool {
        !self.before.is_empty()
    }

    /// Whether there is anything to replace again.
    #[must_use]
    pub const fn has_forth(&self) -> bool {
        !self.after.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_replaced_is_put_back_and_replaced_again() {
        let mut steps = Steps::default();
        assert!(!steps.has_back() && !steps.has_forth());
        assert_eq!(steps.back("typed"), None);
        assert_eq!(steps.forth("typed"), None);
        assert_eq!(steps, Steps::default());
        steps.step("typed");
        steps.step("first");
        assert!(steps.has_back() && !steps.has_forth());
        assert_eq!(steps.back("second"), Some("first"));
        assert!(steps.has_back() && steps.has_forth());
        assert_eq!(steps.back("first"), Some("typed"));
        assert!(!steps.has_back());
        assert_eq!(steps.forth("typed"), Some("first"));
        assert_eq!(steps.forth("first"), Some("second"));
        assert!(!steps.has_forth());
    }

    #[test]
    fn nothing_typed_between_two_steps_is_lost() {
        let mut steps = Steps::default();
        steps.step("typed");
        assert_eq!(steps.back("first"), Some("typed"));
        // Another step from there: the first is still to be found.
        steps.step("typed again");
        assert_eq!(steps.back("second"), Some("typed again"));
        assert_eq!(steps.back("typed again"), Some("first"));
        assert_eq!(steps.back("first"), None);
    }

    #[test]
    fn a_step_that_changes_nothing_is_none() {
        let mut steps = Steps::default();
        steps.step("typed");
        steps.step("typed");
        assert_eq!(steps.back("first"), Some("typed"));
        assert!(!steps.has_back());
    }
}
