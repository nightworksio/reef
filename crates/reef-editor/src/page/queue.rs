//! The messages of a language, to choose one from.

use leptos::ev::KeyboardEvent;
use leptos::prelude::*;
use reef_editor::api::{Listed, Noted, Project, Queue};
use reef_editor::kept;
use reef_editor::queue::Narrowed;
use reef_editor::route::Route;
use reef_editor::walk::{Step, stepped};
use reef_editor::words;

use super::frame::{followed, troubled, waiting};
use super::{Page, browser};

/// How many messages are drawn before more are asked for: more than a person
/// looks through, and few enough to be drawn at once.
const MOST: usize = 200;

/// The id of the field they are looked for in.
const FIND: &str = "find";

/// What the id of each message's link starts with, before its place.
const ROW: &str = "row-";

/// What the list is drawn from.
#[derive(Clone, Copy)]
struct Look {
    page: Page,
    locale: StoredValue<String>,
    states: StoredValue<Vec<String>>,
    narrowed: RwSignal<Narrowed>,
    most: RwSignal<usize>,
    /// The messages looked for.
    found: Memo<Vec<Listed>>,
}

impl Look {
    /// The list narrowed otherwise, which its address then says.
    fn narrow(self, change: impl FnOnce(&mut Narrowed)) {
        self.narrowed.update(change);
        self.most.set(MOST);
        let route = Route::Queue {
            locale: self.locale.get_value(),
            narrowed: self.narrowed.get_untracked(),
        };
        browser::replace(&route.href());
    }

    /// The page of `listed`.
    fn to(self, listed: &Listed) -> Route {
        Route::Message {
            place: self.locale.with_value(|locale| listed.at(locale)),
            narrowed: self.narrowed.get(),
        }
    }

    /// What a key does in the list: the arrows walk it, and enter in the
    /// field opens the first.
    fn pressed(self, event: &KeyboardEvent) {
        if event.is_composing() || event.alt_key() || event.ctrl_key() || event.meta_key() {
            return;
        }
        let at = browser::focused().and_then(|id| id.strip_prefix(ROW)?.parse().ok());
        let count = self
            .found
            .read_untracked()
            .len()
            .min(self.most.get_untracked());
        let step = match event.key().as_str() {
            "ArrowDown" => Step::Next,
            "ArrowUp" => Step::Previous,
            "Enter" if at.is_none() => {
                let first = self.found.read_untracked().first().cloned();
                if let Some(first) = first {
                    event.prevent_default();
                    self.page.go(untrack(|| self.to(&first)));
                }
                return;
            }
            _ => return,
        };
        event.prevent_default();
        match stepped(count, at, step) {
            Some(to) => browser::focus_now(&format!("{ROW}{to}")),
            None if step == Step::Previous => browser::focus_now(FIND),
            None => {}
        }
    }
}

/// The messages of `locale`, narrowed as `narrowed` says.
pub fn queue(page: Page, project: &Project, locale: String, narrowed: Narrowed) -> AnyView {
    page.look(&locale);
    let name = browser::tongue(&words::tag(&locale));
    browser::title(&name);
    let states = project.language(&locale).map(|of| of.states.clone());
    let narrowed = RwSignal::new(narrowed);
    let look = Look {
        page,
        locale: StoredValue::new(locale.clone()),
        states: StoredValue::new(states.unwrap_or_default()),
        narrowed,
        most: RwSignal::new(MOST),
        found: Memo::new(move |_| match &page.read.read().queue {
            Some(Ok(queue)) => queue.narrowed(&narrowed.read()),
            _ => Vec::new(),
        }),
    };
    let came = Memo::new(move |_| match &page.read.read().queue {
        None => None,
        Some(Ok(_)) => Some(Ok(())),
        Some(Err(trouble)) => Some(Err(trouble.clone())),
    });
    let (source, target) = (
        (words::tag(&project.source), project.direction.clone()),
        (
            words::tag(&locale),
            words::direction(Some(project), &locale),
        ),
    );
    view! {
        <h1>{name} " " <small>{locale}</small></h1>
        {move || match came.get() {
            None => waiting().into_any(),
            Some(Err(trouble)) => troubled(&trouble).into_any(),
            Some(Ok(())) => list(look, source.clone(), target.clone()).into_any(),
        }}
    }
    .into_any()
}

/// How a text is written: its language and its direction.
type Written = (String, String);

fn list(look: Look, source: Written, target: Written) -> impl IntoView {
    let back = look.page.last.get_untracked();
    let back = back.and_then(|(path, key)| {
        let found = look.found.read_untracked();
        found
            .iter()
            .take(MOST)
            .position(|listed| listed.path == path && listed.key == key)
    });
    browser::focus(back.map_or_else(|| FIND.to_owned(), |at| format!("{ROW}{at}")));
    let find = move |event| {
        let find = event_target_value(&event);
        look.narrow(|narrowed| narrowed.find = find);
    };
    let rows = move || {
        let found = look.found.get().into_iter().take(look.most.get());
        found.enumerate().collect::<Vec<_>>()
    };
    let said = move || match look.found.read().len() {
        0 => "No messages.".to_owned(),
        1 => "1 message.".to_owned(),
        count => format!("{count} messages."),
    };
    view! {
        {move || held_back(look.page)}
        <div class="look" on:keydown=move |event| look.pressed(&event)>
            <div class="tools">
                <label class="find">
                    <span>"Find"</span>
                    <input
                        id=FIND
                        type="search"
                        autocomplete="off"
                        placeholder="Words in a text or a key"
                        prop:value=move || look.narrowed.read().find.clone()
                        on:input=find
                    />
                </label>
                {move || states(look)}
            </div>
            <p class="count" role="status">{said}</p>
            <ul class="rows">
                <For each=rows key=|row| row.clone() let((at, listed))>
                    {row(look, at, &listed, source.clone(), target.clone())}
                </For>
            </ul>
        </div>
        <Show when=move || { look.found.read().len() > look.most.get() }>
            <button type="button" on:click=move |_| look.most.update(|most| *most += MOST)>
                "Show more"
            </button>
        </Show>
    }
}

/// The states to narrow the list to, each with how many messages stand in
/// it.
fn states(look: Look) -> impl IntoView {
    let read = look.page.read.read();
    let Some(Ok(queue)) = &read.queue else {
        return ().into_any();
    };
    let narrowed = look.narrowed.read();
    let counts = look
        .states
        .with_value(|states| queue.counts(states, &narrowed));
    let buttons = counts.into_iter().map(|count| {
        let pressed = count.state == narrowed.state;
        let name = count.state.as_deref().map(words::state);
        let tone = tone(look, count.state.as_deref());
        let state = count.state;
        let choose = move |_| {
            let state = state.clone();
            look.narrow(|narrowed| narrowed.state = state);
        };
        view! {
            <button type="button" aria-pressed=pressed.to_string() on:click=choose>
                <span class=format!("dot {tone}")></span>
                {name.unwrap_or_else(|| "all".to_owned())}
                " "
                <b>{count.count}</b>
            </button>
        }
    });
    view! {
        <div class="states" role="group" aria-label="Where they stand">
            {buttons.collect_view()}
        </div>
    }
    .into_any()
}

fn tone(look: Look, state: Option<&str>) -> &'static str {
    let of = |state| look.states.with_value(|states| words::tone(state, states));
    state.map_or("any", of)
}

/// A message of the list.
fn row(
    look: Look,
    at: usize,
    listed: &Listed,
    source: Written,
    target: Written,
) -> impl IntoView + use<> {
    let to = StoredValue::new(listed.clone());
    let open = move |event| {
        let route = to.with_value(|listed| untrack(|| look.to(listed)));
        followed(look.page, route)(event);
    };
    let who = look.page.who.get_untracked().and_then(Result::ok);
    let place = look.locale.with_value(|locale| listed.at(locale));
    let name = who.map(|who| kept::name(who.id(), &place));
    let draft = move || {
        let has = |name: &String| look.page.shelf.read().names().contains(name.as_str());
        let drafted = name.as_ref().is_some_and(has);
        drafted.then(|| view! { <em class="draft">"not saved"</em> })
    };
    let keyed = listed.key != listed.source;
    let tone = tone(look, Some(&listed.state));
    view! {
        <li>
            <a
                id=format!("{ROW}{at}")
                class="row"
                href=move || to.with_value(|listed| look.to(listed).href())
                on:click=open
            >
                <span class="source" lang=source.0 dir=source.1>
                    {listed.source.clone()}
                </span>
                <span class="translation" lang=target.0 dir=target.1>
                    {listed.translation.clone()}
                </span>
                <span class="state">
                    {draft}
                    <span class=format!("dot {tone}")></span>
                    {words::state(&listed.state)}
                </span>
                <span class="where" dir="ltr">
                    {keyed.then(|| view! { <code>{listed.key.clone()}</code> })}
                    <span>{listed.path.clone()}</span>
                </span>
            </a>
        </li>
    }
}

/// What holds messages of the language back: keys in conflict, and records
/// that do not read.
fn held_back(page: Page) -> impl IntoView {
    let read = page.read.read();
    let Some(Ok(Queue {
        unkept, conflicts, ..
    })) = &read.queue
    else {
        return ().into_any();
    };
    // Settling a conflict here is to come: its place is in this note.
    view! {
        {noted(
            conflicts,
            "in conflict: two branches moved them apart, and they wait until that is settled. \
             Tell whoever looks after the project.",
        )}
        {noted(
            unkept,
            "not read: where its messages stand is not known, and they are left out of the list. \
             Tell whoever looks after the project.",
        )}
    }
    .into_any()
}

/// `notes`, where there are any, and what is said of them.
fn noted(notes: &[Noted], what: &'static str) -> impl IntoView + use<> {
    (!notes.is_empty()).then(|| {
        let each = notes.iter().map(|note| {
            view! {
                <li>
                    <code>{note.path.clone()}</code>
                    " "
                    {note.what.clone()}
                </li>
            }
        });
        view! {
            <details class="note warn">
                <summary>{notes.len()} " " {what}</summary>
                <ul>{each.collect_view()}</ul>
            </details>
        }
    })
}
