//! A message: its source, its translation as it is typed, what the checks
//! say of it, and where it may be moved to.

mod aside;
mod draw;

use leptos::prelude::*;
use leptos::task::spawn_local;
use lunarlight_client::Newest;
use lunarlight_dom::{Timer, listen, platform};
use lunarlight_shortcuts::{Answer, Press};
use reef_editor::api::{Checked, Found, Message, Outcome, Place, Project, Request, Trouble, Who};
use reef_editor::draft::Draft;
use reef_editor::kept::{self, Opened};
use reef_editor::keys::{self, Does};
use reef_editor::queue::{Around, Narrowed};
use reef_editor::route::Route;
use reef_editor::walk::Step;
use reef_editor::words;

use self::aside::Aside;
use super::conflict::Took;
use super::{Page, ask, browser};

/// How long somebody pauses before what they typed is checked, in
/// milliseconds.
const CHECKED: u64 = 350;

/// How long they pause before it is kept in the browser.
const KEPT: u64 = 500;

/// What the id of each field starts with, before its place.
const FIELD: &str = "field-";

/// The id of the button that takes up a draft.
const TAKE: &str = "take";

/// What was last said of the message.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Said {
    Nothing,
    Saving,
    /// It stands in this state now.
    Saved(String),
    Unsaved,
    /// Somebody changed it since it was read.
    Stale,
    Refused(Trouble),
}

/// A draft beside the text as it is there now.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Beside {
    draft: Draft,
    /// Whether the message changed since it was typed.
    moved: bool,
}

/// How a text is written: its language and its direction.
type Written = (String, String);

/// Which message somebody is at, which stays as it is while they are.
struct At {
    place: Place,
    /// What the queue they came from was narrowed to.
    narrowed: Narrowed,
    /// What its draft is kept under.
    name: String,
    /// How its source is written.
    source: Written,
    /// How its translation is.
    target: Written,
    /// The states of its language's workflow.
    states: Vec<String>,
    aside: Aside,
    /// The side somebody took of the conflict it was in.
    settled: RwSignal<Option<Took>>,
}

/// The message somebody is at.
#[derive(Clone, Copy)]
struct Open {
    page: Page,
    at: StoredValue<At>,
    message: RwSignal<Option<Message>>,
    trouble: RwSignal<Option<Trouble>>,
    draft: RwSignal<Option<Draft>>,
    /// What a page that was closed left, until somebody takes it or not.
    offered: RwSignal<Option<Beside>>,
    /// Whether the message changed since the draft was begun.
    moved: RwSignal<bool>,
    problems: RwSignal<Vec<Found>>,
    /// Why what is typed could not be checked.
    unchecked: RwSignal<Option<Trouble>>,
    said: RwSignal<Said>,
    waits: StoredValue<Waits, LocalStorage>,
}

/// What waits for somebody to pause. Each wait ends as another of its kind
/// begins, and both as somebody goes on.
#[derive(Default)]
struct Waits {
    /// Before what is typed is checked.
    checked: Option<Timer>,
    /// Before it is kept in the browser.
    kept: Option<Timer>,
    /// The checks asked for, the last of which alone is shown.
    checking: Newest,
}

/// The message at `place`, come to from a queue narrowed as `narrowed` says.
pub fn message(page: Page, project: &Project, place: Place, narrowed: Narrowed) -> AnyView {
    page.last.set(Some((place.path.clone(), place.key.clone())));
    if page.read.read_untracked().locale != place.locale {
        page.look(&place.locale);
    }
    let who = page.who.get_untracked().and_then(Result::ok);
    let name = kept::name(who.as_ref().map_or("local", Who::id), &place);
    let direction = words::direction(Some(project), &place.locale);
    let states = project.language(&place.locale).map(|of| of.states.clone());
    browser::title(&browser::tongue(&words::tag(&place.locale)));
    let open = Open {
        page,
        at: StoredValue::new(At {
            narrowed,
            name,
            source: (words::tag(&project.source), project.direction.clone()),
            target: (words::tag(&place.locale), direction),
            states: states.unwrap_or_default(),
            place,
            aside: Aside::new(),
            settled: RwSignal::new(None),
        }),
        message: RwSignal::new(None),
        trouble: RwSignal::new(None),
        draft: RwSignal::new(None),
        offered: RwSignal::new(None),
        moved: RwSignal::new(false),
        problems: RwSignal::new(Vec::new()),
        unchecked: RwSignal::new(None),
        said: RwSignal::new(Said::Nothing),
        waits: StoredValue::new_local(Waits::default()),
    };
    open.listen();
    // Somebody who goes on to another message has paused, too.
    let name = open.name();
    on_cleanup(move || {
        let typed = page.shelf.read_untracked().typed();
        if typed.contains(&name) {
            page.keep(&name);
        }
    });
    spawn_local(async move {
        open.read(true).await;
        if open.here() && open.message.read_untracked().is_some() {
            open.look_beside();
        }
    });
    draw::drawn(open)
}

impl Open {
    /// Whether the message is still the one somebody is at: an answer may
    /// come after they went on.
    fn here(self) -> bool {
        self.said.try_get_untracked().is_some()
    }

    fn place(self) -> Place {
        self.at.with_value(|at| at.place.clone())
    }

    /// How its source and its translation are written.
    fn written(self) -> (Written, Written) {
        self.at
            .with_value(|at| (at.source.clone(), at.target.clone()))
    }

    fn name(self) -> String {
        self.at.with_value(|at| at.name.clone())
    }

    fn saving(self) -> bool {
        self.said.read_untracked() == Said::Saving
    }

    /// Whether its texts may be typed in.
    fn writable(self) -> bool {
        let writable = self.message.read().as_ref().is_some_and(|m| m.writable);
        writable && self.offered.read().is_none()
    }

    /// Whether there is anything typed that is not saved.
    fn typed(self) -> bool {
        self.draft.read().as_ref().is_some_and(Draft::changed)
    }

    /// The messages before and after it.
    fn around(self) -> Around {
        let read = self.page.read.read();
        let Some(Ok(queue)) = &read.queue else {
            return Around::default();
        };
        self.at
            .with_value(|at| queue.around(&at.place, &at.narrowed))
    }

    /// The page of the message a step away, where there is one.
    fn to(self, step: Step) -> Option<Route> {
        let around = self.around();
        let place = match step {
            Step::Next => around.next,
            Step::Previous => around.previous,
        }?;
        let narrowed = self.at.with_value(|at| at.narrowed.clone());
        Some(Route::Message { place, narrowed })
    }

    /// The shortcuts, for as long as somebody is at the message.
    fn listen(self) {
        let window = window();
        let Ok(mut shortcuts) = keys::shortcuts(platform(&window.navigator())) else {
            return;
        };
        let answer = move |press: &Press, at| match shortcuts.press(press, at) {
            Answer::Act(does) if !self.takes(does) => Answer::Passed,
            answer => answer,
        };
        let act = move |does| match does {
            Does::Save if aside::commenting() => self.tell(),
            Does::Save => self.save(),
            Does::Take => self.put_best(),
            Does::Undo => self.stepped(true),
            Does::Go(step) => {
                if let Some(route) = untrack(|| self.to(step)) {
                    self.page.go(route);
                }
            }
        };
        // It listens until this is let go of, with what else is held here.
        StoredValue::new_local(listen(&window, answer, act).ok());
    }

    /// Whether the page answers the shortcut that `does` so now, and the
    /// browser is not left to do with its keys what it does.
    fn takes(self, does: Does) -> bool {
        // In the field of a comment, only what sends it and what leaves it.
        let here = match does {
            Does::Take => !aside::commenting(),
            Does::Undo => !aside::commenting() && self.undoes(),
            Does::Save | Does::Go(_) => true,
        };
        here && !browser::asking()
    }

    /// Reads the message, and what was typed of it: with the focus in its
    /// first text where it is just come to.
    async fn read(self, arriving: bool) {
        let Some(request) = self.at.try_with_value(|at| Request::message(&at.place)) else {
            return;
        };
        let answer = ask::ask(&request).await;
        if !self.here() {
            return;
        }
        let message: Message = match answer.and_then(|answer| answer.read()) {
            Ok(message) => message,
            Err(trouble) => return self.trouble.set(Some(trouble)),
        };
        self.trouble.set(None);
        let name = self.name();
        let stored = browser::kept(&name);
        let opened = self
            .page
            .shelf
            .with_untracked(|drafts| drafts.opened(&name, stored.as_deref(), &message));
        let mut draft = Draft::of(&message);
        let (mut moved, mut offered) = (false, None);
        match opened {
            Opened::Fresh => {}
            Opened::Spent => self.page.discard(&name),
            Opened::Typed {
                draft: typed,
                moved: since,
            } => {
                draft = typed;
                moved = since;
            }
            Opened::Offered { draft, moved } => offered = Some(Beside { draft, moved }),
        }
        let first = match (&offered, message.writable) {
            (Some(_), _) => Some(TAKE.to_owned()),
            (None, true) => Some(format!("{FIELD}0")),
            (None, false) => None,
        };
        let checks = draft.changed();
        self.problems.set(message.problems.clone());
        self.unchecked.set(None);
        self.moved.set(moved);
        self.offered.set(offered);
        self.draft.set(Some(draft));
        self.message.set(Some(message));
        if checks {
            self.check(0);
        }
        if let Some(id) = first.filter(|_| arriving) {
            self.page.arrival.focus(id);
        }
    }

    /// `text` typed as the one for `when`: kept in the page at once, and in
    /// the browser and checked once they pause.
    fn write(self, when: &str, text: String) {
        self.draft.update(|draft| {
            if let Some(draft) = draft {
                draft.write(when, text);
            }
        });
        if self.said.get_untracked() != Said::Nothing {
            self.said.set(Said::Nothing);
        }
        self.aside().typed();
        self.put();
        self.check(CHECKED);
    }

    /// What is typed, on the shelf now and in the browser soon.
    fn put(self) {
        let (page, name) = (self.page, self.name());
        if let Some(draft) = self.draft.read_untracked().as_ref() {
            page.shelf.update(|shelf| shelf.put(&name, draft));
        }
        let kept = Timer::new(&window(), KEPT, move || page.keep(&name));
        self.waits.update_value(|waits| waits.kept = kept.ok());
    }

    /// Has what is typed checked after `pause` milliseconds, unless something
    /// else is typed by then.
    fn check(self, pause: u64) {
        self.unasked();
        let checked = Timer::new(&window(), pause, move || self.ask_checks());
        self.waits
            .update_value(|waits| waits.checked = checked.ok());
    }

    fn ask_checks(self) {
        let Some(texts) = self.draft.read_untracked().as_ref().map(Draft::texts) else {
            return;
        };
        let request = Request::check(&self.place(), &texts);
        let asked = async move { ask::ask(&request).await };
        let asked = self.waits.with_value(|waits| waits.checking.ask(asked));
        spawn_local(async move {
            // Nothing where something else was typed since.
            let Some(answer) = asked.await.filter(|_| self.here()) else {
                return;
            };
            match answer.and_then(|answer| answer.read::<Checked>()) {
                Ok(checked) => {
                    self.unchecked.set(None);
                    self.problems.set(checked.problems);
                }
                Err(trouble) => self.unchecked.set(Some(trouble)),
            }
        });
    }

    /// Whatever the checks were asked, or were about to be, answered to
    /// nobody.
    fn unasked(self) {
        self.waits.update_value(|waits| {
            waits.checked = None;
            waits.checking.forget();
        });
    }

    /// Saves what is typed.
    fn save(self) {
        if self.saving() || !untrack(|| self.writable()) {
            return;
        }
        let Some(sent) = self.draft.get_untracked() else {
            return;
        };
        self.said.set(Said::Saving);
        // Whatever the checks answer from here on is of what was sent.
        self.unasked();
        let (page, name) = (self.page, self.name());
        let place = self.place();
        spawn_local(async move {
            let texts = sent.texts();
            let request = Request::save(&place, &sent.seen, &texts);
            let answer = ask::ask(&request).await;
            let came = answer.and_then(|answer| answer.edited());
            if let Ok(Outcome::Written { state, .. }) = &came {
                if page.shelf.try_update(|shelf| shelf.landed(&name, &sent)) == Some(true) {
                    browser::forget(&name);
                }
                let mut said = texts.iter().map(|text| text.text.as_str());
                let said = said.find(|text| !text.is_empty());
                page.read.update(|read| {
                    if let Some(Ok(queue)) = &mut read.queue
                        && read.locale == place.locale
                    {
                        queue.moved(&place, state, said);
                    }
                });
            }
            self.came(came).await;
        });
    }

    /// Moves the translation as it is there to `to`.
    fn advance(self, to: String) {
        let seen = self
            .message
            .read_untracked()
            .as_ref()
            .map(|m| m.version.clone());
        let Some(seen) = seen.filter(|_| !self.saving() && !untrack(|| self.typed())) else {
            return;
        };
        self.said.set(Said::Saving);
        let (page, place) = (self.page, self.place());
        spawn_local(async move {
            let answer = ask::ask(&Request::moved(&place, &seen, &to)).await;
            let came = answer.and_then(|answer| answer.edited());
            if let Ok(Outcome::Written { .. }) = &came {
                page.look(&place.locale);
            }
            self.came(came).await;
        });
    }

    /// What came of a save or a move, said.
    async fn came(self, came: Result<Outcome, Trouble>) {
        if !self.here() {
            return;
        }
        match came {
            Ok(Outcome::Written { state, .. }) => {
                self.read(false).await;
                if self.here() {
                    self.said.set(Said::Saved(state));
                    self.aside().settled();
                    self.read_history();
                }
            }
            Ok(Outcome::Failed { problems }) => {
                self.problems.set(problems);
                self.said.set(Said::Unsaved);
            }
            Ok(outcome) if outcome.stale() => {
                self.read(false).await;
                if self.here() {
                    self.said.set(Said::Stale);
                }
            }
            Ok(Outcome::Refused { what, todo, .. }) => {
                self.said.set(Said::Refused(Trouble::said(what, todo)));
            }
            Err(trouble) => self.said.set(Said::Refused(trouble)),
        }
    }

    /// Takes up the draft that is offered.
    fn take(self) {
        let Some(beside) = self.offered.get_untracked() else {
            return;
        };
        self.draft.set(Some(beside.draft));
        self.moved.set(beside.moved);
        self.offered.set(None);
        self.put();
        self.check(0);
        browser::focus(format!("{FIELD}0"));
    }

    /// Discards what is typed, or the draft that is offered: the text is the
    /// one there now.
    fn discard(self) {
        self.page.discard(&self.name());
        self.unasked();
        if let Some(message) = self.message.read_untracked().as_ref() {
            self.draft.set(Some(Draft::of(message)));
            self.problems.set(message.problems.clone());
        }
        self.unchecked.set(None);
        self.offered.set(None);
        self.moved.set(false);
        self.said.set(Said::Nothing);
        self.aside().settled();
        browser::focus(format!("{FIELD}0"));
    }

    /// The side somebody took of the conflict it was in.
    fn settled(self) -> RwSignal<Option<Took>> {
        self.at.with_value(|at| at.settled)
    }

    /// The conflict it was in is settled, as `side` where it was of the
    /// message: it is read anew, and the queue.
    fn resettled(self, side: Option<Took>) {
        self.settled().set(side);
        self.page.look(&self.place().locale);
        self.read_history();
        spawn_local(async move {
            self.page.arrival.go();
            self.read(true).await;
            if self.here() {
                self.read_context();
            }
        });
    }
}
