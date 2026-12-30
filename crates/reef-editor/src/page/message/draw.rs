//! The message somebody is at, drawn.

use leptos::prelude::*;
use reef_editor::api::{Found, Message, Place, Text};
use reef_editor::draft::{Draft, about, besides};
use reef_editor::route::Route;
use reef_editor::walk::Step;
use reef_editor::words;

use super::super::conflict::settling;
use super::super::frame::{followed, troubled, waiting};
use super::{Beside, FIELD, Open, Said, TAKE, aside};

/// One text of the translation: its place, its condition and whether the
/// language needs it.
type Row = (usize, String, bool);

/// The page of the message.
pub fn drawn(open: Open) -> AnyView {
    let ready = Memo::new(move |_| open.message.read().is_some());
    view! {
        {steps(open)}
        {move || open.trouble.get().map(|trouble| troubled(&trouble))}
        {move || match ready.get() {
            true => written(open).into_any(),
            false if open.trouble.read().is_some() => ().into_any(),
            false => waiting().into_any(),
        }}
    }
    .into_any()
}

/// The way back to the queue, and to the messages before and after.
fn steps(open: Open) -> impl IntoView {
    let back = Route::Queue {
        locale: open.place().locale,
        narrowed: open.at.with_value(|at| at.narrowed.clone()),
    };
    let step = move |step: Step, name: &'static str, keys: &'static str, shown: &'static str| {
        move || {
            match open.to(step) {
            Some(route) => view! {
                <a href=route.href() aria-keyshortcuts=keys on:click=followed(open.page, route.clone())>
                    {name}
                    " "
                    <kbd>{shown}</kbd>
                </a>
            }
            .into_any(),
            None => view! { <span class="none">{name}</span> }.into_any(),
        }
        }
    };
    view! {
        <nav class="steps" aria-label="Messages">
            <a href=back.href() on:click=followed(open.page, back.clone())>
                "All messages"
            </a>
            {step(Step::Previous, "Previous", "Alt+ArrowUp", "Alt ↑")}
            {step(Step::Next, "Next", "Alt+ArrowDown", "Alt ↓")}
        </nav>
    }
}

/// The message, once it came.
fn written(open: Open) -> impl IntoView {
    let state = move || {
        let state = open.message.read().as_ref().map(|m| m.state.clone());
        let state = state.unwrap_or_default();
        let tone = open.at.with_value(|at| words::tone(&state, &at.states));
        view! {
            <span class=format!("dot {tone}")></span>
            {words::state(&state)}
        }
    };
    let Place { path, key, .. } = open.place();
    view! {
        <header class="message">
            <h1>
                <code>{key}</code>
            </h1>
            <p>
                <span class="state">{state}</span>
                <span class="where">{path}</span>
            </p>
        </header>
        <p class="settled" role="status">{move || open.settled().get().map(|(side, waits)| words::settled(side, waits))}</p>
        {move || held(open)}
        {move || open.offered.get().map(|beside| offered(open, &beside))}
        {move || open.moved.get().then(|| moved(open))}
        <div class="sides">
            <section class="card source-side" aria-labelledby="source-title">
                <h2 id="source-title">"Source"</h2>
                {move || source(open)}
            </section>
            <section class="card translation-side" aria-labelledby="translation-title">
                <h2 id="translation-title">"Translation"</h2>
                {fields(open)}
                {move || said_besides(open)}
                {actions(open)}
            </section>
            {aside::aside(open)}
        </div>
    }
}

/// The texts of the source.
fn source(open: Open) -> impl IntoView {
    let message = open.message.get();
    let texts = message.map(|message| message.source).unwrap_or_default();
    let (lang, dir) = open.at.with_value(|at| at.source.clone());
    listed(&texts, &lang, &dir)
}

/// `texts`, each under the condition it is shown on.
pub fn listed(texts: &[Text], lang: &str, dir: &str) -> impl IntoView + use<> {
    let texts = texts.iter().map(|text| {
        let when = words::condition(&text.when);
        view! {
            <div class="said">
                {(!when.is_empty()).then(|| view! { <h3>{when}</h3> })}
                <p class="text" lang=lang.to_owned() dir=dir.to_owned()>
                    {text.text.clone()}
                </p>
            </div>
        }
    });
    texts.collect_view()
}

/// Why nobody writes the message now, where nobody does or they do not, and
/// the ways to settle a conflict for whoever may.
fn held(open: Open) -> AnyView {
    let conflict = {
        let message = open.message.read();
        let Some(message) = message.as_ref().filter(|message| !message.writable) else {
            return ().into_any();
        };
        message.state == reef_editor::queue::CONFLICT
    };
    let place = open.place();
    if conflict && open.page.may(&place.locale).review {
        let locale = place.locale.clone();
        return view! {
            <section class="note warn" aria-labelledby="conflict-title">
                <h2 id="conflict-title">"This message is in conflict"</h2>
                <p>"It was changed in two places, and waits until you choose."</p>
                {settling(open.page, locale, Some(place), move |side| open.resettled(side))}
            </section>
        }
        .into_any();
    }
    let why = if conflict {
        "This message was changed in two places, and it waits until that is settled. Tell \
         whoever looks after the project."
    } else {
        "You can read this message and not change it. Ask an admin of the language for a role \
         that may."
    };
    view! { <div class="note warn"><p>{why}</p></div> }.into_any()
}

/// A draft a page that was closed left, beside the text there now.
fn offered(open: Open, beside: &Beside) -> impl IntoView + use<> {
    let (lang, dir) = open.at.with_value(|at| at.target.clone());
    let since = if beside.moved {
        "The message changed since you typed it. Look at both before you go on."
    } else {
        "Nothing of it is saved yet."
    };
    view! {
        <section class="note" aria-labelledby="offered-title">
            <h2 id="offered-title">"You typed something here before"</h2>
            <p>{since}</p>
            {listed(&beside.draft.texts(), &lang, &dir)}
            <div class="actions">
                <button type="button" class="main" id=TAKE on:click=move |_| open.take()>
                    "Go on with it"
                </button>
                <button type="button" on:click=move |_| open.discard()>
                    "Discard it"
                </button>
            </div>
        </section>
    }
}

/// The text there now, where somebody changed the message while another was
/// typed.
fn moved(open: Open) -> impl IntoView {
    let (lang, dir) = open.at.with_value(|at| at.target.clone());
    let there = move || {
        let message = open.message.get();
        let there = message.and_then(|message| message.translation);
        match there {
            Some(texts) => listed(&texts, &lang, &dir).into_any(),
            None => view! { <p>"It has no translation now."</p> }.into_any(),
        }
    };
    view! {
        <section class="note warn" aria-labelledby="moved-title">
            <h2 id="moved-title">"This message changed while you were typing"</h2>
            <p>
                "What you typed is still below, and not saved. This is the translation there now; \
                 saving replaces it."
            </p>
            {there}
            <div class="actions">
                <button type="button" on:click=move |_| open.discard()>
                    "Discard mine and keep this"
                </button>
            </div>
        </section>
    }
}

/// The texts of the translation, to type in.
fn fields(open: Open) -> impl IntoView {
    let rows = Memo::new(move |_| {
        let draft = open.draft.read();
        let fields = draft.iter().flat_map(|draft| &draft.fields).enumerate();
        fields
            .map(|(at, field)| (at, field.when.clone(), field.asked))
            .collect::<Vec<Row>>()
    });
    view! {
        <For each=move || rows.get() key=|row| row.clone() let(row)>
            {field(open, row)}
        </For>
    }
}

/// One text to type in, with what the checks say of it.
fn field(open: Open, (at, when, asked): Row) -> impl IntoView {
    let id = format!("{FIELD}{at}");
    let about_it = format!("{FIELD}{at}-said");
    let (lang, dir) = open.at.with_value(|at| at.target.clone());
    // The section says what a text that always applies is.
    let (label, alone) = (words::label(&when), when.is_empty());
    let when = StoredValue::new(when);
    let found = Memo::new(move |_| when.with_value(|when| about(&open.problems.read(), when)));
    let text = move || {
        let draft = open.draft.read();
        let mut fields = draft.iter().flat_map(|draft| &draft.fields);
        let field = when.with_value(|when| fields.find(|field| field.when == *when).cloned());
        field.map(|field| field.text).unwrap_or_default()
    };
    let write = move |event| {
        let text = event_target_value(&event);
        when.with_value(|when| open.write(when, text));
    };
    let still = move || !open.writable() || *open.said.read() == Said::Saving;
    // A text nobody came to yet is still to write, until somebody means to
    // save it so.
    let waits = Memo::new(move |_| {
        let draft = open.draft.read();
        let waits = |draft: &Draft| when.with_value(|when| draft.waits(when));
        draft.as_ref().is_some_and(waits) && *open.said.read() != Said::Unsaved
    });
    let wrong = move || (!waits.get() && found.read().iter().any(Found::blocks)).to_string();
    let named = if alone { "unseen" } else { "" };
    view! {
        <div class="field">
            <label for=id.clone() class=named>{label}</label>
            <textarea
                id=id
                rows="2"
                lang=lang
                dir=dir
                spellcheck="true"
                aria-describedby=about_it.clone()
                aria-invalid=wrong
                prop:readOnly=still
                prop:value=text
                on:input=write
            ></textarea>
            {(!asked)
                .then(|| {
                    view! {
                        <p class="hint">
                            "This language does not ask for it. Empty it to take it out."
                        </p>
                    }
                })}
            <ul class="found" id=about_it>
                {move || {
                    if waits.get() {
                        let missing = !found.read().is_empty();
                        missing
                            .then(|| view! { <li class="todo">"Still to write."</li> })
                            .into_any()
                    } else {
                        problems(&found.read()).into_any()
                    }
                }}
            </ul>
        </div>
    }
}

/// What the checks found, each in words.
pub fn problems(found: &[Found]) -> impl IntoView + use<> {
    let found = found.iter().map(|found| {
        let (class, kind) = if found.blocks() {
            ("bad", "Put right: ")
        } else {
            ("warn", "Look at: ")
        };
        view! {
            <li class=class>
                <b>{kind}</b>
                {found.what.clone()}
            </li>
        }
    });
    found.collect_view()
}

/// What the checks say of no text that is there to type in.
fn said_besides(open: Open) -> impl IntoView {
    let draft = open.draft.read();
    let found = besides(&open.problems.read(), draft.as_ref()?);
    (!found.is_empty()).then(|| view! { <ul class="found">{problems(&found)}</ul> })
}

/// The buttons that save and move it, and what came of them.
fn actions(open: Open) -> impl IntoView {
    let writes = Memo::new(move |_| open.message.read().as_ref().is_some_and(|m| m.writable));
    let typed = Memo::new(move |_| open.typed());
    let still = move || (*open.said.read() == Said::Saving || !open.writable()).to_string();
    let moves = move || moves(open, typed);
    view! {
        <Show when=move || writes.get()>
            <div class="actions">
                <button
                    type="button"
                    class="main"
                    aria-keyshortcuts="Control+Enter Meta+Enter"
                    aria-disabled=still
                    on:click=move |_| open.save()
                >
                    "Save "
                    <kbd>"Ctrl ↵"</kbd>
                </button>
                <Show when=move || typed.get() && open.offered.read().is_none()>
                    <button type="button" on:click=move |_| open.discard()>
                        "Discard changes"
                    </button>
                </Show>
                {aside::steps(open)}
            </div>
        </Show>
        {move || refused(open)}
        <p class="status" role="status">{move || status(open, typed.get())}</p>
        {move || open.page.unkept.get().then(|| {
            view! {
                <p class="hint">
                    "This browser keeps no drafts: what you type is gone if you close this page \
                     before you save it."
                </p>
            }
        })}
        {moves}
    }
}

/// Where its translation may be moved to, once what is typed is saved.
fn moves(open: Open, typed: Memo<bool>) -> impl IntoView {
    let message = open.message.read();
    let message: &Message = message
        .as_ref()
        .filter(|message| !message.moves.is_empty())?;
    let buttons = message.moves.iter().cloned().map(|to| {
        let name = words::state(&to);
        let still = move || typed.get().to_string();
        view! {
            <button
                type="button"
                aria-disabled=still
                aria-describedby="move-hint"
                on:click=move |_| open.advance(to.clone())
            >
                {name}
            </button>
        }
    });
    let hint = move || {
        typed
            .get()
            .then_some("Save what you typed first: what is moved is what is saved.")
    };
    Some(view! {
        <div class="moves" role="group" aria-labelledby="moves-title">
            <h3 id="moves-title">"Move it to"</h3>
            <div class="actions">{buttons.collect_view()}</div>
            <p class="hint" id="move-hint">{hint}</p>
        </div>
    })
}

/// Why it was not saved, where it was refused.
fn refused(open: Open) -> impl IntoView {
    match &*open.said.read() {
        Said::Refused(trouble) => Some(troubled(trouble)),
        _ => None,
    }
}

/// What is said of it now, in one sentence, which a screen reader reads as
/// it changes.
fn status(open: Open, typed: bool) -> String {
    let checked = || {
        let draft = open.draft.read();
        let sum = |draft| words::summed(&open.problems.read(), draft);
        draft.as_ref().map(sum).unwrap_or_default()
    };
    match &*open.said.read() {
        Said::Saving => "Saving…".to_owned(),
        Said::Saved(state) => format!("Saved. It is {} now.", words::state(state)),
        Said::Unsaved => format!("Not saved. {}", checked()),
        Said::Stale => "Not saved: somebody changed the message. See both above.".to_owned(),
        Said::Refused(_) => "Not saved.".to_owned(),
        Said::Nothing => {
            if let Some(trouble) = &*open.unchecked.read() {
                format!("It could not be checked. {}", trouble.what)
            } else if typed {
                format!("Not saved yet. {}", checked())
            } else if open.draft.read().as_ref().is_some_and(is_empty) {
                "Not translated yet.".to_owned()
            } else {
                checked()
            }
        }
    }
}

fn is_empty(draft: &Draft) -> bool {
    draft.texts().is_empty()
}
