//! What the page asks of its browser: its address, its storage, what has the
//! focus and what a language is called.

use std::panic::Location;

use js_sys::{Array, Date, Function, JSON, Object, Promise, Reflect};
use leptos::prelude::{
    LocalStorage, SetValue as _, StoredValue, WithValue as _, document, request_animation_frame,
    window,
};
use lunarlight_parts::{Dialog, Plan};
use reef_editor::passkeys::Declined;
use reef_editor::route::Route;
use serde_json::Value;
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Element, HtmlDialogElement, HtmlElement, HtmlSelectElement, Storage};

/// The page the address bar names.
pub fn here() -> Route {
    let location = window().location();
    let path = location.pathname().unwrap_or_default();
    let query = location.search().unwrap_or_default();
    Route::read(&path, &query, &location.hash().unwrap_or_default())
}

/// The address bar at `href`, a step after where it was.
pub fn push(href: &str) {
    if let Ok(history) = window().history() {
        let _ = history.push_state_with_url(&JsValue::NULL, "", Some(href));
    }
}

/// The address bar at `href`, in the place of where it was.
pub fn replace(href: &str) {
    if let Ok(history) = window().history() {
        let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(href));
    }
}

/// The whole page read again at `href`, with nothing of this one left.
pub fn leave(href: &str) {
    let _ = window().location().replace(href);
}

/// The page's name, as its tab says it.
pub fn title(title: &str) {
    document().set_title(&format!("{title} · Reef"));
}

/// What says the page is loading, gone.
pub fn started() {
    if let Some(loading) = document().get_element_by_id("loading") {
        loading.remove();
    }
}

/// What says the page stopped, shown: something in it is wrong, and what was
/// typed is still there to copy. The console is told where, and not what: that
/// may hold what somebody typed.
pub fn stopped(place: Option<&Location<'_>>) {
    let place = place.map(ToString::to_string).unwrap_or_default();
    web_sys::console::error_1(&format!("the editor stopped at {place}").into());
    if let Some(stopped) = document().get_element_by_id("stopped") {
        let _ = stopped.remove_attribute("hidden");
    }
}

/// The browser's storage, where it lets the page have one.
fn storage() -> Option<Storage> {
    window().local_storage().ok().flatten()
}

/// The name of everything the storage holds.
pub fn names() -> Vec<String> {
    let Some(storage) = storage() else {
        return Vec::new();
    };
    let count = storage.length().unwrap_or_default();
    let names = (0..count).filter_map(|at| storage.key(at).ok().flatten());
    names.collect()
}

/// What is kept under `name`.
pub fn kept(name: &str) -> Option<String> {
    storage()?.get_item(name).ok().flatten()
}

/// Whether the browser keeps `value` under `name` now.
pub fn keep(name: &str, value: &str) -> bool {
    storage().is_some_and(|storage| storage.set_item(name, value).is_ok())
}

/// What is kept under `name`, gone.
pub fn forget(name: &str) {
    if let Some(storage) = storage() {
        let _ = storage.remove_item(name);
    }
}

/// The focus on the element `id`, once what was just drawn is there.
pub fn focus(id: String) {
    request_animation_frame(move || focus_now(&id));
}

/// The focus on the element `id`, which is there: before another key is
/// pressed, as a key held down walks a list faster than it is drawn.
pub fn focus_now(id: &str) {
    let _ = lunarlight_dom::settle(&document(), &Plan::new(id));
}

/// The field `id` with the focus and all of its text selected, once what was
/// just drawn is there.
pub fn select(id: &'static str) {
    request_animation_frame(move || select_now(id));
}

/// The same of the field `id`, which is there.
pub fn select_now(id: &str) {
    if let Some(field) = field(id) {
        let _ = lunarlight_dom::select(&window(), &field);
    }
}

/// The focus where `plan` says, once what was just drawn is there, where what
/// had it is gone: whoever uses a keyboard would be at the top.
pub fn unlost(plan: Plan) {
    request_animation_frame(move || {
        let at = document().active_element();
        if at.is_none() || at == document().body().map(Element::from) {
            let _ = lunarlight_dom::settle(&document(), &plan);
        }
    });
}

fn field(id: &str) -> Option<HtmlElement> {
    document().get_element_by_id(id)?.dyn_into().ok()
}

/// Copies `text`, and where the browser does not let the page selects the field
/// `id` that shows it. Whether it is copied.
///
/// The browser is asked at once, as it lets a page only just after a press.
pub fn copy(text: &str, id: &str) -> impl Future<Output = bool> + use<> {
    let copied = lunarlight_dom::copy(&window(), text, field(id).as_ref());
    async move { copied.await.is_ok() }
}

/// Where the focus was as somebody went to the page they are at, whose
/// content may still be to come.
#[derive(Clone, Copy)]
pub struct Arrival(StoredValue<Option<Element>, LocalStorage>);

impl Arrival {
    /// At the page that is opened now.
    pub fn now() -> Self {
        Self(StoredValue::new_local(document().active_element()))
    }

    /// They go to another page now.
    pub fn go(self) {
        self.0.set_value(document().active_element());
    }

    /// The focus on the element `id`, once what was just drawn is there:
    /// unless they put it elsewhere since they went.
    pub fn focus(self, id: String) {
        // Looked at as it is moved: a frame is time enough to go elsewhere.
        request_animation_frame(move || {
            let at = document().active_element();
            let nowhere = at.is_none() || at == document().body().map(Element::from);
            let stayed = self.0.try_with_value(|was| *was == at);
            if nowhere || stayed == Some(true) {
                focus_now(&id);
            }
        });
    }
}

/// The id of what has the focus.
pub fn focused() -> Option<String> {
    document().active_element().map(|element| element.id())
}

/// Whether a shortcut is left alone: a list to choose from has the focus,
/// which opens by the same keys, or a question is asked over the page.
pub fn asking() -> bool {
    let active = document().active_element();
    let choosing = active.is_some_and(|active| active.has_type::<HtmlSelectElement>());
    choosing || matches!(document().query_selector("dialog[open]"), Ok(Some(_)))
}

/// The question whose element is `id`, asked over the page as `dialog` says.
pub fn question(id: &str, dialog: &Dialog) {
    if let Some(element) = asked(id) {
        let _ = lunarlight_dom::dress(&element, &dialog.attributes());
        let _ = lunarlight_dom::open(&document(), &element, dialog);
    }
}

/// The question `id` asked no more.
pub fn answered(id: &str) {
    if let Some(element) = asked(id) {
        element.close();
    }
}

fn asked(id: &str) -> Option<HtmlDialogElement> {
    document().get_element_by_id(id)?.dyn_into().ok()
}

/// The focus back where `dialog`, which closed, says it goes.
pub fn back(dialog: &Dialog) {
    let _ = lunarlight_dom::closed(&document(), dialog);
}

/// The time `at`, as a server writes one, as the browser's own user writes
/// it, or as it is where it is none.
pub fn moment(at: &str) -> String {
    let date = Date::new(&at.into());
    let kind = Object::new();
    let _ = Reflect::set(&kind, &"dateStyle".into(), &"medium".into());
    let _ = Reflect::set(&kind, &"timeStyle".into(), &"short".into());
    if date.get_time().is_nan() {
        return at.to_owned();
    }
    let language = window().navigator().language();
    let language = language.unwrap_or_else(|| "en".to_owned());
    date.to_locale_string(&language, &kind).into()
}

/// The time `seconds` after 1970 began, as a server writes one.
pub fn written(seconds: i64) -> String {
    let seconds = u32::try_from(seconds).unwrap_or_default();
    let date = Date::new(&JsValue::from_f64(f64::from(seconds) * 1000.0));
    date.to_iso_string().into()
}

/// What the language `tag` is called, or its tag where the browser knows no
/// name for it.
pub fn tongue(tag: &str) -> String {
    called(tag).ok().flatten().unwrap_or_else(|| tag.to_owned())
}

fn called(tag: &str) -> Result<Option<String>, JsValue> {
    let intl = Reflect::get(&js_sys::global(), &"Intl".into())?;
    let names: Function = Reflect::get(&intl, &"DisplayNames".into())?.dyn_into()?;
    let kind = Object::new();
    Reflect::set(&kind, &"type".into(), &"language".into())?;
    let names = Reflect::construct(&names, &Array::of2(&"en".into(), &kind))?;
    let of: Function = Reflect::get(&names, &"of".into())?.dyn_into()?;
    let called = of.call1(&names, &tag.into())?;
    Ok(called.as_string())
}

/// The passkey the browser makes as the server's `options` ask, as it answers it.
pub async fn make_passkey(options: &Value) -> Result<Value, Declined> {
    credential(options, "parseCreationOptionsFromJSON", "create").await
}

/// What a passkey of whoever is asked answers the server's `options` with.
pub async fn use_passkey(options: &Value) -> Result<Value, Declined> {
    credential(options, "parseRequestOptionsFromJSON", "get").await
}

/// What the browser answers `options` with, read by its function `parse` and
/// handed to what it calls `asks`. A browser that has no passkeys, or not at this
/// address, has one of these not.
async fn credential(options: &Value, parse: &str, asks: &str) -> Result<Value, Declined> {
    let answered = credentialed(options, parse, asks).await.map_err(|error| {
        let name = Reflect::get(&error, &"name".into()).ok();
        let name = name.and_then(|name| name.as_string());
        Declined::named(&name.unwrap_or_default())
    })?;
    serde_json::from_str(&answered).map_err(|_| Declined::Unable)
}

async fn credentialed(options: &Value, parse: &str, asks: &str) -> Result<String, JsValue> {
    let kind = Reflect::get(&js_sys::global(), &"PublicKeyCredential".into())?;
    let parse: Function = Reflect::get(&kind, &parse.into())?.dyn_into()?;
    let options = parse.call1(&kind, &JSON::parse(&options.to_string())?)?;
    let wanted = Object::new();
    Reflect::set(&wanted, &"publicKey".into(), &options)?;
    let held = Reflect::get(&window().navigator(), &"credentials".into())?;
    let asks: Function = Reflect::get(&held, &asks.into())?.dyn_into()?;
    let asked: Promise = asks.call1(&held, &wanted)?.dyn_into()?;
    let answered = JsFuture::from(asked).await?;
    // It writes itself as the server reads it: by its own `toJSON()`.
    Ok(JSON::stringify(&answered)?.into())
}
