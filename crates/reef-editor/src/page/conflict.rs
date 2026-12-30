//! A conflict settled by a reviewer: each way to settle it, for what it is.

use leptos::prelude::*;
use leptos::task::spawn_local;
use reef_editor::api::{Choice, Conflict, Place, Request, Settled, Trouble};
use reef_editor::route::Route;
use reef_editor::words;

use super::frame::{followed, troubled, waiting};
use super::{Came, Page, ask, browser};

/// The conflicts somebody may settle.
#[derive(Clone, Copy)]
struct Settling {
    page: Page,
    locale: StoredValue<String>,
    came: RwSignal<Came<Vec<Conflict>>>,
    refused: RwSignal<Option<Trouble>>,
    busy: RwSignal<bool>,
    /// What is done once one is settled.
    then: StoredValue<Box<dyn Fn() + Send + Sync>>,
}

/// The conflicts of `locale`, or the one of the message at `only`, each with
/// its ways to settle it; `then` once one is.
pub fn settling(
    page: Page,
    locale: String,
    only: Option<Place>,
    then: impl Fn() + Send + Sync + 'static,
) -> impl IntoView {
    let settling = Settling {
        page,
        locale: StoredValue::new(locale),
        came: RwSignal::new(None),
        refused: RwSignal::new(None),
        busy: RwSignal::new(false),
        then: StoredValue::new(Box::new(then)),
    };
    settling.read();
    let alone = only.is_some();
    view! {
        {move || settling.refused.get().map(|why| troubled(&why))}
        {move || match &*settling.came.read() {
            None => waiting().into_any(),
            Some(Err(why)) => troubled(why).into_any(),
            Some(Ok(conflicts)) => {
                let conflicts = conflicts.iter().filter(|conflict| {
                    let is = |place: &Place| {
                        place.path == conflict.path && place.key == conflict.key
                    };
                    only.as_ref().is_none_or(is)
                });
                let conflicts = conflicts.map(|conflict| shown(settling, conflict, alone));
                view! { <ul class="plain">{conflicts.collect_view()}</ul> }.into_any()
            }
        }}
    }
}

impl Settling {
    fn read(self) {
        let request = self.locale.with_value(|locale| Request::conflicts(locale));
        spawn_local(async move {
            let answer = ask::ask(&request).await;
            let _ = self
                .came
                .try_set(Some(answer.and_then(|answer| answer.read())));
        });
    }

    fn settle(self, place: &Place, id: &str) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.refused.set(None);
        let request = Request::settle(place, id);
        spawn_local(async move {
            let answer = ask::ask(&request).await;
            let came = answer.and_then(|answer| answer.read::<Settled>());
            if self.busy.try_set(false).is_some() {
                // Somebody went on; the list they come back to is read anew.
                return;
            }
            match came {
                Ok(_) => self.then.with_value(|then| then()),
                Err(why) => {
                    self.refused.set(Some(why));
                    // It may have moved since: the choices there were go at
                    // once, so that none is chosen again before those of what
                    // it is now are there.
                    self.came.set(None);
                    self.read();
                }
            }
        });
    }
}

/// A conflict: which message it is of, unless that is what the page shows,
/// and each way to settle it.
fn shown(settling: Settling, conflict: &Conflict, alone: bool) -> impl IntoView + use<> {
    let place = Place {
        locale: settling.locale.get_value(),
        path: conflict.path.clone(),
        key: conflict.key.clone(),
    };
    let route = Route::Message {
        place: place.clone(),
        narrowed: reef_editor::queue::Narrowed::default(),
    };
    let named = (!alone).then(|| {
        let open = followed(settling.page, route.clone());
        view! {
            <p>
                <a href=route.href() on:click=open>
                    <code>{conflict.key.clone()}</code>
                </a>
                " "
                <span class="where">{conflict.path.clone()}</span>
            </p>
        }
    });
    // One that nothing is offered for here is not left without a word.
    let what = conflict.choices.is_empty().then(|| {
        view! { <p class="hint">{conflict.what.clone()} ". It cannot be settled here yet."</p> }
    });
    let place = StoredValue::new(place);
    let choices = conflict.choices.iter();
    let choices = choices
        .map(|one| choice(settling, place, one))
        .collect_view();
    view! {
        <li class="conflict">
            {named}
            {what}
            <ul class="plain choices">{choices}</ul>
        </li>
    }
}

/// One way to settle it.
fn choice(settling: Settling, place: StoredValue<Place>, choice: &Choice) -> impl IntoView + use<> {
    let id = choice.id.clone();
    let named = format!("choice-{id}");
    let settle = move |_| place.with_value(|place| settling.settle(place, &id));
    let at = choice.at.as_deref().map(browser::moment);
    view! {
        <li>
            <button
                type="button"
                aria-describedby=named.clone()
                aria-disabled=move || settling.busy.get().to_string()
                on:click=settle
            >
                "Settle it so"
            </button>
            <div id=named>
                <p>{words::choice(choice)} {at.map(|at| format!(", {at}"))}</p>
                {words::choice_means(choice).map(|what| view! { <p class="hint">{what}</p> })}
            </div>
        </li>
    }
}
