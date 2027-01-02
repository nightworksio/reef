//! The page a browser draws: what the library decides, shown, and what is
//! typed and pressed, told to it. Nothing here decides anything a test could
//! ask of the library, so it is tested in a browser alone (`e2e`).
//!
//! What a catalog holds is a stranger's: it is written as text, and never as
//! HTML.

mod access;
mod ask;
mod browser;
mod conflict;
mod frame;
mod invites;
mod message;
mod passkeys;
mod queue;
mod sign;

use std::collections::BTreeSet;

use leptos::prelude::*;
use leptos::task::spawn_local;
use lunarlight_client::Newest;
use reef_editor::api::{May, Project, Queue, Request, Trouble, Who};
use reef_editor::kept::Shelf;
use reef_editor::route::Route;

/// What was asked for: nothing yet, it, or why it did not come.
type Came<T> = Option<Result<T, Trouble>>;

/// The messages of the language they were last read for.
#[derive(Debug, Clone, Default)]
struct Read {
    locale: String,
    queue: Came<Queue>,
}

/// What every part of the page reads, for as long as the page is open.
#[derive(Clone, Copy)]
struct Page {
    /// Where somebody is.
    route: RwSignal<Route>,
    /// Where the focus was as they went there.
    arrival: browser::Arrival,
    /// Who they are.
    who: RwSignal<Came<Who>>,
    /// The project.
    project: RwSignal<Came<Project>>,
    /// The messages of the language they are in.
    read: RwSignal<Read>,
    /// The readings of them, the last of which alone is shown.
    reading: StoredValue<Newest>,
    /// The message they were last at, which the queue goes back to.
    last: RwSignal<Option<(String, String)>>,
    /// What they typed and did not save.
    shelf: RwSignal<Shelf>,
    /// Whether the browser keeps no drafts.
    unkept: RwSignal<bool>,
    /// Whether the server keeps no comments and no history.
    storeless: RwSignal<bool>,
    /// The parts beside a message that are folded.
    folded: StoredValue<BTreeSet<&'static str>>,
}

/// Draws the page, and asks who uses it.
pub fn start() {
    std::panic::set_hook(Box::new(|why| browser::stopped(why.location())));
    let route = browser::here();
    if route.carries() {
        // Before anything else: the token is in no address from here on.
        browser::replace(&route.href());
    }
    let page = Page {
        route: RwSignal::new(route),
        arrival: browser::Arrival::now(),
        who: RwSignal::new(None),
        project: RwSignal::new(None),
        read: RwSignal::new(Read::default()),
        reading: StoredValue::new(Newest::new()),
        last: RwSignal::new(None),
        shelf: RwSignal::new(Shelf::default()),
        unkept: RwSignal::new(false),
        storeless: RwSignal::new(false),
        folded: StoredValue::new(BTreeSet::from(["code", "comments", "conflicts", "history"])),
    };
    page.listen();
    // What draws the page also sets up what a request waits on.
    leptos::mount::mount_to_body(move || frame::frame(page));
    browser::started();
    page.arrive();
}

impl Page {
    /// Asks who uses the page, and then for the project.
    fn arrive(self) {
        spawn_local(async move {
            let who = ask::ask(&Request::who()).await;
            let who = who.and_then(|answer| answer.who());
            let signed = who.is_ok();
            if let Ok(who) = &who {
                let drafts = Shelf::of(who.id(), browser::names());
                self.shelf.set(drafts);
            }
            if matches!(who, Ok(Who::Here)) && self.route.read_untracked().signs_in() {
                // Nobody signs in here, so there is no page to sign in on.
                self.replace(Route::Home);
            }
            self.who.set(Some(who));
            if signed {
                let project = ask::ask(&Request::project()).await;
                self.project
                    .set(Some(project.and_then(|answer| answer.read())));
            }
        });
    }

    /// Reads the messages of `locale`, and shows those read before until they
    /// came.
    fn look(self, locale: &str) {
        let locale = locale.to_owned();
        spawn_local(async move { self.reread(locale).await });
    }

    /// As [`Page::look`] does, done once they came.
    async fn reread(self, locale: String) {
        if self.read.read_untracked().locale != locale {
            self.read.set(Read {
                locale: locale.clone(),
                queue: None,
            });
        }
        let request = Request::queue(&locale);
        let asked = async move { ask::ask(&request).await };
        let asked = self.reading.with_value(|reading| reading.ask(asked));
        // Nothing where the queue was asked for again since.
        if let Some(queue) = asked.await {
            let queue = Some(queue.and_then(|answer| answer.read()));
            self.read.set(Read { locale, queue });
        }
    }

    /// What whoever uses the page may do in `locale`.
    fn may(self, locale: &str) -> May {
        let project = self.project.read_untracked();
        let project = project.as_ref().and_then(|came| came.as_ref().ok());
        let language = project.and_then(|project| project.language(locale));
        language.map(|language| language.may).unwrap_or_default()
    }

    /// Whether the part `name` is open, as somebody left it.
    fn unfolded(self, name: &str) -> bool {
        !self.folded.with_value(|folded| folded.contains(name))
    }

    /// Remembers whether somebody folds the part `name`.
    fn folds(self, name: &'static str) -> impl Fn(web_sys::Event) + 'static {
        move |event| {
            let part = event_target::<web_sys::Element>(&event);
            self.fold(name, !part.has_attribute("open"));
        }
    }

    /// Remembers it as the title of the part is clicked, by a key or a mouse:
    /// a browser says that a part was opened only a moment after, when
    /// somebody may be at the next message already.
    fn clicks(self, name: &'static str) -> impl Fn(web_sys::MouseEvent) + 'static {
        move |event| {
            let title = event_target::<web_sys::Element>(&event);
            // It is opened or folded once this was heard, so it is as it was.
            if let Ok(Some(part)) = title.closest("details") {
                self.fold(name, part.has_attribute("open"));
            }
        }
    }

    fn fold(self, name: &'static str, away: bool) {
        self.folded.update_value(|folded| {
            if away {
                folded.insert(name);
            } else {
                folded.remove(name);
            }
        });
    }

    /// Goes to `route`.
    fn go(self, route: Route) {
        browser::push(&route.href());
        self.arrival.go();
        self.route.set(route);
    }

    /// Goes to `route` in the place of where somebody is, which is no page
    /// they were at.
    fn replace(self, route: Route) {
        browser::replace(&route.href());
        self.route.set(route);
    }

    /// Follows the browser's own back and forward, and keeps what was typed
    /// as the page goes away.
    fn listen(self) {
        let back = move |_| {
            self.arrival.go();
            self.route.set(browser::here());
        };
        let _ = window_event_listener_untyped("popstate", back);
        for goes in ["pagehide", "visibilitychange"] {
            let _ = window_event_listener_untyped(goes, move |_| self.keep_all());
        }
        // Where the browser keeps no draft, it is asked to ask, and of a
        // comment that was begun, which only the page keeps.
        let _ = window_event_listener_untyped("beforeunload", move |event| {
            let kept = self.shelf.read_untracked();
            let typed = !kept.names().is_empty() && self.unkept.get_untracked();
            if typed || kept.unsent() > 0 {
                event.prevent_default();
            }
        });
    }

    /// Keeps the draft under `name` in the browser, as it is now.
    fn keep(self, name: &str) {
        let stored = self.shelf.try_update_untracked(|shelf| shelf.stored(name));
        match stored.flatten() {
            Some(draft) => {
                if !browser::keep(name, &draft) {
                    self.unkept.set(true);
                }
            }
            None => browser::forget(name),
        }
    }

    /// Keeps every draft typed in this page.
    fn keep_all(self) {
        let typed = self.shelf.read_untracked().typed();
        for name in typed {
            self.keep(&name);
        }
    }

    /// The draft under `name` gone.
    fn discard(self, name: &str) {
        self.shelf.update(|shelf| shelf.discard(name));
        browser::forget(name);
    }
}
