//! The invites of the project: who was let in, by whom and until when, a form
//! that makes one, and the question before one is revoked.
//!
//! The link of an invite is held by this page alone, from the answer that
//! made it until somebody is done with it or leaves: it is in no address, no
//! storage and nothing that is said to the console.

use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use lunarlight_client::Newest;
use lunarlight_parts::{Dialog, Name, Plan};
use reef_editor::api::{Request, Trouble, Ways, Who};
use reef_editor::invites::{Barred, Form, Gives, Invite, Made, choose};
use reef_editor::words;

use super::frame::{troubled, waiting};
use super::{Came, ask, browser};

/// The id of the page's own name, which has the focus as it opens.
const TITLE: &str = "invites-title";

/// The id of the field that says who an invite is for.
const NAME: &str = "invite-name";

/// The id of the field that shows the link of one just made.
const LINK: &str = "invite-link";

/// The question asked before an invite is revoked.
const REVOKING: &str = "revoking";

/// What the id of each button that asks it starts with, before its invite's.
const REVOKE: &str = "revoke-";

/// The id of the list, which has the focus once one of it was revoked.
const LIST: &str = "invites-list";

/// The question of `invite`. It gives the focus back to the button that asked
/// it, or to the list where that was drawn anew without it.
fn revoking(invite: &Invite) -> Dialog {
    let name = Name::By("revoking-title".to_owned());
    let back = Plan::new(LIST).or(&format!("{REVOKE}{}", invite.id));
    Dialog::new(REVOKING, name, back).help("revoking-what")
}

/// What the page is drawn from.
#[derive(Clone, Copy)]
struct Inviting {
    gives: StoredValue<Gives>,
    came: RwSignal<Came<Vec<Invite>>>,
    /// The readings of them, the last of which alone is shown.
    reading: StoredValue<Newest>,
    form: RwSignal<Form>,
    /// The one just made, whose link is shown.
    made: RwSignal<Option<Made>>,
    /// Whether one is being made or revoked.
    busy: RwSignal<bool>,
    /// Why the last was not made, and why the last was not revoked.
    unmade: RwSignal<Option<Trouble>>,
    unrevoked: RwSignal<Option<Trouble>>,
    /// The one somebody is asked about.
    asked: RwSignal<Option<Invite>>,
    /// What was done last, for whoever does not see it.
    said: RwSignal<String>,
}

/// The page of `who`: the invites, or why they have none.
pub fn invites(who: &Who) -> AnyView {
    browser::title("Invites");
    browser::focus(TITLE.to_owned());
    let gives = match who {
        Who::Signed(somebody) => somebody.invites.clone(),
        Who::Here => None,
    };
    let within = gives.map_or_else(
        || barred(who.clone()).into_any(),
        |gives| inviting(gives).into_any(),
    );
    view! {
        <h1 id=TITLE tabindex="-1">
            "Invites"
        </h1>
        {within}
    }
    .into_any()
}

/// Why `who` has no page of invites.
fn barred(who: Who) -> impl IntoView {
    let why: RwSignal<Came<Barred>> = RwSignal::new(None);
    if who == Who::Here {
        // It has no route of the sign-in to ask.
        why.set(Some(Ok(Barred::Here)));
    } else {
        spawn_local(async move {
            let answer = ask::ask(&Request::ways()).await;
            let ways = answer.and_then(|answer| answer.read::<Ways>());
            let _ = why.try_set(Some(ways.map(|ways| Barred::of(&who, &ways))));
        });
    }
    move || match &*why.read() {
        None => waiting().into_any(),
        Some(Err(trouble)) => troubled(trouble).into_any(),
        Some(Ok(barred)) => {
            let said = words::barred(*barred).map(|line| view! { <p>{line}</p> });
            view! {
                <div class="note" role="status">
                    {said.collect_view()}
                </div>
            }
            .into_any()
        }
    }
}

impl Inviting {
    /// Reads the invites, and shows those read before until they came.
    fn read(self) {
        let asked = async { ask::ask(&Request::invites()).await };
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

    /// Makes the invite the form asks for.
    fn make(self) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.unmade.set(None);
        self.said.set(String::new());
        let form = self.form.read_untracked();
        let request = self
            .gives
            .with_value(|gives| Request::invite(&form.wanted(gives)));
        drop(form);
        spawn_local(async move {
            let answer = ask::ask(&request).await;
            let came = answer.and_then(|answer| answer.read::<Made>());
            if self.busy.try_set(false).is_some() {
                return;
            }
            match came {
                Ok(made) => {
                    self.form.set(self.gives.with_value(Form::new));
                    self.said.set(words::made(&made.invite.name));
                    self.made.set(Some(made));
                    browser::select(LINK);
                }
                Err(why) => self.unmade.set(Some(why)),
            }
            // Also of one that was not answered: it may have been made.
            self.read();
        });
    }

    /// Asks whether `invite` is to be revoked.
    fn ask(self, invite: Invite) {
        let dialog = revoking(&invite);
        self.asked.set(Some(invite));
        browser::question(REVOKING, &dialog);
    }

    /// Revokes the one that was asked about.
    fn revoke(self) {
        browser::answered(REVOKING);
        let Some(invite) = self.asked.get_untracked() else {
            return;
        };
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.unrevoked.set(None);
        self.said.set(String::new());
        spawn_local(async move {
            let answer = ask::ask(&Request::revoke(&invite.id)).await;
            let came = answer.and_then(|answer| answer.done());
            if self.busy.try_set(false).is_some() {
                return;
            }
            match came {
                Ok(()) => {
                    let its = |made: &Made| made.invite.id == invite.id;
                    if self
                        .made
                        .with_untracked(|made| made.as_ref().is_some_and(its))
                    {
                        // Its link is one to send to nobody.
                        self.made.set(None);
                    }
                    self.said.set(words::revoked(&invite.name));
                }
                Err(why) => self.unrevoked.set(Some(why)),
            }
            // The list is drawn anew, and the focus would go with its button.
            browser::focus(LIST.to_owned());
            self.read();
        });
    }

    /// Copies the link, or selects it where the browser does not let the page.
    fn copy(self) {
        let Some(link) = self
            .made
            .with_untracked(|made| made.as_ref().map(|made| made.link.clone()))
        else {
            return;
        };
        self.said.set(String::new());
        spawn_local(async move {
            let copied = browser::copy(link.expose()).await;
            if !copied {
                browser::select(LINK);
            }
            let said = if copied {
                "The link is copied."
            } else {
                "The browser did not copy it. The link is selected: copy it with Ctrl or Command \
                 and C."
            };
            let _ = self.said.try_set(said.to_owned());
        });
    }

    /// The link gone from the page, and the form in its place.
    fn done(self) {
        self.made.set(None);
        self.said.set(String::new());
        browser::focus(NAME.to_owned());
    }
}

/// The page of somebody who may invite.
fn inviting(gives: Gives) -> impl IntoView {
    let form = Form::new(&gives);
    let inviting = Inviting {
        gives: StoredValue::new(gives),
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
    inviting.read();
    let shown = Memo::new(move |_| inviting.made.read().is_some());
    view! {
        <p class="hint">
            "An invite lets one person in by a link, without a password, until its time is up or \
             it is revoked."
        </p>
        <p class="said" role="status">{inviting.said}</p>
        {move || {
            if shown.get() {
                link(inviting).into_any()
            } else {
                form_of(inviting).into_any()
            }
        }}
        {list(inviting)}
        {question(inviting)}
    }
}

/// The link of the invite just made.
fn link(inviting: Inviting) -> impl IntoView {
    let made = inviting.made.get_untracked();
    let made = made.map(|made| (made.invite.name, made.link));
    made.map(|(name, link)| {
        view! {
            <section class="card" aria-labelledby="made-title">
                <h2 id="made-title">{format!("The link of {name}")}</h2>
                <div class="field">
                    <label for=LINK>"Invite link"</label>
                    // A browser keeps what is in a field, to put it back in a
                    // page it opens again, unless the field says not to.
                    <input
                        id=LINK
                        type="text"
                        class="link"
                        readonly
                        autocomplete="off"
                        spellcheck="false"
                        dir="ltr"
                        aria-describedby="made-hint"
                        prop:value=link.expose().clone()
                        on:focus=move |_| browser::select_now(LINK)
                    />
                    <p id="made-hint">
                        "This link is shown only now, and not again. Send it to "
                        <b>{name.clone()}</b>
                        " alone: whoever opens it is let in as them."
                    </p>
                </div>
                <div class="actions">
                    <button type="button" class="main" on:click=move |_| inviting.copy()>
                        "Copy the link"
                    </button>
                    <button type="button" on:click=move |_| inviting.done()>
                        "Done"
                    </button>
                </div>
            </section>
        }
    })
}

/// A box to tick, for `one`, which is `called` so.
fn tick(
    called: String,
    is: impl Fn() -> bool + Send + Sync + 'static,
    turn: impl Fn(bool) + 'static,
) -> impl IntoView {
    view! {
        <label class="tick">
            <input
                type="checkbox"
                prop:checked=is
                on:change=move |event| turn(event_target_checked(&event))
            />
            <span>{called}</span>
        </label>
    }
}

/// The form an invite is made with.
fn form_of(inviting: Inviting) -> impl IntoView {
    let form = inviting.form;
    let (most, everywhere, locales) = inviting.gives.with_value(|gives| {
        let locales: Vec<String> = gives.locales.keys().cloned().collect();
        (gives.most, !gives.roles.is_empty(), locales)
    });
    let offered = Memo::new(move |_| {
        let form = form.read();
        inviting.gives.with_value(|gives| form.offered(gives))
    });
    let send = move |event: SubmitEvent| {
        event.prevent_default();
        inviting.make();
    };
    let languages = move || {
        let each = locales.iter().map(|locale| {
            let (has, to) = (locale.clone(), locale.clone());
            tick(
                browser::tongue(&words::tag(locale)),
                move || form.read().locales.contains(&has),
                move |is| form.update(|form| choose(&mut form.locales, &to, is)),
            )
        });
        (!form.with(|form| form.everywhere)).then(|| each.collect_view())
    };
    let roles = move |role: String| {
        let (has, to) = (role.clone(), role.clone());
        tick(
            role,
            move || form.read().roles.contains(&has),
            move |is| form.update(|form| choose(&mut form.roles, &to, is)),
        )
    };
    view! {
        // What is wrong with it the server says, and not the browser.
        <form class="card" novalidate aria-labelledby="inviting-title" on:submit=send>
            <h2 id="inviting-title">"Invite somebody"</h2>
            <div class="field">
                <label for=NAME>"Name"</label>
                <input
                    id=NAME
                    type="text"
                    autocomplete="off"
                    aria-describedby="invite-name-hint"
                    prop:value=move || form.read().name.clone()
                    on:input=move |event| {
                        form.update(|form| form.name = event_target_value(&event));
                    }
                />
                <p id="invite-name-hint" class="hint">
                    "Everybody who uses this editor sees it beside what they do."
                </p>
            </div>
            <fieldset>
                <legend>"Languages"</legend>
                {everywhere
                    .then(|| {
                        tick(
                            "Every language".to_owned(),
                            move || form.read().everywhere,
                            move |is| form.update(|form| form.everywhere = is),
                        )
                    })}
                {languages}
            </fieldset>
            <fieldset>
                <legend>"Roles"</legend>
                <For each=move || offered.get() key=String::clone let(role)>
                    {roles(role)}
                </For>
            </fieldset>
            <div class="field">
                <label for="invite-days">"Days it stands"</label>
                <input
                    id="invite-days"
                    class="days"
                    type="number"
                    min="1"
                    max=most
                    autocomplete="off"
                    aria-describedby="invite-days-hint"
                    prop:value=move || form.read().days.clone()
                    on:input=move |event| {
                        form.update(|form| form.days = event_target_value(&event));
                    }
                />
                <p id="invite-days-hint" class="hint">{format!("From 1 to {most}.")}</p>
            </div>
            {move || inviting.unmade.get().map(|why| troubled(&why))}
            <button
                type="submit"
                class="main"
                aria-disabled=move || inviting.busy.get().to_string()
            >
                "Make the invite"
            </button>
        </form>
    }
}

/// The invites there are, the latest first.
fn list(inviting: Inviting) -> impl IntoView {
    view! {
        <section class="invites" aria-labelledby=LIST>
            <h2 id=LIST tabindex="-1">
                "Who was invited"
            </h2>
            {move || inviting.unrevoked.get().map(|why| troubled(&why))}
            {move || match &*inviting.came.read() {
                None => waiting().into_any(),
                Some(Err(why)) => troubled(why).into_any(),
                Some(Ok(invites)) if invites.is_empty() => {
                    view! { <p class="quiet">"Nobody was invited yet."</p> }.into_any()
                }
                Some(Ok(invites)) => {
                    let rows = invites.iter().map(|invite| row(inviting, invite));
                    view! { <ul class="rows">{rows.collect_view()}</ul> }.into_any()
                }
            }}
        </section>
    }
}

/// A time, as whoever reads it writes one.
fn when(at: &str) -> impl IntoView + use<> {
    view! { <time datetime=at.to_owned()>{browser::moment(at)}</time> }
}

fn row(inviting: Inviting, invite: &Invite) -> impl IntoView + use<> {
    let called = |locale: &str| browser::tongue(&words::tag(locale));
    let roles = words::held(&invite.roles, &invite.locales, called);
    let tone = if invite.stands { "done" } else { "todo" };
    let revoked = invite
        .revoked
        .as_deref()
        .map(|at| view! { ", " {when(at)} });
    let revoke = invite.revoked.is_none().then(|| {
        let asked = invite.clone();
        view! {
            <button
                type="button"
                id=format!("{REVOKE}{}", invite.id)
                aria-label=format!("Revoke the invite of {}", invite.name)
                on:click=move |_| inviting.ask(asked.clone())
            >
                "Revoke"
            </button>
        }
    });
    view! {
        <li class="invite">
            <div>
                <h3 dir="auto">{invite.name.clone()}</h3>
                <p>{roles.join("; ")}</p>
                <p class="hint">
                    "Made by " {words::maker(invite)} ", " {when(&invite.at)} ". Until "
                    {when(&invite.until)} "."
                </p>
                {words::ended(invite).map(|why| view! { <p class="hint">{why}</p> })}
            </div>
            <p>
                <span class=format!("dot {tone}")></span>
                {words::stands(invite)}
                {revoked}
            </p>
            {revoke}
        </li>
    }
}

/// The question asked once before an invite is revoked.
fn question(inviting: Inviting) -> impl IntoView {
    let name = move || {
        let asked = inviting.asked.read();
        asked.as_ref().map(|invite| invite.name.clone())
    };
    let closed = move |_| {
        if let Some(invite) = inviting.asked.read_untracked().as_ref() {
            browser::back(&revoking(invite));
        }
    };
    view! {
        <dialog id=REVOKING on:close=closed>
            <h2 id="revoking-title">"Revoke the invite of " {name} "?"</h2>
            <p id="revoking-what">
                "Whoever it let in is signed out, and its link lets nobody in again. What they \
                 did stays. To let them in later, make another."
            </p>
            <div class="actions">
                <button type="button" on:click=move |_| browser::answered(REVOKING)>
                    "Keep it"
                </button>
                <button type="button" class="bad" on:click=move |_| inviting.revoke()>
                    "Revoke it"
                </button>
            </div>
        </dialog>
    }
}
