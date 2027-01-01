//! The access keys of whoever is signed in: those they made for a coding
//! assistant, a form that makes one, and the question before one is revoked.
//!
//! The key itself is held by this page alone, from the answer that made it
//! until its maker is done with it or leaves: it is in no address, no storage
//! and nothing that is said to the console.

use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use lunarlight_client::Newest;
use lunarlight_parts::{Dialog, Name, Plan};
use reef_editor::access::{Form, Key, Keyless, Made, Opens};
use reef_editor::api::{Request, Trouble, Who};
use reef_editor::invites::choose;
use reef_editor::words;

use super::frame::{tick, troubled, waiting, when};
use super::{Came, ask, browser};

/// The id of the page's own name, which has the focus as it opens.
const TITLE: &str = "keys-title";

/// The id of the field that says what a key is called.
const NAME: &str = "key-name";

/// The id of the field that shows one just made.
const SECRET: &str = "key-secret";

/// The question asked before a key is revoked.
const REVOKING: &str = "key-revoking";

/// What the id of each button that asks it starts with, before its key's.
const REVOKE: &str = "key-revoke-";

/// The id of the list, which has the focus once one of it was revoked.
const LIST: &str = "keys-list";

/// The question of `key`. It gives the focus back to the button that asked it,
/// or to the list where that was drawn anew without it.
fn revoking(key: &Key) -> Dialog {
    let name = Name::By("key-revoking-title".to_owned());
    let back = Plan::new(LIST).or(&format!("{REVOKE}{}", key.id));
    Dialog::new(REVOKING, name, back).help("key-revoking-what")
}

/// What the page is drawn from.
#[derive(Clone, Copy)]
struct Keeping {
    opens: StoredValue<Opens>,
    came: RwSignal<Came<Vec<Key>>>,
    /// The readings of them, the last of which alone is shown.
    reading: StoredValue<Newest>,
    form: RwSignal<Form>,
    /// The one just made, which is shown.
    made: RwSignal<Option<Made>>,
    /// Whether one is being made or revoked.
    busy: RwSignal<bool>,
    /// Why the last was not made, and why the last was not revoked.
    unmade: RwSignal<Option<Trouble>>,
    unrevoked: RwSignal<Option<Trouble>>,
    /// The one somebody is asked about.
    asked: RwSignal<Option<Key>>,
    /// What was done last, for whoever does not see it.
    said: RwSignal<String>,
}

/// The page of `who`: their keys, or why they have none.
pub fn keys(who: &Who) -> AnyView {
    browser::title("Access keys");
    browser::focus(TITLE.to_owned());
    let within = match Keyless::or(who) {
        Ok(opens) => keeping(opens).into_any(),
        Err(why) => {
            let said = words::keyless(why).map(|line| view! { <p>{line}</p> });
            view! {
                <div class="note" role="status">
                    {said.collect_view()}
                </div>
            }
            .into_any()
        }
    };
    view! {
        <h1 id=TITLE tabindex="-1">
            "Access keys"
        </h1>
        {within}
    }
    .into_any()
}

impl Keeping {
    /// Reads the keys, and shows those read before until they came.
    fn read(self) {
        let asked = async { ask::ask(&Request::keys()).await };
        let asked = self.reading.try_with_value(|reading| reading.ask(asked));
        // Nothing holds them where somebody went on.
        let Some(asked) = asked else {
            return;
        };
        spawn_local(async move {
            if let Some(answer) = asked.await {
                let came = answer.and_then(|answer| answer.read());
                let _ = self.came.try_set(Some(came));
            }
        });
    }

    /// Makes the key the form asks for.
    fn make(self) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.unmade.set(None);
        self.said.set(String::new());
        let request = Request::key(&self.form.read_untracked().wanted());
        spawn_local(async move {
            let answer = ask::ask(&request).await;
            let came = answer.and_then(|answer| answer.read::<Made>());
            if self.busy.try_set(false).is_some() {
                return;
            }
            match came {
                Ok(made) => {
                    self.form.set(self.opens.with_value(Form::new));
                    self.said.set(words::keyed(&made.key.name));
                    self.made.set(Some(made));
                    browser::select(SECRET);
                }
                Err(why) => self.unmade.set(Some(why)),
            }
            // Also of one that was not answered: it may have been made.
            self.read();
        });
    }

    /// Asks whether `key` is to be revoked.
    fn ask(self, key: Key) {
        let dialog = revoking(&key);
        self.asked.set(Some(key));
        browser::question(REVOKING, &dialog);
    }

    /// Revokes the one that was asked about.
    fn revoke(self) {
        browser::answered(REVOKING);
        let Some(key) = self.asked.get_untracked() else {
            return;
        };
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.unrevoked.set(None);
        self.said.set(String::new());
        spawn_local(async move {
            let answer = ask::ask(&Request::drop_key(&key.id)).await;
            let came = answer.and_then(|answer| answer.done());
            if self.busy.try_set(false).is_some() {
                return;
            }
            match came {
                Ok(()) => {
                    let its = |made: &Made| made.key.id == key.id;
                    if self
                        .made
                        .with_untracked(|made| made.as_ref().is_some_and(its))
                    {
                        // It is one to give to nobody.
                        self.made.set(None);
                    }
                    self.said.set(words::unkeyed(&key.name));
                }
                Err(why) => self.unrevoked.set(Some(why)),
            }
            // The list is drawn anew, and the focus would go with its button.
            browser::focus(LIST.to_owned());
            self.read();
        });
    }

    /// Copies the key, or selects it where the browser does not let the page.
    fn copy(self) {
        let Some(secret) = self
            .made
            .with_untracked(|made| made.as_ref().map(|made| made.secret.clone()))
        else {
            return;
        };
        self.said.set(String::new());
        let copied = browser::copy(secret.expose(), SECRET);
        spawn_local(async move {
            let said = if copied.await {
                "The key is copied."
            } else {
                "The browser did not copy it. The key is selected: copy it with Ctrl or Command \
                 and C."
            };
            let _ = self.said.try_set(said.to_owned());
        });
    }

    /// The key gone from the page, and the form in its place.
    fn done(self) {
        self.made.set(None);
        self.said.set(String::new());
        browser::focus(NAME.to_owned());
    }
}

/// The page of somebody who may make a key.
fn keeping(opens: Opens) -> impl IntoView {
    let form = Form::new(&opens);
    let address = opens.address.clone();
    let keeping = Keeping {
        opens: StoredValue::new(opens),
        came: RwSignal::new(None),
        reading: StoredValue::new(Newest::new()),
        form: RwSignal::new(form),
        made: RwSignal::new(None),
        busy: RwSignal::new(false),
        unmade: RwSignal::new(None),
        unrevoked: RwSignal::new(None),
        asked: RwSignal::new(None),
        said: RwSignal::new(String::new()),
    };
    keeping.read();
    let shown = Memo::new(move |_| keeping.made.read().is_some());
    view! {
        <p class="hint">
            "A key lets your coding assistant work on this project's texts in your name, and never \
             do more than you may. It does not sign anybody in to this editor."
        </p>
        <p class="hint">
            "Give the assistant the address " <code dir="ltr">{address}</code>
            " as an MCP server over HTTP, and the key as its bearer token: the header "
            <code dir="ltr">"Authorization: Bearer "</code> "and then the key."
        </p>
        <p class="said" role="status">{keeping.said}</p>
        {move || {
            if shown.get() {
                secret(keeping).into_any()
            } else {
                form_of(keeping).into_any()
            }
        }}
        {list(keeping)}
        {question(keeping)}
    }
}

/// The key just made.
fn secret(keeping: Keeping) -> impl IntoView {
    let made = keeping.made.get_untracked();
    made.map(|made| {
        let secret = made.secret;
        view! {
            <section class="card" aria-labelledby="key-made-title">
                <h2 id="key-made-title" dir="auto">
                    {made.key.name}
                </h2>
                <div class="field">
                    <label for=SECRET>"Access key"</label>
                    // A browser keeps what is in a field, to put it back in a
                    // page it opens again, unless the field says not to.
                    <input
                        id=SECRET
                        type="text"
                        class="link"
                        readonly
                        autocomplete="off"
                        spellcheck="false"
                        dir="ltr"
                        aria-describedby="key-made-hint"
                        prop:value=secret.expose().clone()
                        on:focus=move |_| browser::select_now(SECRET)
                    />
                    <p id="key-made-hint">
                        "This key is shown only now, and not again. Put it where your assistant \
                         keeps its secrets, and in no file you commit: whoever has it may do what \
                         it does."
                    </p>
                </div>
                <div class="actions">
                    <button type="button" class="main" on:click=move |_| keeping.copy()>
                        "Copy the key"
                    </button>
                    <button type="button" on:click=move |_| keeping.done()>
                        "Done"
                    </button>
                </div>
            </section>
        }
    })
}

/// The form a key is made with.
fn form_of(keeping: Keeping) -> impl IntoView {
    let form = keeping.form;
    let (most, choices) = keeping.opens.with_value(|opens| {
        let choices: Vec<String> = opens.choices().cloned().collect();
        (opens.most, choices)
    });
    let send = move |event: SubmitEvent| {
        event.prevent_default();
        keeping.make();
    };
    let boxes = choices.iter().map(|one| {
        let (has, to) = (one.clone(), one.clone());
        tick(
            words::lets(one),
            move || form.read().uses.contains(&has),
            move |is| form.update(|form| choose(&mut form.uses, &to, is)),
        )
    });
    let boxes = (!choices.is_empty()).then(|| {
        view! {
            <fieldset>
                <legend>"What else it may do"</legend>
                {boxes.collect_view()}
            </fieldset>
        }
    });
    view! {
        // What is wrong with it the server says, and not the browser.
        <form class="card" novalidate aria-labelledby="key-making-title" on:submit=send>
            <h2 id="key-making-title">"Make a key"</h2>
            <p class="hint">"Every key may find, show and check texts."</p>
            <div class="field">
                <label for=NAME>"Name"</label>
                <input
                    id=NAME
                    type="text"
                    autocomplete="off"
                    aria-describedby="key-name-hint"
                    prop:value=move || form.read().name.clone()
                    on:input=move |event| {
                        form.update(|form| form.name = event_target_value(&event));
                    }
                />
                <p id="key-name-hint" class="hint">
                    "Where you use it, such as your laptop, so that you know which one to revoke."
                </p>
            </div>
            {boxes}
            <div class="field">
                <label for="key-days">"Days it lasts"</label>
                <input
                    id="key-days"
                    class="days"
                    type="number"
                    min="1"
                    max=most
                    autocomplete="off"
                    aria-describedby="key-days-hint"
                    prop:value=move || form.read().days.clone()
                    on:input=move |event| {
                        form.update(|form| form.days = event_target_value(&event));
                    }
                />
                <p id="key-days-hint" class="hint">{format!("From 1 to {most}.")}</p>
            </div>
            {move || keeping.unmade.get().map(|why| troubled(&why))}
            <button
                type="submit"
                class="main"
                aria-disabled=move || keeping.busy.get().to_string()
            >
                "Make the key"
            </button>
        </form>
    }
}

/// The keys there are, the latest first.
fn list(keeping: Keeping) -> impl IntoView {
    view! {
        <section class="grants" aria-labelledby=LIST>
            <h2 id=LIST tabindex="-1">
                "Your keys"
            </h2>
            {move || keeping.unrevoked.get().map(|why| troubled(&why))}
            {move || match &*keeping.came.read() {
                None => waiting().into_any(),
                Some(Err(why)) => troubled(why).into_any(),
                Some(Ok(keys)) if keys.is_empty() => {
                    view! { <p class="quiet">"You have no keys."</p> }.into_any()
                }
                Some(Ok(keys)) => {
                    let rows = keys.iter().map(|key| row(keeping, key));
                    view! { <ul class="rows">{rows.collect_view()}</ul> }.into_any()
                }
            }}
        </section>
    }
}

fn row(keeping: Keeping, key: &Key) -> impl IntoView + use<> {
    let time = |seconds| when(&browser::written(seconds));
    let used = key.used.map_or_else(
        || view! { "Never used." }.into_any(),
        |used| view! { "Last used " {time(used)} "." }.into_any(),
    );
    let tone = if key.stands { "done" } else { "todo" };
    let asked = key.clone();
    view! {
        <li class="grant">
            <div>
                <h3 dir="auto">{key.name.clone()}</h3>
                <p>{words::uses(&key.uses)}</p>
                <p class="hint">
                    "Made " {time(key.created)} ". Until " {time(key.expires)} ". " {used}
                </p>
                {words::lapsed(key).map(|why| view! { <p class="hint">{why}</p> })}
            </div>
            <p>
                <span class=format!("dot {tone}")></span>
                {words::opens(key)}
            </p>
            <button
                type="button"
                id=format!("{REVOKE}{}", key.id)
                aria-label=format!("Revoke the key {}", key.name)
                on:click=move |_| keeping.ask(asked.clone())
            >
                "Revoke"
            </button>
        </li>
    }
}

/// The question asked once before a key is revoked.
fn question(keeping: Keeping) -> impl IntoView {
    let name = move || {
        let asked = keeping.asked.read();
        asked.as_ref().map(|key| key.name.clone())
    };
    let closed = move |_| {
        if let Some(key) = keeping.asked.read_untracked().as_ref() {
            browser::back(&revoking(key));
        }
    };
    view! {
        <dialog id=REVOKING on:close=closed>
            <h2 id="key-revoking-title">"Revoke the key " {name} "?"</h2>
            <p id="key-revoking-what">
                "An assistant that uses it can do nothing here from then on. What it did stays. \
                 This cannot be undone, and you can make another key."
            </p>
            <div class="actions">
                <button type="button" on:click=move |_| browser::answered(REVOKING)>
                    "Keep it"
                </button>
                <button type="button" class="bad" on:click=move |_| keeping.revoke()>
                    "Revoke it"
                </button>
            </div>
        </dialog>
    }
}
