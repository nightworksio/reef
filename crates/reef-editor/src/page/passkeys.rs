//! The passkeys of whoever is signed in: those they added, a form that adds one,
//! and the question before one is removed. And the button that signs in by one.

use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use lunarlight_client::Newest;
use lunarlight_parts::{Dialog, Name, Plan};
use reef_editor::api::{Request, Trouble, Who};
use reef_editor::passkeys::{Declined, Passkey, Without, unadded, unopened};
use reef_editor::words;

use super::frame::{troubled, waiting, when};
use super::{Came, ask, browser};

/// The id of the page's own name, which has the focus as it opens.
const TITLE: &str = "passkeys-title";

/// The id of the field that says what a passkey is called.
const NAME: &str = "passkey-name";

/// The question asked before a passkey is removed.
const REMOVING: &str = "passkey-removing";

/// What the id of each button that asks it starts with, before its passkey's.
const REMOVE: &str = "passkey-remove-";

/// The id of the list, which has the focus once one of it was removed.
const LIST: &str = "passkeys-list";

/// The question of `passkey`. It gives the focus back to the button that asked
/// it, or to the list where that was drawn anew without it.
fn removing(passkey: &Passkey) -> Dialog {
    let name = Name::By("passkey-removing-title".to_owned());
    let back = Plan::new(LIST).or(&format!("{REMOVE}{}", passkey.id));
    Dialog::new(REMOVING, name, back).help("passkey-removing-what")
}

/// What the page is drawn from.
#[derive(Clone, Copy)]
struct Keeping {
    came: RwSignal<Came<Vec<Passkey>>>,
    /// The readings of them, the last of which alone is shown.
    reading: StoredValue<Newest>,
    name: RwSignal<String>,
    /// Whether one is being added or removed.
    busy: RwSignal<bool>,
    /// Why the last was not added, and why the last was not removed.
    unadded: RwSignal<Option<Trouble>>,
    unremoved: RwSignal<Option<Trouble>>,
    /// The one somebody is asked about.
    asked: RwSignal<Option<Passkey>>,
    /// What was done last, for whoever does not see it.
    said: RwSignal<String>,
}

/// The page of `who`: their passkeys, or why they have none.
pub fn passkeys(who: &Who) -> AnyView {
    browser::title("Passkeys");
    browser::focus(TITLE.to_owned());
    let within = match Without::of(who) {
        None => keeping().into_any(),
        Some(why) => {
            let said = words::passkeyless(why).map(|line| view! { <p>{line}</p> });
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
            "Passkeys"
        </h1>
        {within}
    }
    .into_any()
}

/// A passkey called `name` made by the browser, and kept by the server.
async fn made(name: &str) -> Result<Passkey, Trouble> {
    let asked = ask::ask(&Request::add_passkey(name)).await?;
    let made = browser::make_passkey(&asked.read()?).await;
    let made = made.map_err(Declined::trouble)?;
    let kept = ask::ask(&Request::keep_passkey(name, &made)).await?;
    kept.read()
}

impl Keeping {
    /// Reads the passkeys, and shows those read before until they came.
    fn read(self) {
        let asked = async { ask::ask(&Request::passkeys()).await };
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

    /// Adds a passkey as the form calls it.
    fn add(self) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.unadded.set(None);
        self.said.set(String::new());
        let name = self.name.get_untracked();
        spawn_local(async move {
            let came = made(&name).await;
            if self.busy.try_set(false).is_some() {
                return;
            }
            match came {
                Ok(passkey) => {
                    self.name.set(String::new());
                    self.said.set(words::passkeyed(&passkey.name));
                }
                Err(why) => self.unadded.set(Some(unadded(why))),
            }
            // Also where nothing answered: it may have been kept.
            self.read();
        });
    }

    /// Asks whether `passkey` is to be removed.
    fn ask(self, passkey: Passkey) {
        let dialog = removing(&passkey);
        self.asked.set(Some(passkey));
        browser::question(REMOVING, &dialog);
    }

    /// Removes the one that was asked about.
    fn remove(self) {
        browser::answered(REMOVING);
        let Some(passkey) = self.asked.get_untracked() else {
            return;
        };
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.unremoved.set(None);
        self.said.set(String::new());
        spawn_local(async move {
            let answer = ask::ask(&Request::drop_passkey(&passkey.id)).await;
            let came = answer.and_then(|answer| answer.done());
            if self.busy.try_set(false).is_some() {
                return;
            }
            match came {
                Ok(()) => self.said.set(words::unpasskeyed(&passkey.name)),
                Err(why) => self.unremoved.set(Some(why)),
            }
            // The list is drawn anew, and the focus would go with its button.
            browser::focus(LIST.to_owned());
            self.read();
        });
    }
}

/// The page of somebody who may add a passkey.
fn keeping() -> impl IntoView {
    let keeping = Keeping {
        came: RwSignal::new(None),
        reading: StoredValue::new(Newest::new()),
        name: RwSignal::new(String::new()),
        busy: RwSignal::new(false),
        unadded: RwSignal::new(None),
        unremoved: RwSignal::new(None),
        asked: RwSignal::new(None),
        said: RwSignal::new(String::new()),
    };
    keeping.read();
    view! {
        <p class="hint">
            "With a passkey you sign in here by what unlocks your device: a fingerprint, your face \
             or its code. Nothing is mailed, and there is nothing to remember."
        </p>
        <p class="said" role="status">{keeping.said}</p>
        {form(keeping)}
        {list(keeping)}
        {question(keeping)}
    }
}

/// The form a passkey is added with.
fn form(keeping: Keeping) -> impl IntoView {
    let send = move |event: SubmitEvent| {
        event.prevent_default();
        keeping.add();
    };
    view! {
        // What is wrong with it the server says, and not the browser.
        <form class="card" novalidate aria-labelledby="passkey-adding-title" on:submit=send>
            <h2 id="passkey-adding-title">"Add a passkey"</h2>
            <div class="field">
                <label for=NAME>"Name"</label>
                <input
                    id=NAME
                    type="text"
                    autocomplete="off"
                    aria-describedby="passkey-name-hint"
                    prop:value=keeping.name
                    on:input=move |event| keeping.name.set(event_target_value(&event))
                />
                <p id="passkey-name-hint" class="hint">
                    "What holds it, such as your laptop, so that you know which one to remove."
                </p>
            </div>
            {move || keeping.unadded.get().map(|why| troubled(&why))}
            <button
                type="submit"
                class="main"
                aria-disabled=move || keeping.busy.get().to_string()
            >
                "Add a passkey"
            </button>
        </form>
    }
}

/// The passkeys there are, the latest first.
fn list(keeping: Keeping) -> impl IntoView {
    view! {
        <section class="grants" aria-labelledby=LIST>
            <h2 id=LIST tabindex="-1">
                "Your passkeys"
            </h2>
            {move || keeping.unremoved.get().map(|why| troubled(&why))}
            {move || match &*keeping.came.read() {
                None => waiting().into_any(),
                Some(Err(why)) => troubled(why).into_any(),
                Some(Ok(passkeys)) if passkeys.is_empty() => {
                    view! { <p class="quiet">"You have no passkeys."</p> }.into_any()
                }
                Some(Ok(passkeys)) => {
                    let rows = passkeys.iter().map(|passkey| row(keeping, passkey));
                    view! { <ul class="rows">{rows.collect_view()}</ul> }.into_any()
                }
            }}
        </section>
    }
}

fn row(keeping: Keeping, passkey: &Passkey) -> impl IntoView + use<> {
    let time = |seconds| when(&browser::written(seconds));
    let used = passkey.used.map_or_else(
        || view! { "Never used." }.into_any(),
        |used| view! { "Last used " {time(used)} "." }.into_any(),
    );
    let asked = passkey.clone();
    view! {
        <li class="grant">
            <div>
                <h3 dir="auto">{passkey.name.clone()}</h3>
                <p>{words::synced(passkey)}</p>
                <p class="hint">"Added " {time(passkey.added)} ". " {used}</p>
            </div>
            <button
                type="button"
                id=format!("{REMOVE}{}", passkey.id)
                aria-label=format!("Remove the passkey {}", passkey.name)
                on:click=move |_| keeping.ask(asked.clone())
            >
                "Remove"
            </button>
        </li>
    }
}

/// The question asked once before a passkey is removed.
fn question(keeping: Keeping) -> impl IntoView {
    let name = move || {
        let asked = keeping.asked.read();
        asked.as_ref().map(|passkey| passkey.name.clone())
    };
    let closed = move |_| {
        if let Some(passkey) = keeping.asked.read_untracked().as_ref() {
            browser::back(&removing(passkey));
        }
    };
    view! {
        <dialog id=REMOVING on:close=closed>
            <h2 id="passkey-removing-title">"Remove the passkey " {name} "?"</h2>
            <p id="passkey-removing-what">
                "It signs nobody in from then on, and wherever you signed in by a passkey you are \
                 signed out. Access keys you made there stop working. Your device still shows it until you remove it there too."
            </p>
            <div class="actions">
                <button type="button" on:click=move |_| browser::answered(REMOVING)>
                    "Keep it"
                </button>
                <button type="button" class="bad" on:click=move |_| keeping.remove()>
                    "Remove it"
                </button>
            </div>
        </dialog>
    }
}

/// Whoever the passkey is of that the browser answers with, signed in.
async fn opened() -> Result<(), Trouble> {
    let asked = ask::ask(&Request::passkey()).await?;
    let answered = browser::use_passkey(&asked.read()?).await;
    let answered = answered.map_err(Declined::trouble)?;
    let opened = ask::ask(&Request::open_passkey(&answered)).await?;
    opened.done().map_err(unopened)
}

/// The button that signs in by a passkey.
pub fn sign_in() -> impl IntoView {
    let busy = RwSignal::new(false);
    let refused = RwSignal::new(None::<Trouble>);
    let open = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        refused.set(None);
        spawn_local(async move {
            match opened().await {
                Ok(()) => browser::leave("/"),
                Err(why) => {
                    let _ = busy.try_set(false);
                    let _ = refused.try_set(Some(why));
                }
            }
        });
    };
    view! {
        <button
            type="button"
            class="provider"
            aria-disabled=move || busy.get().to_string()
            on:click=open
        >
            "Sign in with a passkey"
        </button>
        {move || refused.get().map(|why| troubled(&why))}
    }
}
