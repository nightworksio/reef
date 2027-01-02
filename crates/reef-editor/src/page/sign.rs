//! Signing in: a passkey used, a provider chosen or a link asked for, and the page a link opens, which signs
//! nobody in before they saw whom and said so.

use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use lunarlight_secret::Secret;
use reef_editor::api::{Link, Request, Somebody, Ways};
use reef_editor::route::Route;
use reef_editor::words;

use super::frame::{troubled, waiting};
use super::{Came, Page, ask, browser, passkeys};

/// The page to sign in on.
pub fn sign(page: Page) -> impl IntoView {
    browser::title("Sign in");
    let route = page.route.get();
    view! {
        <main class="alone">
            <p class="mark">"Reef"</p>
            {match route {
                Route::Followed { link, token: Some(token) } => {
                    followed(link, StoredValue::new(token)).into_any()
                }
                Route::Followed { token: None, .. } => again().into_any(),
                Route::SignIn { refused: Some(refused) } => {
                    view! {
                        {turned(&refused)}
                        {asked()}
                    }
                        .into_any()
                }
                _ => asked().into_any(),
            }}
        </main>
    }
}

/// That a link's page was read again, when its address has the link no more.
fn again() -> impl IntoView {
    view! {
        <h1>"Open your link again"</h1>
        <p>
            "This page no longer has the link you followed. Open it again from where it was sent \
             to you."
        </p>
    }
}

/// That the provider somebody came back from did not sign them in, and why.
fn turned(refused: &str) -> impl IntoView + use<> {
    let [what, todo] = words::turned(refused);
    view! {
        <div class="note bad" role="alert">
            <p>{what}</p>
            <p>{todo}</p>
        </div>
    }
}

/// The providers of `ways`, each a link the browser follows out of the editor.
fn provided(ways: &Ways) -> impl IntoView + use<> {
    let links: Vec<_> = ways
        .provided()
        .map(|(name, href)| {
            let name = name.to_owned();
            view! {
                <a class="provider" href=href>
                    "Sign in with "
                    <bdi>{name}</bdi>
                </a>
            }
        })
        .collect();
    links
}

/// The ways to sign in.
fn asked() -> impl IntoView {
    let ways = RwSignal::new(None::<Result<Ways, _>>);
    spawn_local(async move {
        let answer = ask::ask(&Request::ways()).await;
        ways.set(Some(answer.and_then(|answer| answer.read())));
    });
    view! {
        <h1>"Sign in"</h1>
        {move || match ways.get() {
            None => waiting().into_any(),
            Some(Err(trouble)) => troubled(&trouble).into_any(),
            Some(Ok(ways)) => {
                view! {
                    {ways.passkeys().then(passkeys::sign_in)}
                    {provided(&ways)}
                    {ways.mailed().then(mailed)}
                    {ways
                        .invited()
                        .then(|| {
                            view! {
                                <p>
                                    "Were you sent an invite? Open its link: it is all you need."
                                </p>
                            }
                        })}
                }
                    .into_any()
            }
        }}
    }
}

/// A link asked for by email.
fn mailed() -> impl IntoView {
    let email = RwSignal::new(String::new());
    let came = RwSignal::new(None::<Result<String, _>>);
    let send = move |event: SubmitEvent| {
        event.prevent_default();
        let to = email.get_untracked();
        came.set(None);
        spawn_local(async move {
            let answer = ask::ask(&Request::mailed(to.trim())).await;
            came.set(Some(answer.and_then(|answer| answer.done()).map(|()| to)));
        });
    };
    view! {
        <form on:submit=send>
            <label for="email">"Your email address"</label>
            <input
                id="email"
                type="email"
                autocomplete="email"
                required
                prop:value=email
                on:input=move |event| email.set(event_target_value(&event))
            />
            <button type="submit" class="main">
                "Send me a link"
            </button>
        </form>
        {move || match came.get() {
            None => ().into_any(),
            Some(Err(trouble)) => troubled(&trouble).into_any(),
            Some(Ok(to)) => {
                view! {
                    <div class="note good" role="status">
                        <p>"If " <b>{to}</b> " may sign in here, a link is on its way."</p>
                        <p>"It works once, for fifteen minutes."</p>
                    </div>
                }
                    .into_any()
            }
        }}
    }
}

/// Whom the link with `token` signs in, and the button that does.
fn followed(link: Link, token: StoredValue<Secret<String>>) -> impl IntoView {
    let whom = RwSignal::new(None::<Result<Somebody, _>>);
    spawn_local(async move {
        let request = token.with_value(|token| Request::whom(link, token));
        let answer = ask::ask(&request).await;
        whom.set(Some(answer.and_then(|answer| answer.read())));
    });
    let opened: RwSignal<Came<()>> = RwSignal::new(None);
    let busy = RwSignal::new(false);
    let open = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        spawn_local(async move {
            let request = token.with_value(|token| Request::open(link, token));
            let answer = ask::ask(&request).await;
            match answer.and_then(|answer| answer.done()) {
                Ok(()) => browser::leave("/"),
                Err(trouble) => {
                    busy.set(false);
                    opened.set(Some(Err(trouble)));
                }
            }
        });
    };
    view! {
        {move || match whom.get() {
            None => waiting().into_any(),
            Some(Err(trouble)) => {
                view! {
                    <h1>"This link signs nobody in"</h1>
                    {troubled(&trouble)}
                    <p>
                        <a href="/sign-in">"Sign in another way"</a>
                    </p>
                }
                    .into_any()
            }
            Some(Ok(somebody)) => {
                let roles = words::roles(&somebody).into_iter();
                let roles = roles.map(|roles| view! { <li>{roles}</li> }).collect_view();
                let until = somebody.until.as_deref().map(|until| words::day(until).to_owned());
                view! {
                    <h1>"Sign in as " {words::called(&somebody)} "?"</h1>
                    <ul class="roles">{roles}</ul>
                    {until.map(|until| view! { <p>"The invite stands until " {until} "."</p> })}
                    <p>"If that is not you, close this page."</p>
                    <button
                        type="button"
                        class="main"
                        aria-disabled=move || busy.get().to_string()
                        on:click=open
                    >
                        "Sign in"
                    </button>
                }
                    .into_any()
            }
        }}
        {move || opened.get().and_then(Result::err).map(|trouble| troubled(&trouble))}
    }
}
