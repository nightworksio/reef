//! The messages of a language, to choose one from.

use leptos::ev::KeyboardEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use lunarlight_parts::{Dialog, Name, Plan};
use reef_editor::api::{Act, Done, Listed, May, Noted, Project, Request, Trouble};
use reef_editor::kept;
use reef_editor::picked::{Again, Picked, Sum};
use reef_editor::queue::Narrowed;
use reef_editor::route::Route;
use reef_editor::walk::{Step, drawn, stepped};
use reef_editor::words;

use super::conflict::{Took, settling};
use super::frame::{followed, troubled, waiting};
use super::{Page, ask, browser};

/// How many messages are drawn before more are asked for: more than a person
/// looks through, and few enough to be drawn at once.
const MOST: usize = 200;

/// The id of the field they are looked for in.
const FIND: &str = "find";

/// What the id of each message's link starts with, before its place.
const ROW: &str = "row-";

/// What the id of each message's box starts with, before its place.
const PICK: &str = "pick-";

/// The id of what is said of the conflicts.
const CONFLICTS: &str = "conflicts";

/// The question asked before messages are translated again.
const AGAIN: &str = "again";

/// The id of the button that asks it.
const ASK_AGAIN: &str = "ask-again";

/// The id of the button that selects every message shown, which is there
/// whatever is selected.
const PICK_ALL: &str = "pick-all";

/// The question, which gives the focus back to the button that asked it.
fn asking_again() -> Dialog {
    let name = Name::By("again-title".to_owned());
    Dialog::new(AGAIN, name, Plan::new(PICK_ALL).or(ASK_AGAIN)).help("again-what")
}

/// What came of the last thing done with the messages selected.
#[derive(Debug, Clone)]
enum Acted {
    /// It was done, with each of them or not.
    Did(Act, Sum),
    /// So many are queued to be translated again.
    Queued(usize),
    /// None of so many is one to translate again.
    None(usize),
    /// Nothing came of it.
    Failed(Trouble),
}

/// The states of the language's workflow.
struct States {
    /// Every one, in their order.
    all: Vec<String>,
    /// Those in which an engine's translation may take the place of the one
    /// there.
    again: Vec<String>,
}

/// What the list is drawn from.
#[derive(Clone, Copy)]
struct Look {
    page: Page,
    locale: StoredValue<String>,
    states: StoredValue<States>,
    narrowed: RwSignal<Narrowed>,
    most: RwSignal<usize>,
    /// The messages looked for.
    found: Memo<Vec<Listed>>,
    may: May,
    /// The one the keyboard is at: the one of them a tab leads to.
    current: RwSignal<usize>,
    picked: RwSignal<Picked>,
    /// Whether something is being done with those selected, and what came of
    /// the last.
    acting: RwSignal<bool>,
    acted: RwSignal<Option<Acted>>,
    /// What somebody is asked whether to translate again: what is sent is what
    /// they were told of.
    again: RwSignal<Again>,
}

impl Look {
    /// The list narrowed otherwise, which its address then says.
    fn narrow(self, change: impl FnOnce(&mut Narrowed)) {
        self.narrowed.update(change);
        self.most.set(MOST);
        self.current.set(0);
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

    /// How many messages are drawn.
    fn shown(self) -> usize {
        let found = self.found.read_untracked().len();
        found.min(self.most.get_untracked())
    }

    /// Whether anything may be done with many messages at once.
    fn picks(self) -> bool {
        self.may.approve || self.may.review || self.translates()
    }

    /// Whether they may have many translated again: where an engine is asked.
    fn translates(self) -> bool {
        self.may.translate && !self.states.with_value(|states| states.again.is_empty())
    }

    /// Asks whether the messages selected are to be translated again, by how
    /// many the engines are asked for.
    fn ask_again(self) {
        if self.acting.get_untracked() {
            return;
        }
        let again = match &self.page.read.read_untracked().queue {
            Some(Ok(queue)) => {
                let picked = self.picked.read_untracked();
                self.states
                    .with_value(|states| picked.again(queue, &states.again))
            }
            _ => Again::default(),
        };
        if again.messages.is_empty() {
            self.acted.set(Some(Acted::None(again.kept)));
            return;
        }
        self.acted.set(None);
        self.again.set(again);
        browser::question(AGAIN, &asking_again());
    }

    /// Has those it was asked of translated again, by a job.
    fn translate_again(self) {
        browser::answered(AGAIN);
        let messages = self.again.get_untracked().messages;
        if messages.is_empty() || self.acting.get_untracked() {
            return;
        }
        self.acting.set(true);
        let locale = self.locale.get_value();
        spawn_local(async move {
            let answer = ask::ask(&Request::again(&locale, &messages)).await;
            let came = answer.and_then(|answer| answer.done());
            if self.acting.try_set(false).is_some() {
                return;
            }
            self.acted.set(Some(match came {
                Ok(()) => {
                    self.picked.update(|picked| picked.asked(&messages));
                    Acted::Queued(messages.len())
                }
                Err(why) => Acted::Failed(why),
            }));
            browser::unlost(Plan::new(PICK_ALL));
        });
    }

    /// The messages from `from` to `to`, whichever comes first, selected.
    fn pick(self, from: usize, to: usize) {
        let (first, last) = (from.min(to), from.max(to));
        let found = self.found.read_untracked();
        self.picked.update(|picked| {
            let between = found.iter().take(last.saturating_add(1)).skip(first);
            between.for_each(|listed| picked.add(listed));
        });
    }

    /// The message at `at` selected, or no more.
    fn turn(self, at: usize) {
        if let Some(listed) = self.found.read_untracked().get(at) {
            self.picked.update(|picked| picked.turn(listed));
        }
    }

    /// `act` done with every message selected, and the list read again.
    fn act(self, act: Act) {
        let messages = self.picked.read_untracked().messages();
        if messages.is_empty() || self.acting.get_untracked() {
            return;
        }
        self.acting.set(true);
        self.acted.set(None);
        let locale = self.locale.get_value();
        spawn_local(async move {
            let answer = ask::ask(&Request::bulk(&locale, act, &messages)).await;
            let came = answer.and_then(|answer| answer.read::<Done>());
            self.page.reread(locale).await;
            if self.acting.try_get_untracked().is_none() {
                return;
            }
            let came = came.map(|done| {
                let sum = self.picked.try_update(|picked| {
                    let sum = picked.came(&done);
                    if let Some(Ok(queue)) = &self.page.read.read_untracked().queue {
                        picked.read(queue);
                    }
                    sum
                });
                Acted::Did(act, sum.unwrap_or(Sum { done: 0, left: 0 }))
            });
            self.acted.set(Some(came.unwrap_or_else(Acted::Failed)));
            self.acting.set(false);
            browser::unlost(Plan::new(PICK_ALL));
        });
    }

    /// What a key does in the list: the arrows walk it, a space selects, and
    /// enter in the field opens the first.
    fn pressed(self, event: &KeyboardEvent) {
        if event.is_composing() || event.alt_key() || event.ctrl_key() || event.meta_key() {
            return;
        }
        let focused = browser::focused();
        let at = |start| focused.as_deref()?.strip_prefix(start)?.parse().ok();
        let (row, pick): (Option<usize>, Option<usize>) = (at(ROW), at(PICK));
        let at = row.or(pick);
        let step = match event.key().as_str() {
            "ArrowDown" => Step::Next,
            "ArrowUp" => Step::Previous,
            " " if self.picks() => {
                if let Some(row) = row {
                    event.prevent_default();
                    self.turn(row);
                }
                return;
            }
            "Enter" if focused.as_deref() == Some(FIND) => {
                let first = self.found.read_untracked().first().cloned();
                if let Some(first) = first {
                    event.prevent_default();
                    self.page.go(untrack(|| self.to(&first)));
                }
                return;
            }
            _ => return,
        };
        // Beside the list are fields and buttons of their own.
        if at.is_none() && focused.as_deref() != Some(FIND) {
            return;
        }
        event.prevent_default();
        match stepped(self.shown(), at, step) {
            Some(to) => {
                if let Some(at) = at.filter(|_| event.shift_key() && self.picks()) {
                    self.pick(at, to);
                }
                browser::focus_now(&format!("{ROW}{to}"));
            }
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
    let again = project.language(&locale).map(|of| of.again.clone());
    let narrowed = RwSignal::new(narrowed);
    let look = Look {
        page,
        locale: StoredValue::new(locale.clone()),
        states: StoredValue::new(States {
            all: states.unwrap_or_default(),
            again: again.unwrap_or_default(),
        }),
        narrowed,
        most: RwSignal::new(MOST),
        found: Memo::new(move |_| match &page.read.read().queue {
            Some(Ok(queue)) => queue.narrowed(&narrowed.read()),
            _ => Vec::new(),
        }),
        may: page.may(&locale),
        current: RwSignal::new(0),
        picked: RwSignal::new(Picked::default()),
        acting: RwSignal::new(false),
        acted: RwSignal::new(None),
        again: RwSignal::new(Again::default()),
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
    let settled = RwSignal::new(None);
    // Somebody who comes back from a message goes on where it was, however
    // far down, unless they are elsewhere by now.
    let back = look.page.last.get_untracked().and_then(|(path, key)| {
        let read = look.page.read.read_untracked();
        let queue = read.queue.as_ref()?.as_ref().ok()?;
        queue.back(&path, &key, &look.narrowed.read_untracked())
    });
    look.most.set(drawn(back, MOST));
    look.current.set(back.unwrap_or_default());
    look.page
        .arrival
        .focus(back.map_or_else(|| FIND.to_owned(), |at| format!("{ROW}{at}")));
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
        <p class="settled" role="status">{move || settled.get().map(|(side, waits)| words::settled(side, waits))}</p>
        {held_back(look, settled)}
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
                <For each=rows key=drawn_by let((at, listed))>
                    {row(look, at, &listed, source.clone(), target.clone())}
                </For>
            </ul>
        </div>
        <Show when=move || { look.found.read().len() > look.most.get() }>
            <button type="button" on:click=move |_| look.most.update(|most| *most += MOST)>
                "Show more"
            </button>
        </Show>
        {look.picks().then(|| picking(look))}
        {look.translates().then(|| question(look))}
    }
}

/// What a row is drawn by: all it shows, and not the version, or one saved
/// would be drawn anew as the list is read again, and lose the focus.
fn drawn_by((at, listed): &(usize, Listed)) -> (usize, Listed) {
    let version = String::new();
    let listed = listed.clone();
    (*at, Listed { version, ..listed })
}

/// What to do with the messages somebody selected, and what came of it.
fn picking(look: Look) -> impl IntoView {
    let count = Memo::new(move |_| look.picked.read().count());
    let selected =
        move || words::picked(count.get(), look.picked.read().unseen(&look.found.read()));
    let still = move || look.acting.get().to_string();
    let button = move |act: Act, name: &'static str| {
        view! {
            <button type="button" aria-disabled=still on:click=move |_| look.act(act)>
                {name}
            </button>
        }
    };
    let all = move |_| look.pick(0, look.shown().saturating_sub(1));
    let came = move || match &*look.acted.read() {
        None => ().into_any(),
        Some(Acted::Failed(why)) => troubled(why).into_any(),
        Some(Acted::Did(act, sum)) => {
            view! { <p role="status">{words::came(*act, *sum)}</p> }.into_any()
        }
        Some(Acted::None(kept)) => {
            view! { <p role="status">{words::unasked(*kept)}</p> }.into_any()
        }
        Some(Acted::Queued(count)) => view! {
            <p role="status">{words::queued(*count)}</p>
            <p>
                <button
                    type="button"
                    on:click=move |_| look.page.look(&look.locale.get_value())
                >
                    "Read the list again"
                </button>
            </p>
        }
        .into_any(),
    };
    view! {
        <div class="picking" role="group" aria-label="With the messages selected">
            {came}
            <div class="actions">
                <Show
                    when=move || { count.get() > 0 }
                    fallback=move || {
                        view! {
                            <span class="hint">
                                "Space selects the message you are at, Shift with an arrow more."
                            </span>
                        }
                    }
                >
                    <span role="status">{selected}</span>
                    {look.may.approve.then(|| button(Act::Approve, "Approve"))}
                    {look.may.review.then(|| button(Act::Outdated, "Mark outdated"))}
                    {look
                        .translates()
                        .then(|| {
                            view! {
                                <button
                                    type="button"
                                    id=ASK_AGAIN
                                    aria-disabled=still
                                    aria-haspopup="dialog"
                                    on:click=move |_| look.ask_again()
                                >
                                    "Translate again…"
                                </button>
                            }
                        })}
                    <button
                        type="button"
                        on:click=move |_| look.picked.set(Picked::default())
                    >
                        "Select none"
                    </button>
                </Show>
                <button type="button" id=PICK_ALL on:click=all>
                    "Select all shown"
                </button>
            </div>
        </div>
    }
}

/// The question asked once before messages are translated again: engines are
/// paid, so it says of how many, and the focus starts where nothing is sent.
fn question(look: Look) -> impl IntoView {
    let count = move || look.again.read().messages.len();
    let kept = move || {
        let kept = words::unasked(look.again.read().kept);
        kept.map(|kept| view! { <p class="hint">{kept}</p> })
    };
    view! {
        <dialog id=AGAIN on:close=move |_| browser::back(&asking_again())>
            <h2 id="again-title">{move || words::again(count())}</h2>
            <div id="again-what">
                <p>
                    "The project's engines are asked for each of them, which may cost money. What \
                     passes the checks takes the place of the translation there now."
                </p>
                {kept}
            </div>
            <div class="actions">
                <button type="button" on:click=move |_| browser::answered(AGAIN)>
                    "Not now"
                </button>
                <button type="button" class="main" on:click=move |_| look.translate_again()>
                    "Translate again"
                </button>
            </div>
        </dialog>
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
        .with_value(|states| queue.counts(&states.all, &narrowed));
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
    let of = |state| {
        look.states
            .with_value(|states| words::tone(state, &states.all))
    };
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
    let has = move || to.with_value(|listed| look.picked.read().has(listed));
    // Shift with a click selects from the one the keyboard is at.
    let pick = move |event: leptos::ev::MouseEvent| {
        if event.shift_key() && !untrack(has) {
            look.pick(look.current.get_untracked(), at);
        } else {
            look.turn(at);
        }
        look.current.set(at);
    };
    let pick = look.picks().then(|| {
        view! {
            <input
                id=format!("{PICK}{at}")
                type="checkbox"
                tabindex="-1"
                aria-label=format!("Select {}", listed.source)
                prop:checked=has
                on:click=pick
            />
        }
    });
    let why = move || {
        let why = to.with_value(|listed| look.picked.read().why(listed).map(str::to_owned));
        why.map(|why| view! { <p class="why">{why}</p> })
    };
    let count = move || look.found.read().len().min(look.most.get());
    let tab = move || {
        let current = look.current.get().min(count().saturating_sub(1));
        if current == at { "0" } else { "-1" }
    };
    let tone = tone(look, Some(&listed.state));
    view! {
        <li class:picked=has>
            {pick}
            <a
                id=format!("{ROW}{at}")
                class="row"
                tabindex=tab
                on:focus=move |_| look.current.set(at)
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
            {why}
        </li>
    }
}

/// What holds messages of the language back: keys in conflict, which whoever
/// may settles here, and records that do not read. `settled` is told which side
/// of a message they took.
fn held_back(look: Look, settled: RwSignal<Option<Took>>) -> impl IntoView {
    // Drawn anew only where they are others: a list read again leaves whoever
    // is settling one where they are.
    let notes = Memo::new(move |_| match &look.page.read.read().queue {
        Some(Ok(queue)) => (queue.unkept.clone(), queue.conflicts.clone()),
        _ => (Vec::new(), Vec::new()),
    });
    move || notes.with(|(unkept, conflicts)| held(look, settled, unkept, conflicts))
}

/// As [`held_back`] says of `unkept` and `conflicts`.
fn held(
    look: Look,
    settled: RwSignal<Option<Took>>,
    unkept: &[Noted],
    conflicts: &[Noted],
) -> AnyView {
    let page = look.page;
    let settles = look.may.review && !conflicts.is_empty();
    let conflicts = if settles {
        let locale = look.locale.get_value();
        let then = move |side| {
            settled.set(side);
            browser::focus(CONFLICTS.to_owned());
            let locale = look.locale.get_value();
            spawn_local(async move {
                look.page.reread(locale).await;
                // They are drawn anew, and go with the last of them.
                browser::unlost(Plan::new(FIND).or(CONFLICTS));
            });
        };
        view! {
            <details
                class="note warn"
                open=page.unfolded(CONFLICTS)
                on:toggle=page.folds(CONFLICTS)
            >
                <summary id=CONFLICTS on:click=page.clicks(CONFLICTS)>
                    {conflicts.len()}
                    " in conflict: changed in two places, and held back until you settle each."
                </summary>
                {settling(page, locale, None, then)}
            </details>
        }
        .into_any()
    } else {
        noted(
            conflicts,
            "in conflict: changed in two places, and held back until that is settled. Tell \
             whoever looks after the project.",
        )
        .into_any()
    };
    view! {
        {conflicts}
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
