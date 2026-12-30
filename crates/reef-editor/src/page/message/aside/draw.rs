//! What is beside a message, drawn: quieter than the message, and folded as
//! somebody left it.

use leptos::prelude::*;
use reef_editor::api::{
    Comment, Context, Event, Picture, Remembered, Suggestion, Term, Text, Trouble, Usage,
};
use reef_editor::beside::Best;
use reef_editor::words;

use super::super::super::{browser, frame::troubled};
use super::super::draw::{listed, problems};
use super::super::{Open, Written};
use super::{Asked, COMMENT};

/// What is beside the message.
pub fn aside(open: Open) -> impl IntoView {
    view! {
        <div class="aside">
            {move || suggestion(open)}
            {move || context(open)}
            {move || talk(open)}
        </div>
    }
}

/// A part that folds as somebody left it, whichever message they are at.
fn part(
    open: Open,
    name: &'static str,
    title: String,
    content: impl IntoView + 'static,
) -> impl IntoView {
    view! {
        <details class="part" open=open.page.unfolded(name) on:toggle=open.page.folds(name)>
            <summary on:click=open.page.clicks(name)>{title}</summary>
            {content}
        </details>
    }
}

/// That a part did not come, quietly, and the button that asks again.
fn failed(trouble: &Trouble, again: impl Fn() + 'static) -> AnyView {
    view! {
        <div class="quiet" role="status">
            <p>{trouble.what.clone()} " " {trouble.todo.clone()}</p>
            <button type="button" on:click=move |_| again()>
                "Try again"
            </button>
        </div>
    }
    .into_any()
}

/// The glossary's terms, the memory's matches and where the code uses it.
fn context(open: Open) -> AnyView {
    if open.apart() {
        return ().into_any();
    }
    let came = open.aside().context.read();
    let context: &Context = match &*came {
        None => {
            return view! { <p class="quiet">"Looking in the glossary and the memory…"</p> }
                .into_any();
        }
        Some(Err(why)) => return failed(why, move || open.read_context()),
        Some(Ok(context)) => context,
    };
    let (source, target) = open.written();
    let terms = context
        .glossary
        .iter()
        .map(|term| shown_term(term, &source, &target))
        .collect_view();
    let matches = context.memory.iter().enumerate();
    let matches = matches
        .map(|(at, found)| remembered(open, at, found, &source, &target))
        .collect_view();
    let usages = context.usages.iter().map(usage).collect_view();
    let counted = |what: &str, count: usize| format!("{what} ({count})");
    let picture = context.picture.as_ref().map(|shown| picture(open, shown));
    view! {
        {picture}
        {if context.glossary.is_empty() {
            view! { <p class="quiet">"No term of the glossary is in it."</p> }.into_any()
        } else {
            let title = counted("Glossary", context.glossary.len());
            part(open, "glossary", title, view! { <ul class="plain">{terms}</ul> }).into_any()
        }}
        {if context.memory.is_empty() {
            view! { <p class="quiet">"The memory has nothing like it."</p> }.into_any()
        } else {
            let title = counted("Translated before", context.memory.len());
            part(open, "memory", title, view! { <ul class="plain">{matches}</ul> }).into_any()
        }}
        {if context.usages.is_empty() {
            view! { <p class="quiet">"No place in the code was found that uses it."</p> }
                .into_any()
        } else {
            let title = counted("In the code", context.usages.len());
            part(open, "code", title, view! { <ul class="plain">{usages}</ul> }).into_any()
        }}
    }
    .into_any()
}

/// The message in the running app: a picture, and which page it is of. One that
/// does not come is said nothing of, as where none was taken.
fn picture(open: Open, picture: &Picture) -> impl IntoView + use<> {
    let gone = RwSignal::new(false);
    let page = StoredValue::new(picture.page.clone());
    let address = StoredValue::new(picture.address());
    let whole = picture.whole;
    let shown = move || {
        let page = page.get_value();
        let part_of = (!whole).then_some(", which shows a part of the text alone");
        let content = view! {
            <figure>
                <img
                    src=address.get_value()
                    alt=format!("The page {page} of the app, with a box around this text")
                    on:error=move |_| gone.set(true)
                />
                <figcaption class="hint">
                    "On the page " <code dir="ltr">{page}</code> {part_of} "."
                </figcaption>
            </figure>
        };
        part(open, "picture", "In the app".to_owned(), content)
    };
    view! { <Show when=move || !gone.get()>{shown()}</Show> }
}

/// A term, and what the glossary asks of its translation.
fn shown_term(term: &Term, source: &Written, target: &Written) -> impl IntoView + use<> {
    let theirs = |text: &String| {
        view! { <bdi lang=target.0.clone() dir=target.1.clone()>{text.clone()}</bdi> }
    };
    let required = term.required.as_ref().map(|required| {
        view! { ": " <b>{theirs(required)}</b> }
    });
    let kept = (term.keep && term.required.is_none()).then_some(": stays as it is");
    let forbidden = term.forbidden.iter().map(|text| {
        view! { ", not " <s>{theirs(text)}</s> }
    });
    let notes = [&term.note, &term.locale_note].into_iter().flatten();
    let notes = notes.map(|note| view! { <p class="hint" dir="auto">{note.clone()}</p> });
    view! {
        <li>
            <bdi lang=source.0.clone() dir=source.1.clone()>{term.source.clone()}</bdi>
            {required}
            {kept}
            {forbidden.collect_view()}
            {notes.collect_view()}
        </li>
    }
}

/// The button that puts a text into its field, where there is one, with its
/// key on the one the key is for.
fn take(open: Open, texts: Vec<Text>, best: Best) -> impl IntoView {
    let texts = StoredValue::new(texts);
    let fits = move || {
        let draft = open.draft.read();
        let takes =
            |draft: &reef_editor::draft::Draft| texts.with_value(|texts| draft.takes(texts));
        open.writable() && draft.as_ref().is_some_and(takes)
    };
    let first = Memo::new(move |_| open.best() == Some(best));
    view! {
        <Show when=fits>
            <button
                type="button"
                aria-keyshortcuts=move || first.get().then_some("Alt+Enter")
                on:click=move |_| texts.with_value(|texts| open.put_in(texts))
            >
                "Use this"
                {move || first.get().then(|| view! { " " <kbd>"Alt ↵"</kbd> })}
            </button>
        </Show>
    }
}

/// A match of the memory.
fn remembered(
    open: Open,
    at: usize,
    found: &Remembered,
    source: &Written,
    target: &Written,
) -> impl IntoView + use<> {
    view! {
        <li class="found-text">
            <p class="hint">{words::alike(found.score)}</p>
            {(found.score < 100).then(|| listed(&found.source, &source.0, &source.1))}
            {listed(&found.translation, &target.0, &target.1)}
            {take(open, found.translation.clone(), Best::Remembered(at))}
        </li>
    }
}

/// A place in the code, as text.
fn usage(usage: &Usage) -> impl IntoView + use<> {
    let within = usage
        .component
        .clone()
        .map(|component| view! { " in " <code>{component}</code> });
    let code = usage.snippet.as_ref().map(|snippet| {
        view! {
            <pre dir="ltr" tabindex="0">
                {snippet.code.clone()}
            </pre>
        }
    });
    view! {
        <li>
            <code dir="ltr">{format!("{}:{}", usage.file, usage.line)}</code>
            {within}
            {code}
        </li>
    }
}

/// What an engine suggests, or the button that asks for it.
fn suggestion(open: Open) -> AnyView {
    let translates = open.page.may(&open.place().locale).translate;
    if !translates || !open.message.read().as_ref().is_some_and(|m| m.writable) {
        return ().into_any();
    }
    let button = move |text: &'static str| {
        view! {
            <div class="ask">
                <button type="button" on:click=move |_| open.suggest()>
                    {text}
                </button>
                <span class="hint">"Asks the project's engines, which may cost money."</span>
            </div>
        }
    };
    let suggestion = match &*open.aside().asked.read() {
        Asked::Nothing => return button("Suggest a translation").into_any(),
        Asked::Asking => {
            return view! { <p class="quiet" role="status">"Asking the engines…"</p> }.into_any();
        }
        Asked::Came(Err(why)) => {
            return view! {
                <p class="quiet" role="status">{why.what.clone()} " " {why.todo.clone()}</p>
                {button("Ask again")}
            }
            .into_any();
        }
        Asked::Came(Ok(suggestion)) => suggestion.clone(),
    };
    view! {
        <section class="part suggested" aria-labelledby="suggested-title">
            <h2 id="suggested-title">"Suggested"</h2>
            {suggested(open, &suggestion)}
            {(suggestion != Suggestion::Unasked).then(|| button("Ask again"))}
        </section>
    }
    .into_any()
}

/// What came of asking the engines, with what the checks say of it.
fn suggested(open: Open, suggestion: &Suggestion) -> impl IntoView + use<> {
    let (_, target) = open.written();
    let (said, found) = match suggestion {
        Suggestion::Unasked => (
            "No engine is set up for this language: its translations are a person's to write."
                .to_owned(),
            &[][..],
        ),
        Suggestion::Proposed {
            engine, warnings, ..
        } => (format!("By {engine}."), &warnings[..]),
        Suggestion::Failed {
            texts: Some(_),
            problems,
            ..
        } => (
            "None passed the checks. This is the last, to start from.".to_owned(),
            &problems[..],
        ),
        Suggestion::Failed { .. } => ("No engine had a translation.".to_owned(), &[][..]),
    };
    let silent = match suggestion {
        Suggestion::Failed {
            silent,
            texts: None,
            ..
        } => silent.clone(),
        _ => Vec::new(),
    };
    let silent = silent
        .into_iter()
        .map(|one| view! { <li>{one.engine} ": " {one.why} "."</li> });
    let found = found.to_vec();
    let texts = suggestion.texts().map(|texts| {
        let found = found.clone();
        view! {
            {listed(texts, &target.0, &target.1)}
            <ul class="found">
                {move || match &*open.aside().judged.read() {
                    Some(judged) => problems(judged).into_any(),
                    None => problems(&found).into_any(),
                }}
            </ul>
            {take(open, texts.to_vec(), Best::Suggested)}
        }
    });
    view! {
        <p class="hint" role="status">{said}</p>
        <ul class="plain">{silent.collect_view()}</ul>
        {texts}
    }
}

/// What people said of the message, and what was done to it.
fn talk(open: Open) -> AnyView {
    if open.page.storeless.get() {
        return view! {
            <p class="quiet">
                "Comments and history are kept where Reef has a store, and this one has none."
            </p>
        }
        .into_any();
    }
    let comments = move || match &*open.aside().comments.read() {
        None => view! { <p class="quiet">"Loading comments…"</p> }.into_any(),
        Some(Err(why)) => failed(why, move || open.read_comments()),
        Some(Ok(comments)) => {
            let title = format!("Comments ({})", comments.len());
            let said = comments.iter().map(comment).collect_view();
            let content = view! {
                <ul class="plain">{said}</ul>
                {telling(open)}
            };
            part(open, "comments", title, content).into_any()
        }
    };
    let history = move || match &*open.aside().history.read() {
        None => view! { <p class="quiet">"Loading history…"</p> }.into_any(),
        Some(Err(why)) => failed(why, move || open.read_history()),
        Some(Ok(events)) if events.is_empty() => {
            view! { <p class="quiet">"Nothing was done to it here yet."</p> }.into_any()
        }
        Some(Ok(events)) => {
            let title = format!("History ({})", events.len());
            // The last first: it is how the message came to be as it is.
            let done = events.iter().rev().map(event).collect_view();
            part(
                open,
                "history",
                title,
                view! { <ul class="plain">{done}</ul> },
            )
            .into_any()
        }
    };
    view! {
        {comments}
        {history}
    }
    .into_any()
}

/// When something was, as whoever reads it writes a time.
fn when(at: &str) -> impl IntoView + use<> {
    view! { <time datetime=at.to_owned()>{browser::moment(at)}</time> }
}

fn comment(comment: &Comment) -> impl IntoView + use<> {
    let who = words::person(&comment.by, comment.name.as_deref());
    view! {
        <li>
            <p class="hint"><b>{who}</b> ", " {when(&comment.at)}</p>
            <p class="text said-of-it" dir="auto">{comment.text.clone()}</p>
        </li>
    }
}

fn event(event: &Event) -> impl IntoView + use<> {
    view! { <li>{words::did(event)} <span class="hint">", " {when(&event.at)}</span></li> }
}

/// The field a comment is typed in, and the button that sends it.
fn telling(open: Open) -> impl IntoView {
    let name = StoredValue::new(open.name());
    let shelf = open.page.shelf;
    let begun = move || name.with_value(|name| shelf.read().begun(name).to_owned());
    let typed = move |event| {
        let text = event_target_value(&event);
        name.with_value(|name| shelf.update(|shelf| shelf.begin(name, text)));
    };
    let telling = open.aside().telling;
    view! {
        <div class="tell">
            <label for=COMMENT>"Add a comment"</label>
            <textarea
                id=COMMENT
                rows="2"
                dir="auto"
                prop:readOnly=telling
                prop:value=begun
                on:input=typed
            ></textarea>
            <button
                type="button"
                aria-disabled=move || (telling.get() || begun().is_empty()).to_string()
                on:click=move |_| open.tell()
            >
                "Comment"
            </button>
            {move || open.aside().untold.get().map(|why| troubled(&why))}
        </div>
    }
}

/// The buttons that put back what a text from beside replaced.
pub fn steps(open: Open) -> impl IntoView {
    let steps = open.aside().steps;
    let has = move |back: bool| {
        steps.with(|steps| {
            if back {
                steps.has_back()
            } else {
                steps.has_forth()
            }
        }) && open.writable()
    };
    view! {
        <Show when=move || has(true)>
            <button type="button" on:click=move |_| open.stepped(true)>
                "Undo"
            </button>
        </Show>
        <Show when=move || has(false)>
            <button type="button" on:click=move |_| open.stepped(false)>
                "Redo"
            </button>
        </Show>
    }
}
