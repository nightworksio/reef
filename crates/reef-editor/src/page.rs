//! The page a browser draws: what the library decides, shown, and what is
//! typed and pressed, told to it. Nothing here decides anything a test could
//! ask of the library, so it is tested in a browser alone (`e2e`).
//!
//! What a catalog holds is a stranger's: it is written as text, and never as
//! HTML.

mod ask;
mod browser;
mod frame;
mod message;
mod queue;
mod sign;

use leptos::prelude::*;
use leptos::task::spawn_local;
use reef_editor::api::{Project, Queue, Request, Trouble, Who};
use reef_editor::kept::Shelf;
use reef_editor::latest::Latest;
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
    /// Who they are.
    who: RwSignal<Came<Who>>,
    /// The project.
    project: RwSignal<Came<Project>>,
    /// The messages of the language they are in.
    read: RwSignal<Read>,
    /// Which reading of them is the last.
    reading: StoredValue<Latest>,
    /// The message they were last at, which the queue goes back to.
    last: RwSignal<Option<(String, String)>>,
    /// What they typed and did not save.
    shelf: RwSignal<Shelf>,
    /// Whether the browser keeps no drafts.
    unkept: RwSignal<bool>,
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
        who: RwSignal::new(None),
        project: RwSignal::new(None),
        read: RwSignal::new(Read::default()),
        reading: StoredValue::new(Latest::default()),
        last: RwSignal::new(None),
        shelf: RwSignal::new(Shelf::default()),
        unkept: RwSignal::new(false),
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
            if matches!(who, Ok(Who::Here)) && self.route.read_untracked().locale().is_none() {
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
        if self.read.read_untracked().locale != locale {
            self.read.set(Read {
                locale: locale.clone(),
                queue: None,
            });
        }
        let Some(started) = self.reading.try_update_value(Latest::start) else {
            return;
        };
        spawn_local(async move {
            let queue = ask::ask(&Request::queue(&locale)).await;
            let queue = Some(queue.and_then(|answer| answer.read()));
            if self.reading.get_value().is(started) {
                self.read.set(Read { locale, queue });
            }
        });
    }

    /// Goes to `route`.
    fn go(self, route: Route) {
        browser::push(&route.href());
        self.route.set(route);
    }

    /// Goes to `route` in the place of where somebody is.
    fn replace(self, route: Route) {
        browser::replace(&route.href());
        self.route.set(route);
    }

    /// Follows the browser's own back and forward, and keeps what was typed
    /// as the page goes away.
    fn listen(self) {
        let back = move |_| self.route.set(browser::here());
        let _ = window_event_listener_untyped("popstate", back);
        for goes in ["pagehide", "visibilitychange"] {
            let _ = window_event_listener_untyped(goes, move |_| self.keep_all());
        }
        // Where the browser keeps no draft, it is asked to ask.
        let _ = window_event_listener_untyped("beforeunload", move |event| {
            let typed = !self.shelf.read_untracked().names().is_empty();
            if typed && self.unkept.get_untracked() {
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
