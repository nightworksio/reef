//! The tools over HTTP: the same five, called by whoever holds an access key
//! of a deployed editor.
//!
//! `reef mcp` trusts whoever started it. Here each call is of somebody, and is
//! held to what their key may do and to the roles they have as it is made:
//!
//! | Tool | Who may call it |
//! | --- | --- |
//! | `search`, `show`, `check` | whoever may sign in |
//! | `add` | whoever translates a language, whichever it is |
//! | `translate` | whoever translates each language it is asked for |
//!
//! In `store` truth `add` is not among them: see
//! [`Config::served_tools`](reef_config::Config::served_tools).

use std::collections::BTreeSet;
use std::sync::Arc;

use lunarlight_http::local::Listening;
use lunarlight_mcp::ToolResult;
use lunarlight_moth::Extract;
use lunarlight_moth_mcp::{Input, Mcp, McpError};
use lunarlight_typed::Typed;
use reef_config::McpTool;
use reef_model::{Locale, Role};
use reef_workflow::Person;
use serde_json::json;

use crate::Reef;
use crate::add::Add;
use crate::answer::{Answer, Answered};
use crate::check::Check;
use crate::offer;
use crate::search::Search;
use crate::show::Show;
use crate::translate::Translate;

/// Who calls a tool over HTTP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    /// Who they are, with the roles they have now.
    pub person: Person,
    /// The tools what they called with may call, whatever their roles let
    /// them do.
    pub tools: BTreeSet<McpTool>,
}

macro_rules! typed {
    ($($asked:ident: $schema:ident),*) => {
        $(impl Typed for $asked {
            const NAME: &str = stringify!($asked);
            const SCHEMA: &str = offer::$schema;
        })*
    };
}

typed!(
    Search: SEARCH_SCHEMA,
    Show: SHOW_SCHEMA,
    Check: CHECK_SCHEMA,
    Add: ADD_SCHEMA,
    Translate: TRANSLATE_SCHEMA
);

/// The server that lists the tools `reef` opens, for an application of any
/// context to mount at a route. It listens at `listening`, and `G` is how the
/// application finds who calls.
///
/// # Errors
///
/// None a project meets: a tool `lunarlight-mcp` refuses to list.
pub fn served<C, G>(reef: &Arc<Reef>, listening: Listening) -> Result<Mcp<C>, McpError>
where
    C: Send + Sync + 'static,
    G: Extract<C> + Into<Caller> + Send + 'static,
{
    let server = Mcp::new(offer::info(), offer::limits(), listening);
    let server = server.instructions(offer::INSTRUCTIONS);
    reef.config.served_tools().try_fold(server, |server, tool| {
        let about = offer::about(tool);
        let reef = Arc::clone(reef);
        match tool {
            McpTool::Search => server.tool(about, move |Input(asked): Input<Search>, by: G| {
                let (reef, by) = (Arc::clone(&reef), by.into());
                async move {
                    let called = async {
                        reef.allowed(&by, tool)?;
                        reef.search(asked).await
                    };
                    reef.said(called.await)
                }
            }),
            McpTool::Show => server.tool(about, move |Input(asked): Input<Show>, by: G| {
                let (reef, by) = (Arc::clone(&reef), by.into());
                async move {
                    let called = async {
                        reef.allowed(&by, tool)?;
                        reef.show(asked).await
                    };
                    reef.said(called.await)
                }
            }),
            McpTool::Check => server.tool(about, move |Input(asked): Input<Check>, by: G| {
                let (reef, by) = (Arc::clone(&reef), by.into());
                async move {
                    let called = async {
                        reef.allowed(&by, tool)?;
                        reef.check(asked).await
                    };
                    reef.said(called.await)
                }
            }),
            McpTool::Add => server.tool(about, move |Input(asked): Input<Add>, by: G| {
                let (reef, by) = (Arc::clone(&reef), by.into());
                async move {
                    let called = async {
                        reef.allowed(&by, tool)?;
                        reef.add(asked).await
                    };
                    reef.said(called.await)
                }
            }),
            McpTool::Translate => {
                server.tool(about, move |Input(asked): Input<Translate>, by: G| {
                    let (reef, by) = (Arc::clone(&reef), by.into());
                    async move {
                        let called = async {
                            reef.allowed(&by, tool)?;
                            let asked = reef.theirs(&by.person, asked)?;
                            reef.translate(asked).await
                        };
                        reef.said(called.await)
                    }
                })
            }
        }
    })
}

impl Reef {
    /// Nothing, where `by` may call `tool`.
    fn allowed(&self, by: &Caller, tool: McpTool) -> Result<(), Answer> {
        if !by.tools.contains(&tool) {
            return Err(Answer::refused(
                "key",
                "The access key this was called with does not allow this tool. Its holder may \
                 make one that does, where their role lets them.",
                json!({}),
            ));
        }
        let reads = !matches!(tool, McpTool::Add | McpTool::Translate);
        let mut locales = self.config.project.locales.iter();
        if reads || locales.any(|locale| self.translates(&by.person, locale)) {
            return Ok(());
        }
        Err(forbidden(&[]))
    }

    /// Whether `person` may translate into `locale`, as its workflow has it.
    fn translates(&self, person: &Person, locale: &Locale) -> bool {
        let workflow = self.config.workflow.get(locale);
        let translator = Role::new(Role::TRANSLATOR);
        let held = person.roles.of(locale);
        held.iter().any(|held| workflow.holds(held, &translator))
    }

    /// `asked`, of the languages `person` translates where it names none.
    fn theirs(&self, person: &Person, mut asked: Translate) -> Result<Translate, Answer> {
        let named = !asked.locales.is_empty();
        let locales = self.languages(&asked.locales)?;
        let all = self.config.project.locales.iter();
        let (theirs, others): (Vec<&Locale>, Vec<&Locale>) = all
            .filter(|locale| !named || locales.contains(locale))
            .partition(|locale| self.translates(person, locale));
        if named && !others.is_empty() {
            return Err(forbidden(&others));
        }
        asked.locales = theirs.into_iter().map(ToString::to_string).collect();
        Ok(asked)
    }

    /// What a client reads of `answered`.
    fn said(&self, answered: Answered) -> ToolResult {
        match answered {
            Ok(answer) | Err(answer) => answer.result(&self.withheld),
        }
    }
}

/// That whoever calls translates none of `locales`, or no language at all.
fn forbidden(locales: &[&Locale]) -> Answer {
    let locales: Vec<String> = locales.iter().map(ToString::to_string).collect();
    Answer::refused(
        "role",
        "Whoever this is called for may not do it: it takes the role of a translator, in each \
         language it is for. Nothing was done.",
        json!({ "languages": locales }),
    )
}

#[cfg(test)]
mod tests;
