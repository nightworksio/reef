//! A list walked with the keyboard, one step at a time.

/// Which way a step goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// To the one after.
    Next,
    /// To the one before.
    Previous,
}

/// The place in `items` of the nearest to `at` by `step` that `fits`, where
/// there is one. The one at `at` need not fit: a list narrowed to what is
/// missing is walked on from the one just translated.
pub fn nearest<T>(items: &[T], at: usize, step: Step, fits: impl Fn(&T) -> bool) -> Option<usize> {
    let mut places = items.iter().enumerate();
    match step {
        Step::Next => places.find(|(place, item)| *place > at && fits(item)),
        Step::Previous => places.rfind(|(place, item)| *place < at && fits(item)),
    }
    .map(|(place, _)| place)
}

/// The place a step from `at` leads to in a list of `count`, which ends at
/// its ends: from outside it, a step to the next leads to the first. None
/// where the step leads out of the list.
#[must_use]
pub fn stepped(count: usize, at: Option<usize>, step: Step) -> Option<usize> {
    let to = match (at, step) {
        (None, Step::Next) => 0,
        (None, Step::Previous) => return None,
        (Some(at), Step::Next) => at.checked_add(1)?,
        (Some(at), Step::Previous) => at.checked_sub(1)?,
    };
    (to < count).then_some(to)
}

/// How many of a list are drawn where it is drawn `each` at a time, so that
/// the one at `at` is among them.
#[must_use]
pub fn drawn(at: Option<usize>, each: usize) -> usize {
    let whole = at.and_then(|at| at.checked_div(each)).unwrap_or_default();
    whole.saturating_add(1).saturating_mul(each)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_that_fits_is_found_each_way() {
        let items = [1, 4, 5, 6, 9];
        let even = |item: &i32| item % 2 == 0;
        assert_eq!(nearest(&items, 0, Step::Next, even), Some(1));
        assert_eq!(nearest(&items, 1, Step::Next, even), Some(3));
        assert_eq!(nearest(&items, 3, Step::Next, even), None);
        assert_eq!(nearest(&items, 4, Step::Previous, even), Some(3));
        assert_eq!(nearest(&items, 3, Step::Previous, even), Some(1));
        assert_eq!(nearest(&items, 1, Step::Previous, even), None);
    }

    #[test]
    fn a_step_stays_in_the_list() {
        assert_eq!(stepped(2, None, Step::Next), Some(0));
        assert_eq!(stepped(0, None, Step::Next), None);
        assert_eq!(stepped(2, None, Step::Previous), None);
        assert_eq!(stepped(2, Some(0), Step::Next), Some(1));
        assert_eq!(stepped(2, Some(1), Step::Next), None);
        assert_eq!(stepped(2, Some(1), Step::Previous), Some(0));
        assert_eq!(stepped(2, Some(0), Step::Previous), None);
    }

    #[test]
    fn as_many_are_drawn_as_reach_the_one_looked_for() {
        for (at, count) in [
            (None, 200),
            (Some(0), 200),
            (Some(199), 200),
            (Some(200), 400),
            (Some(650), 800),
        ] {
            assert_eq!(drawn(at, 200), count, "{at:?}");
        }
    }
}
