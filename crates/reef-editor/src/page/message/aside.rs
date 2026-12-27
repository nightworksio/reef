//! What is beside a message, for whoever translates it: the glossary's terms,
//! the memory's matches, what an engine suggests where they ask for it, where
//! the code uses it, what people said of it and what was done to it.
//!
//! None of it is waited for: the message is drawn first, and each part comes
//! after it with words of its own for loading and for failing.

mod draw;

use std::time::Duration;

use leptos::prelude::*;
use leptos::task::spawn_local;
use reef_editor::api::{
    Checked, Comment, Context, Event, Found, Request, Suggestion, Text, Trouble,
};
use reef_editor::beside::{Best, best};
use reef_editor::draft::Draft;
use reef_editor::queue::CONFLICT;
use reef_editor::steps::Steps;

use super::super::{Came, ask, browser};
use super::{FIELD, Open, Said};

pub use draw::{aside, steps};

/// How long a message is looked at before what is beside it is asked for:
/// somebody who walks past it asks for nothing.
const LOOKED: Duration = Duration::from_millis(200);

/// The id of the field a comment is typed in.
const COMMENT: &str = "comment";

/// What came of asking the engines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// They were not asked.
    Nothing,
    /// They are being asked.
    Asking,
    /// What they answered.
    Came(Result<Suggestion, Trouble>),
}

/// What is beside a message.
#[derive(Clone, Copy)]
pub struct Aside {
    context: RwSignal<Came<Context>>,
    asked: RwSignal<Asked>,
    /// What a save of the suggestion would be told: more than the engines are
    /// held to, as the glossary and the style guide are.
    judged: RwSignal<Option<Vec<Found>>>,
    /// What each text put in from here replaced.
    steps: RwSignal<Steps<Vec<Text>>>,
    /// Whether nothing was typed since one was put in: what the browser's own
    /// key for undoing is then for.
    just_put: RwSignal<bool>,
    comments: RwSignal<Came<Vec<Comment>>>,
    history: RwSignal<Came<Vec<Event>>>,
    /// Whether a comment is being sent, and why the last was not.
    telling: RwSignal<bool>,
    untold: RwSignal<Option<Trouble>>,
}

impl Aside {
    /// Nothing asked for yet.
    pub fn new() -> Self {
        Self {
            context: RwSignal::new(None),
            asked: RwSignal::new(Asked::Nothing),
            judged: RwSignal::new(None),
            steps: RwSignal::new(Steps::default()),
            just_put: RwSignal::new(false),
            comments: RwSignal::new(None),
            history: RwSignal::new(None),
            telling: RwSignal::new(false),
            untold: RwSignal::new(None),
        }
    }

    /// Something was typed.
    pub fn typed(self) {
        if self.just_put.get_untracked() {
            self.just_put.set(false);
        }
    }

    /// The text is another than any that was replaced: saved, or discarded.
    pub fn settled(self) {
        self.steps.set(Steps::default());
        self.just_put.set(false);
    }
}

/// Asks `request` for what `to` shows.
fn fetch<T: serde::de::DeserializeOwned + Send + Sync + 'static>(
    request: Request,
    to: RwSignal<Came<T>>,
) {
    spawn_local(async move {
        let answer = ask::ask(&request).await;
        // Nothing holds it where somebody went on.
        let _ = to.try_set(Some(answer.and_then(|answer| answer.read())));
    });
}

impl Open {
    pub fn aside(self) -> Aside {
        self.at.with_value(|at| at.aside)
    }

    /// Asks for what is beside the message, once it was looked at.
    pub fn look_beside(self) {
        set_timeout(
            move || {
                if self.here() {
                    self.read_context();
                    self.read_comments();
                    self.read_history();
                }
            },
            LOOKED,
        );
    }

    /// Whether the message is in conflict: it is translated by nobody until
    /// that is settled, so there is nothing beside it to translate it with.
    pub fn apart(self) -> bool {
        let message = self.message.read();
        message
            .as_ref()
            .is_some_and(|message| message.state == CONFLICT)
    }

    pub fn read_context(self) {
        if untrack(|| self.apart()) {
            return;
        }
        self.aside().context.set(None);
        fetch(Request::context(&self.place()), self.aside().context);
    }

    fn read_comments(self) {
        let to = self.aside().comments;
        if !self.page.storeless.get_untracked() {
            to.set(None);
        }
        self.read_kept(Request::comments(&self.place()), to);
    }

    /// Reads what was done to the message, again where something was.
    pub fn read_history(self) {
        self.read_kept(Request::history(&self.place()), self.aside().history);
    }

    /// Asks `request` for what the store keeps, which `to` shows. A server
    /// without a store says so to whichever is answered first: that is no
    /// failure, and neither is asked for again.
    fn read_kept<T: serde::de::DeserializeOwned + Send + Sync + 'static>(
        self,
        request: Request,
        to: RwSignal<Came<T>>,
    ) {
        let page = self.page;
        if page.storeless.get_untracked() {
            return;
        }
        spawn_local(async move {
            let answer = ask::ask(&request).await;
            let came = answer.and_then(|answer| answer.read());
            if came.as_ref().is_err_and(|why: &Trouble| why.storeless) {
                page.storeless.set(true);
            } else {
                // Nothing holds it where somebody went on.
                let _ = to.try_set(Some(came));
            }
        });
    }

    /// Where the translation the key takes up is.
    fn best(self) -> Option<Best> {
        let (draft, asked, context) = (
            self.draft.read(),
            self.aside().asked.read(),
            self.aside().context.read(),
        );
        let suggested = match &*asked {
            Asked::Came(Ok(suggestion)) => Some(suggestion),
            _ => None,
        };
        let context = context.as_ref().and_then(|context| context.as_ref().ok());
        best(draft.as_ref()?, suggested, context)
    }

    /// Puts the best translation beside the message into its fields.
    pub fn put_best(self) {
        let texts = untrack(|| match self.best()? {
            Best::Suggested => match &*self.aside().asked.read() {
                Asked::Came(Ok(suggestion)) => suggestion.texts().map(<[Text]>::to_vec),
                _ => None,
            },
            Best::Remembered(at) => match &*self.aside().context.read() {
                Some(Ok(context)) => context
                    .memory
                    .get(at)
                    .map(|found| found.translation.clone()),
                _ => None,
            },
        });
        if let Some(texts) = texts {
            self.put_in(&texts);
        }
    }

    /// Puts `texts` into the fields of their conditions, as if they were
    /// typed. What they replace is a step back.
    fn put_in(self, texts: &[Text]) {
        if self.saving() || !untrack(|| self.writable()) {
            return;
        }
        let Some(draft) = self.draft.get_untracked() else {
            return;
        };
        let mut put = draft.clone();
        put.put(texts);
        if put != draft {
            self.aside().steps.update(|steps| steps.step(draft.typed()));
            self.retyped(put);
            self.aside().just_put.set(true);
        }
        let fields = draft.fields.iter();
        let mut fields = fields.map(|field| texts.iter().any(|text| text.when == field.when));
        let at = fields.position(|taken| taken).unwrap_or_default();
        browser::focus(format!("{FIELD}{at}"));
    }

    /// `draft` in the place of the one typed.
    fn retyped(self, draft: Draft) {
        self.draft.set(Some(draft));
        self.said.set(Said::Nothing);
        self.put();
        self.check(Duration::ZERO);
    }

    /// Whether the key for undoing is this page's to answer: where the last
    /// thing done was to put a text in, which the browser knows nothing of.
    pub fn undoes(self) -> bool {
        self.aside().just_put.get_untracked()
    }

    /// A step back, or forth again, among the texts that were replaced.
    pub fn stepped(self, back: bool) {
        if self.saving() || !untrack(|| self.writable()) {
            return;
        }
        let Some(mut draft) = self.draft.get_untracked() else {
            return;
        };
        let now = draft.typed();
        let steps = self.aside().steps;
        let to = steps.try_update(|steps| {
            if back {
                steps.back(now)
            } else {
                steps.forth(now)
            }
        });
        if let Some(texts) = to.flatten() {
            draft.put(&texts);
            self.retyped(draft);
            let more = steps.with_untracked(Steps::has_back);
            self.aside().just_put.set(more);
        }
    }

    /// Asks the engines for a translation.
    fn suggest(self) {
        let asked = self.aside().asked;
        if *asked.read_untracked() == Asked::Asking {
            return;
        }
        asked.set(Asked::Asking);
        let judged = self.aside().judged;
        judged.set(None);
        let place = self.place();
        spawn_local(async move {
            let answer = ask::ask(&Request::suggest(&place)).await;
            let came = answer.and_then(|answer| answer.read::<Suggestion>());
            let texts = came.as_ref().ok().and_then(Suggestion::texts);
            let check = texts.map(|texts| Request::check(&place, texts));
            // One for a message somebody left is shown to nobody.
            if asked.try_set(Asked::Came(came)).is_some() {
                return;
            }
            let Some(check) = check else {
                return;
            };
            let checked = ask::ask(&check).await;
            if let Ok(checked) = checked.and_then(|answer| answer.read::<Checked>()) {
                let _ = judged.try_set(Some(checked.problems));
            }
        });
    }

    /// Sends the comment somebody typed.
    pub fn tell(self) {
        let (page, name, aside) = (self.page, self.name(), self.aside());
        let text = page
            .shelf
            .with_untracked(|shelf| shelf.begun(&name).to_owned());
        if text.is_empty() || aside.telling.get_untracked() {
            return;
        }
        aside.telling.set(true);
        let request = Request::comment(&self.place(), &text);
        spawn_local(async move {
            let answer = ask::ask(&request).await;
            let came = answer.and_then(|answer| answer.read::<Vec<Comment>>());
            if came.is_ok() {
                page.shelf.update(|shelf| shelf.sent(&name, &text));
            }
            if !self.here() {
                return;
            }
            aside.telling.set(false);
            match came {
                Ok(comments) => {
                    aside.untold.set(None);
                    aside.comments.set(Some(Ok(comments)));
                }
                Err(why) => aside.untold.set(Some(why)),
            }
        });
    }
}

/// Whether a comment is what somebody is typing.
pub fn commenting() -> bool {
    browser::focused().is_some_and(|id| id == COMMENT)
}
