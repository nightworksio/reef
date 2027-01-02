//! What is around every page: the language, who is signed in, and what is
//! shown until there is a page to show.

use leptos::ev::MouseEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use lunarlight_parts::{Dialog, Name, Plan};
use reef_editor::api::{Project, Request, Trouble, Who};
use reef_editor::kept::Shelf;
use reef_editor::queue::Narrowed;
use reef_editor::route::Route;
use reef_editor::words;

use super::{Page, access, ask, browser, invites, message, passkeys, queue, sign};

/// The question asked before drafts are discarded with a session.
const LEAVING: &str = "leaving";

/// The id of the button that signs somebody out.
const SIGN_OUT: &str = "sign-out";

/// The question, which gives the focus back to the button that asked it.
fn question() -> Dialog {
    let name = Name::By("leaving-title".to_owned());
    Dialog::new(LEAVING, name, Plan::new(SIGN_OUT))
}

/// The whole page.
pub fn frame(page: Page) -> impl IntoView {
    move || {
        let sign_in = page.route.with(Route::signs_in);
        match page.who.get() {
            None => waiting().into_any(),
            Some(Ok(who)) if !sign_in => view! {
                {bar(page, who.clone())}
                <main>{move || within(page, &who)}</main>
            }
            .into_any(),
            Some(Err(trouble)) if !trouble.signed_out && !sign_in => {
                view! { <main class="alone">{troubled(&trouble)}</main> }.into_any()
            }
            Some(_) => sign::sign(page).into_any(),
        }
    }
}

/// That something is on its way.
pub fn waiting() -> impl IntoView {
    view! { <p class="waiting" role="status">"Loading…"</p> }
}

/// Why something did not come, in words, and what to do.
pub fn troubled(trouble: &Trouble) -> impl IntoView + use<> {
    let signed_out = trouble.signed_out;
    view! {
        <div class="note bad" role="alert">
            <p>{trouble.what.clone()}</p>
            <p>{trouble.todo.clone()}</p>
            {signed_out
                .then(|| {
                    view! {
                        <p>
                            <a href="/sign-in" target="_blank" rel="noopener">
                                "Sign in in another tab"
                            </a>
                            ", then come back here. What you typed is still here."
                        </p>
                    }
                })}
        </div>
    }
}

/// A box to tick, for `one`, which is `called` so.
pub fn tick(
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

/// A time, as whoever reads it writes one.
pub fn when(at: &str) -> impl IntoView + use<> {
    view! { <time datetime=at.to_owned()>{browser::moment(at)}</time> }
}

/// A link to `route`, followed in this page where it is clicked as any link
/// is, and left to the browser where it is to open another tab.
pub fn followed(page: Page, route: Route) -> impl Fn(MouseEvent) + Clone + 'static {
    move |event| {
        let plain = event.button() == 0
            && !(event.ctrl_key() || event.meta_key() || event.shift_key() || event.alt_key());
        if plain {
            event.prevent_default();
            page.go(route.clone());
        }
    }
}

/// The page somebody is at, once the project came.
fn within(page: Page, who: &Who) -> AnyView {
    // Neither holds anything of the project's messages, so it waits for none.
    if matches!(*page.route.read(), Route::Invites) {
        return invites::invites(who);
    }
    if matches!(*page.route.read(), Route::Keys) {
        return access::keys(who);
    }
    if matches!(*page.route.read(), Route::Passkeys) {
        return passkeys::passkeys(who);
    }
    let project = match page.project.get() {
        None => return waiting().into_any(),
        Some(Err(trouble)) => return troubled(&trouble).into_any(),
        Some(Ok(project)) => project,
    };
    let route = page.route.get();
    if let Some(locale) = route.locale()
        && project.language(locale).is_none()
    {
        return nowhere(page, "The project is not translated into that language.").into_any();
    }
    match route {
        Route::Queue { locale, narrowed } => queue::queue(page, &project, locale, narrowed),
        Route::Message { place, narrowed } => message::message(page, &project, place, narrowed),
        Route::Nowhere => nowhere(page, "There is no such page.").into_any(),
        Route::Home
        | Route::SignIn { .. }
        | Route::Followed { .. }
        | Route::Invites
        | Route::Keys
        | Route::Passkeys => home(page, &project),
    }
}

/// The first language there is.
fn home(page: Page, project: &Project) -> AnyView {
    let Some(first) = project.locales.first() else {
        return view! {
            <div class="note">
                <p>"The project is not translated into any language yet."</p>
                <p>"Name one in " <code>"locales"</code> " of " <code>"reef.toml"</code> "."</p>
            </div>
        }
        .into_any();
    };
    let route = Route::Queue {
        locale: first.locale.clone(),
        narrowed: Narrowed::default(),
    };
    request_animation_frame(move || {
        // Whoever went on by themselves since is left where they went.
        let starts = matches!(
            *page.route.read_untracked(),
            Route::Home | Route::SignIn { .. } | Route::Followed { .. }
        );
        if starts {
            page.replace(route);
        }
    });
    waiting().into_any()
}

fn nowhere(page: Page, why: &'static str) -> impl IntoView {
    view! {
        <div class="note" role="alert">
            <p>{why}</p>
            <p>
                <a href="/" on:click=followed(page, Route::Home)>
                    "Go to the messages"
                </a>
            </p>
        </div>
    }
}

/// The language and who is signed in.
fn bar(page: Page, who: Who) -> impl IntoView {
    view! {
        <header class="bar">
            <a class="mark" href="/" on:click=followed(page, Route::Home)>
                "Reef"
            </a>
            {move || languages(page)}
            {match who {
                Who::Here => ().into_any(),
                Who::Signed(somebody) => {
                    let called = words::called(&somebody);
                    view! {
                        {somebody.invites.is_some().then(|| way(page, Route::Invites, "Invites"))}
                        {somebody.keys.is_some().then(|| way(page, Route::Keys, "Access keys"))}
                        {somebody.passkeys.then(|| way(page, Route::Passkeys, "Passkeys"))}
                        {leaving(page, called)}
                    }
                        .into_any()
                }
            }}
        </header>
    }
}

/// The way to `route`, a page of its own, for whoever has one.
fn way(page: Page, route: Route, called: &'static str) -> impl IntoView {
    let href = route.href();
    let at = href.clone();
    let here = move || (page.route.read().href() == at).then_some("page");
    view! {
        <a href=href aria-current=here on:click=followed(page, route)>
            {called}
        </a>
    }
}

/// The languages to choose from.
fn languages(page: Page) -> impl IntoView {
    let project = page.project.get().and_then(Result::ok)?;
    let choose = move |event| {
        let locale = event_target_value(&event);
        let narrowed = Narrowed::default();
        page.go(Route::Queue { locale, narrowed });
    };
    let options = project.locales.into_iter().map(|language| {
        let locale = language.locale;
        let name = browser::tongue(&words::tag(&locale));
        let value = locale.clone();
        let chosen = move || page.route.read().locale() == Some(locale.as_str());
        view! {
            <option value=value prop:selected=chosen>
                {name}
            </option>
        }
    });
    // At a page of no language none is chosen, so that each can be.
    let none = move || {
        let within = page.route.read().locale().is_some();
        (!within).then(|| {
            view! {
                <option value="" disabled prop:selected=true>
                    "Choose one"
                </option>
            }
        })
    };
    Some(view! {
        <label class="language">
            <span>"Language"</span>
            <select on:change=choose>
                {none}
                {options.collect_view()}
            </select>
        </label>
    })
}

/// Who is signed in, and the button that signs them out: asked first where
/// that discards something they typed.
fn leaving(page: Page, called: String) -> impl IntoView {
    let trouble = RwSignal::new(None::<Trouble>);
    let out = move || {
        spawn_local(async move {
            let answer = ask::ask(&Request::out()).await;
            match answer.and_then(|answer| answer.done()) {
                Ok(()) => {
                    let names = page.shelf.with_untracked(|shelf| {
                        let names = shelf.names().into_iter();
                        names.map(str::to_owned).collect::<Vec<_>>()
                    });
                    for name in names {
                        page.discard(&name);
                    }
                    page.shelf.set(Shelf::default());
                    browser::leave("/sign-in");
                }
                Err(why) => trouble.set(Some(why)),
            }
        });
    };
    let typed = move || {
        let shelf = page.shelf.read();
        (shelf.names().len(), shelf.unsent())
    };
    let ask = move |_| {
        page.keep_all();
        if untrack(typed) == (0, 0) {
            out();
        } else {
            browser::question(LEAVING, &question());
        }
    };
    let unsaved = move || {
        let (drafts, comments) = typed();
        words::unsaved(drafts, comments)
    };
    view! {
        <div class="who">
            <span dir="auto">{called}</span>
            <button type="button" id=SIGN_OUT on:click=ask>
                "Sign out"
            </button>
        </div>
        <dialog id=LEAVING on:close=move |_| browser::back(&question())>
            <h2 id="leaving-title">"Sign out and discard your drafts?"</h2>
            <p>{unsaved}</p>
            <p>"Signing out removes it from this browser."</p>
            <div class="actions">
                <button type="button" on:click=move |_| browser::answered(LEAVING)>
                    "Stay"
                </button>
                <button
                    type="button"
                    class="bad"
                    on:click=move |_| {
                        browser::answered(LEAVING);
                        out();
                    }
                >
                    "Discard and sign out"
                </button>
            </div>
        </dialog>
        {move || trouble.get().map(|trouble| troubled(&trouble))}
    }
}
