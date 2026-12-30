//! A conflict settled by a reviewer: each way to settle it, for what it is.
//!
//! One of where a translation stands has its choices. A message the files and
//! the store each changed has its sides, and one of them is kept, whole. A side
//! the message is gone from is asked about first, as taking it takes the
//! translation out.

use leptos::prelude::*;
use leptos::task::spawn_local;
use lunarlight_parts::{Dialog, Name, Plan};
use reef_editor::api::{Choice, Conflict, Place, Request, Settled, Side, Trouble, Which};
use reef_editor::route::Route;
use reef_editor::sides::{Mark, Marked};
use reef_editor::words;

use super::frame::{followed, troubled, waiting};
use super::{Came, Page, ask, browser};

/// The question asked before a translation is taken out.
const REMOVING: &str = "removing";

/// What the id of each side's button starts with, before the side's own.
const TAKE: &str = "take-";

/// The side somebody took of a message in conflict, and whether the editor
/// waits for the next sync to have it.
pub type Took = (Which, bool);

/// What is done once a conflict is settled, told which side was taken where it
/// was of a message.
type Then = Box<dyn Fn(Option<Took>) + Send + Sync>;

/// The side of a conflict somebody takes: of which message, what names it, and
/// which it is.
type Taken = (Place, String, Which);

/// The question, which gives the focus back to the button of the side `id`.
fn removing(id: &str) -> Dialog {
    let name = Name::By("removing-title".to_owned());
    let back = Plan::new(&format!("{TAKE}{id}"));
    Dialog::new(REMOVING, name, back).help("removing-what")
}

/// The conflicts somebody may settle.
#[derive(Clone, Copy)]
struct Settling {
    page: Page,
    locale: StoredValue<String>,
    came: RwSignal<Came<Vec<Conflict>>>,
    refused: RwSignal<Option<Trouble>>,
    busy: RwSignal<bool>,
    /// What is done once one is settled.
    then: StoredValue<Then>,
    /// The side the message is gone from that somebody is asked about.
    asked: RwSignal<Option<Taken>>,
}

/// The conflicts of `locale`, or the one of the message at `only`, each with
/// its ways to settle it; `then` once one is.
pub fn settling(
    page: Page,
    locale: String,
    only: Option<Place>,
    then: impl Fn(Option<Took>) + Send + Sync + 'static,
) -> impl IntoView {
    let settling = Settling {
        page,
        locale: StoredValue::new(locale),
        came: RwSignal::new(None),
        refused: RwSignal::new(None),
        busy: RwSignal::new(false),
        then: StoredValue::new(Box::new(then)),
        asked: RwSignal::new(None),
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
        {question(settling)}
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

    fn settle(self, place: &Place, id: &str, side: Option<Which>) {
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
                Ok(settled) => {
                    let took = side.map(|side| (side, settled.waits));
                    self.then.with_value(|then| then(took));
                }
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

    /// Takes a side, or asks first where that takes the translation out.
    fn take(self, taken: Taken, gone: bool) {
        if gone {
            let dialog = removing(&taken.1);
            self.asked.set(Some(taken));
            browser::question(REMOVING, &dialog);
        } else {
            self.settle(&taken.0, &taken.1, Some(taken.2));
        }
    }

    /// Takes the side that was asked about.
    fn remove(self) {
        browser::answered(REMOVING);
        if let Some((place, id, side)) = self.asked.get_untracked() {
            self.settle(&place, &id, Some(side));
        }
    }
}

/// The question asked once before a translation is taken out.
fn question(settling: Settling) -> impl IntoView {
    let key = move || {
        let asked = settling.asked.read();
        asked.as_ref().map(|(place, ..)| place.key.clone())
    };
    let closed = move |_| {
        if let Some((_, id, _)) = settling.asked.read_untracked().as_ref() {
            browser::back(&removing(id));
        }
    };
    view! {
        <dialog id=REMOVING on:close=closed>
            <h2 id="removing-title">"Take the translation of " <code>{key}</code> " out?"</h2>
            <p id="removing-what">
                "Its text goes from the files and from this editor, and nobody can take that back \
                 here. The other side's text is above, if you want to keep it."
            </p>
            <div class="actions">
                <button type="button" on:click=move |_| browser::answered(REMOVING)>
                    "Leave it"
                </button>
                <button type="button" class="bad" on:click=move |_| settling.remove()>
                    "Take it out"
                </button>
            </div>
        </dialog>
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
    let changed = !conflict.sides.is_empty();
    let what = match (changed, conflict.choices.is_empty()) {
        (true, _) => {
            "The project's files and this editor each changed it. Choose which is kept, whole; \
             to mix them, keep one and edit it after."
                .to_owned()
        }
        (false, false) => "It was moved apart. Choose where its translation stands.".to_owned(),
        // One that nothing is offered for is not left without a word.
        (false, true) => format!("{}. It cannot be settled here.", conflict.what),
    };
    let sides = conflict.sides.iter();
    let sides = sides
        .map(|one| side(settling, &place, conflict.marked(one), one))
        .collect_view();
    let place = StoredValue::new(place);
    let choices = conflict.choices.iter();
    let choices = choices
        .map(|one| choice(settling, place, one))
        .collect_view();
    view! {
        <li class="conflict">
            {named}
            <p class="hint">{what}</p>
            <ul class="plain choices">{choices} {sides}</ul>
        </li>
    }
}

/// One way to settle it.
fn choice(settling: Settling, place: StoredValue<Place>, choice: &Choice) -> impl IntoView + use<> {
    let id = choice.id.clone();
    let named = format!("choice-{id}");
    let settle = move |_| place.with_value(|place| settling.settle(place, &id, None));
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

/// One side of a message both changed: its texts, each with what the side did
/// to it, where it stands, and the button that takes it.
fn side(
    settling: Settling,
    place: &Place,
    marked: Vec<Marked>,
    side: &Side,
) -> impl IntoView + use<> {
    let project = settling.page.project.read_untracked();
    let project = project.as_ref().and_then(|came| came.as_ref().ok());
    let written = (
        words::tag(&place.locale),
        words::direction(project, &place.locale),
    );
    let gone = side.texts.is_none();
    let said = side.id.as_ref().map(|id| format!("side-{id}"));
    let button = side.id.clone().map(|id| {
        let taken = (place.clone(), id.clone(), side.side);
        view! {
            <button
                type="button"
                id=format!("{TAKE}{id}")
                class:bad=gone
                aria-describedby=said.clone()
                aria-disabled=move || settling.busy.get().to_string()
                on:click=move |_| settling.take(taken.clone(), gone)
            >
                {words::take(side)}
            </button>
        }
    });
    let texts = marked.into_iter().map(|one| text(one, &written));
    let at = side.at.as_deref().map(browser::moment);
    let stood = (!gone).then(|| {
        view! { <p class="hint">{words::stood(side)} {at.map(|at| format!(", {at}"))} "."</p> }
    });
    view! {
        <li class="side">
            <div id=said>
                <p><b>{words::side(side.side)}</b></p>
                {texts.collect_view()}
                {gone.then(|| view! { <p>{words::gone(side)}</p> })}
                {stood}
            </div>
            {button}
        </li>
    }
}

/// A text of a side, with when it is shown and what was done to it.
fn text((text, mark): Marked, (lang, dir): &(String, String)) -> impl IntoView + use<> {
    let when = Some(words::condition(&text.when)).filter(|when| !when.is_empty());
    let (lang, dir) = (lang.clone(), dir.clone());
    let shown = if mark == Some(Mark::Gone) {
        view! { <s>{text.text}</s> }.into_any()
    } else {
        text.text.into_any()
    };
    let tone = if mark == Some(Mark::Same) {
        "hint"
    } else {
        "mark-of"
    };
    let mark = mark.map(|mark| view! { <span class=tone>{words::mark(mark)}</span> });
    view! {
        <div class="said-by">
            <p class="when">{when.map(|when| view! { <b>{when}</b> " " })} {mark}</p>
            <p class="text" lang=lang dir=dir>
                {shown}
            </p>
        </div>
    }
}
